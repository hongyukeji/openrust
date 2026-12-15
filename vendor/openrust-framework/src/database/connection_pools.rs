use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use tokio::sync::OnceCell;

use super::{
    DatabaseError, DatabaseResult,
    connection::{PhysicalConnection, Pool},
    migrations::{PostgresSchemaTarget, SchemaCredentials},
    test_owners::ServerTestOwner,
};

pub(super) const CHECKOUT_PING_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub(super) struct PoolLifetime {
    pub(super) idle_timeout: Option<Duration>,
    pub(super) max_lifetime: Option<Duration>,
}

impl PoolLifetime {
    pub(super) fn expired(self, now: PoolTime, idle_since: PoolTime, created_at: PoolTime) -> bool {
        self.idle_timeout
            .is_some_and(|limit| now.elapsed_since(idle_since) >= limit)
            || self
                .max_lifetime
                .is_some_and(|limit| now.elapsed_since(created_at) >= limit)
    }
}

#[derive(Clone, Copy)]
pub(super) struct PoolTime {
    monotonic: Instant,
    wall: SystemTime,
}

impl PoolTime {
    pub(super) fn now() -> Self {
        Self {
            monotonic: Instant::now(),
            wall: SystemTime::now(),
        }
    }

    pub(super) fn elapsed_since(self, since: Self) -> Duration {
        // 单调时钟可能在挂起期间暂停。校时回拨时使用单调时钟。
        self.monotonic
            .saturating_duration_since(since.monotonic)
            .max(self.wall.duration_since(since.wall).unwrap_or_default())
    }
}

pub(super) async fn ping_sqlx_connection<DB: sqlx::Database>(
    connection: &mut DB::Connection,
) -> Result<bool, sqlx::Error> {
    use sqlx::Connection as _;

    // 返回错误让 SQLx 直接丢弃连接，跳过关闭握手并在剩余获取时间内重连。
    tokio::time::timeout(CHECKOUT_PING_TIMEOUT, connection.ping())
        .await
        .map_err(|_| sqlx::Error::PoolTimedOut)??;
    Ok(true)
}

/// The physical pools for one generation of a logical connection.
pub(super) struct PoolGeneration {
    pub writer: PoolGroup,
    pub creation_database: Option<String>,
    pub reader: Option<PoolGroup>,
    pub established: OnceCell<()>,
}

pub(super) struct PoolEndpoint {
    pub pool: Pool,
    pub schema_credentials: Option<SchemaCredentials>,
    pub postgres_schema_target: Option<PostgresSchemaTarget>,
    pub postgres_maintenance:
        Option<Box<dyn Fn() -> DatabaseResult<super::NativePostgresConnectOptions> + Send + Sync>>,
}

pub(super) struct PoolGroup(pub Vec<PoolEndpoint>);

impl PoolGroup {
    pub fn first(&self) -> &PoolEndpoint {
        self.0.first().expect("至少配置了一个连接池")
    }

    pub fn last(&self) -> &PoolEndpoint {
        self.0.last().expect("至少配置了一个连接池")
    }

    pub async fn acquire(&self) -> DatabaseResult<PhysicalConnection> {
        self.checkout().await.map(|(_, connection)| connection)
    }

    pub async fn schema_endpoint(&self) -> DatabaseResult<&PoolEndpoint> {
        if self.0.len() == 1 {
            return Ok(self.first());
        }
        self.checkout().await.map(|(endpoint, _)| endpoint)
    }

    async fn checkout(&self) -> DatabaseResult<(&PoolEndpoint, PhysicalConnection)> {
        let (last, alternatives) = self.0.split_last().expect("至少配置了一个连接池");
        for endpoint in alternatives {
            if let Ok(connection) = endpoint.pool.acquire().await {
                return Ok((endpoint, connection));
            }
        }
        last.pool
            .acquire()
            .await
            .map(|connection| (last, connection))
    }

