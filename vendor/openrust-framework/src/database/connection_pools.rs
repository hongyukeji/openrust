use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::sync::OnceCell;

use super::{DatabaseError, DatabaseResult, connection::Pool, test_owners::ServerTestOwner};

pub(super) const CHECKOUT_PING_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
pub(super) struct PoolLifetime {
    pub(super) idle_timeout: Option<Duration>,
    pub(super) max_lifetime: Option<Duration>,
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
    pub writer: Pool,
    pub schema_credentials: Option<super::migrations::SchemaCredentials>,
    pub postgres_schema_target: Option<super::migrations::PostgresSchemaTarget>,
    pub creation_database: Option<String>,
    pub reader: Option<Pool>,
    pub established: OnceCell<()>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum MysqlEndpoint {
    Tcp(String, u16),
    Socket(PathBuf),
}

impl PoolGeneration {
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
                    if let Some(path) = options.get_socket() {
                        MysqlEndpoint::Socket(path.clone())
                    } else {
                        MysqlEndpoint::Tcp(
                            options.get_host().to_ascii_lowercase(),
                            options.get_port(),
                        )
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
    fn mysql_options(&self) -> Option<Vec<Arc<sqlx::mysql::MySqlConnectOptions>>> {
        match self {
            Self::Mysql(pools) => Some(pools.iter().map(sqlx::Pool::connect_options).collect()),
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

/// Shares pool replacement with every handle for the cached connection.
pub(super) struct ConnectionPools {
    current: Mutex<Option<Arc<PoolGeneration>>>,
    resolve: Box<dyn Fn() -> DatabaseResult<PoolGeneration> + Send + Sync>,
    server_test_owner: Option<ServerTestOwner>,
}

impl ConnectionPools {
    pub(super) fn new(
        initial: PoolGeneration,
        server_test_owner: Option<ServerTestOwner>,
        resolve: impl Fn() -> DatabaseResult<PoolGeneration> + Send + Sync + 'static,
    ) -> Self {
        Self {
            current: Mutex::new(Some(Arc::new(initial))),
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
        if let Some(generation) = current.as_ref() {
            return Ok(generation.clone());
        }
        let generation = Arc::new((self.resolve)()?);
        *current = Some(generation.clone());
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
            .and_then(|options| options.get_database())
            .zip(right.as_ref().and_then(|options| options.get_database()))
            .map(|(left, right)| (left.to_owned(), right.to_owned())))
    }

    pub(super) fn has_reader(&self) -> bool {
        self.current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|generation| generation.reader.is_some())
    }

    pub(super) fn sqlite_test_pools(&self) -> Vec<Pool> {
        let current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        current
            .iter()
            .flat_map(|generation| std::iter::once(&generation.writer).chain(&generation.reader))
            .filter(|pool| matches!(pool, Pool::Sqlite(_) | Pool::NativeSqlite(_)))
            .cloned()
            .collect()
    }

    pub(super) fn retire_if_current(&self, failed: &Arc<PoolGeneration>) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current
            .as_ref()
            .is_some_and(|generation| Arc::ptr_eq(generation, failed))
        {
            failed.retire();
            current.take();
        }
    }

    pub(super) fn disconnect(&self) {
        let mut current = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(generation) = current.take() {
            generation.retire();
        }
    }
}