    pub fn pools(&self) -> impl Iterator<Item = &Pool> {
        self.0.iter().map(|endpoint| &endpoint.pool)
    }

    fn mysql_options(&self) -> Option<Vec<Arc<super::mysql_native::Endpoint>>> {
        let mut options = Vec::new();
        for pool in self.pools() {
            options.extend(pool.mysql_options()?);
        }
        Some(options)
    }

    fn retire(&self) {
        self.pools().for_each(Pool::retire);
    }
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum MysqlEndpoint {
    Tcp(String, u16),
    Socket(PathBuf),
}

impl PoolGeneration {
    fn pools(&self) -> impl Iterator<Item = &Pool> {
        self.writer
            .pools()
            .chain(self.reader.iter().flat_map(PoolGroup::pools))
    }

    fn mysql_endpoints(&self) -> Option<BTreeSet<MysqlEndpoint>> {
        let writer = self.writer.mysql_options()?;
        let reader = match &self.reader {
            Some(reader) => reader.mysql_options()?,
            None => Vec::new(),
        };
        Some(
            writer
                .into_iter()
                .chain(reader)
                .map(|options| {
                    if let Some(path) = options.socket.as_ref() {
                        MysqlEndpoint::Socket(path.clone())
                    } else {
                        MysqlEndpoint::Tcp(options.host.as_str().to_ascii_lowercase(), options.port)
                    }
                })
                .collect(),
        )
    }

    pub(super) fn retire(&self) {
        self.writer.retire();
        if let Some(reader) = &self.reader {
            reader.retire();
        }
    }
}

impl Pool {
    fn mysql_options(&self) -> Option<Vec<Arc<super::mysql_native::Endpoint>>> {
        match self {
            Self::Mysql(pools) => Some(
                pools
                    .iter()
                    .map(|pool| {
                        Arc::new(super::mysql_native::Endpoint::from_sqlx(
                            &pool.connect_options(),
                        ))
                    })
                    .collect(),
            ),
            Self::NativeMysql(pools) => Some(
                pools
                    .iter()
                    .map(super::mysql_native::Pool::connect_options)
                    .collect(),
            ),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Lifecycle {
    closed: AtomicBool,
    generations: Mutex<Vec<Arc<PoolGeneration>>>,
}

impl Lifecycle {
    fn register(&self, generation: &Arc<PoolGeneration>) {
        let mut generations = self
            .generations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.closed.load(Ordering::Acquire) {
            drop(generations);
            generation.retire();
            return;
        }
        // 已移除的连接仍可能有借出的原生句柄，归还后才可移出关闭清单。
        generations.retain(|old| Arc::strong_count(old) > 1 || !old.pools().all(Pool::drained));
        generations.push(generation.clone());
    }

    pub(super) fn shutdown(&self) -> impl Future<Output = ()> + Send + use<> {
        let generations = {
            let generations = self
                .generations
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            self.closed.store(true, Ordering::Release);
            generations.clone()
        };
        for generation in &generations {
            generation.retire();
        }
        async move {
            for generation in &generations {
                for pool in generation.pools() {
                    pool.wait_closed().await;
                }
            }
        }
    }
}

struct PoolState {
    // 关闭空池也必须阻止下一次自动重建。
    closed: bool,
    generation: Option<Arc<PoolGeneration>>,
}

/// Shares pool replacement with every handle for the cached connection.
pub(super) struct ConnectionPools {
    lifecycle: OnceLock<Arc<Lifecycle>>,
    current: Mutex<PoolState>,
    resolve: Box<dyn Fn() -> DatabaseResult<PoolGeneration> + Send + Sync>,
    server_test_owner: Option<ServerTestOwner>,
}

impl ConnectionPools {
    pub(super) fn manage(&self, lifecycle: &Arc<Lifecycle>) -> DatabaseResult<()> {
        let generation = self.generation()?;
        lifecycle.register(&generation);
        self.lifecycle
            .set(lifecycle.clone())
            .map_err(|_| DatabaseError::InvalidConfiguration("重复注册数据库连接池"))
    }

    pub(super) fn new(
        initial: PoolGeneration,
        server_test_owner: Option<ServerTestOwner>,
        resolve: impl Fn() -> DatabaseResult<PoolGeneration> + Send + Sync + 'static,
    ) -> Self {
        Self {
            lifecycle: OnceLock::new(),
            current: Mutex::new(PoolState {
                closed: false,
                generation: Some(Arc::new(initial)),
            }),
            resolve: Box::new(resolve),
            server_test_owner,
        }
    }

    pub(super) fn generation(&self) -> DatabaseResult<Arc<PoolGeneration>> {
        if let Some(owner) = &self.server_test_owner
            && !owner.active()
        {
            return Err(DatabaseError::InvalidConfiguration(owner.closed_message()));
        }
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.closed {
            return Err(DatabaseError::pool_closed());
        }
        if let Some(generation) = current.generation.as_ref() {
            return Ok(generation.clone());
        }
        if self
            .lifecycle
            .get()
            .is_some_and(|lifecycle| lifecycle.closed.load(Ordering::Acquire))
        {
            return Err(DatabaseError::pool_closed());
        }
        let generation = Arc::new((self.resolve)()?);
        if let Some(lifecycle) = self.lifecycle.get() {
            lifecycle.register(&generation);
        }
        current.generation = Some(generation.clone());
        Ok(generation)
    }

    pub(super) fn mysql_schemas_for_subquery(
        &self,
        other: &Self,
    ) -> DatabaseResult<Option<(String, String)>> {
        let left = self.generation()?;
        let right = other.generation()?;
        let (Some(left_writer), Some(right_writer)) =
            (left.writer.mysql_options(), right.writer.mysql_options())
        else {
            return Ok(None);
        };
        if left
            .mysql_endpoints()
            .is_none_or(|endpoints| Some(endpoints) != right.mysql_endpoints())
        {
            return Ok(None);
        }
        let left = left_writer.first();
        let right = right_writer.first();
        Ok(left
            .as_ref()
            .and_then(|options| options.database.as_deref())
            .zip(
                right
                    .as_ref()
                    .and_then(|options| options.database.as_deref()),
            )
            .map(|(left, right)| (left.to_owned(), right.to_owned())))
    }

    pub(super) fn has_reader(&self) -> bool {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .generation
            .as_ref()
            .is_some_and(|generation| generation.reader.is_some())
    }

    pub(super) fn sqlite_test_pools(&self) -> Vec<Pool> {
        let current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        current
            .generation
            .iter()
            .flat_map(|generation| std::iter::once(&generation.writer).chain(&generation.reader))
            .flat_map(PoolGroup::pools)
            .filter(|pool| matches!(pool, Pool::Sqlite(_) | Pool::NativeSqlite(_)))
            .cloned()
            .collect()
    }

    pub(super) async fn close(&self) {
        let generation = {
            let mut current = self
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            current.closed = true;
            let Some(generation) = current.generation.as_ref() else {
                return;
            };
            generation.clone()
        };
        generation.retire();
        for pool in generation.pools() {
            pool.wait_closed().await;
        }
    }

    pub(super) fn retire_if_current(&self, failed: &Arc<PoolGeneration>) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !current.closed
            && current
                .generation
                .as_ref()
                .is_some_and(|generation| Arc::ptr_eq(generation, failed))
        {
            failed.retire();
            current.generation.take();
        }
    }

    pub(super) fn disconnect(&self) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        current.closed = false;
        if let Some(generation) = current.generation.take() {
            generation.retire();
        }
    }
}

impl Drop for ConnectionPools {
    fn drop(&mut self) {
        if self.lifecycle.get().is_some() {
            self.disconnect();
        }
    }
}
