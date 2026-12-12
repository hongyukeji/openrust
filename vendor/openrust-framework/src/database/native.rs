use std::{
    any::Any,
    fmt, io,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::Arc,
    time::Duration,
};

use sqlx::{ConnectOptions as _, Connection as _, Database, pool::PoolConnection};

use super::{
    Connection, DatabaseError, DatabaseResult, Transaction,
    connection::{Lease, PhysicalConnection, Pool},
    connection_pools::PoolGroup,
    test_transaction,
    transaction::{self, TransactionLease},
};

/// 保留数据库驱动类型的应用连接。与普通 `Connection` 共享连接池和应用作用域。
pub struct TypedConnection<DB: Database> {
    connection: Connection,
    driver: PhantomData<fn() -> DB>,
}

impl<DB: Database> Clone for TypedConnection<DB> {
    fn clone(&self) -> Self {
        Self {
            connection: self.connection.clone(),
            driver: PhantomData,
        }
    }
}

impl<DB: Database> Deref for TypedConnection<DB> {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        &self.connection
    }
}

impl<DB: Database> fmt::Debug for TypedConnection<DB> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedConnection")
            .field("name", &self.get_name())
            .field("backend", &DB::NAME)
            .finish()
    }
}

impl Connection {
    /// 检查此连接的驱动类型，保留连接原有的事务选择和应用配置。
    pub fn typed<DB: Database>(&self) -> DatabaseResult<TypedConnection<DB>> {
        self.pools.generation()?.writer.native_pools::<DB>()?;
        Ok(TypedConnection {
            connection: self.clone(),
            driver: PhantomData,
        })
    }
}

impl<DB: Database> TypedConnection<DB> {
    /// 将此句柄的查询和原生池借用放在当前事务之外。
    pub fn outside_transaction(mut self) -> Self {
        self.connection = self.connection.outside_transaction();
        self
    }

    /// 从写库取用 SQLx 连接。用完后归还池，驱动调用不派发框架查询事件。
    pub async fn acquire(&self) -> DatabaseResult<PoolConnection<DB>> {
        self.ensure_native_pool_access()?;
        if transaction::joined(Some(&self.connection))?.is_some() {
            return Err(DatabaseError::UnsupportedOperation(
                "当前连接存在活动事务，请使用 Transaction::native 或 outside_transaction()",
            ));
        }
        loop {
            let generation = self.pools.generation()?;
            self.establish_generation(&generation).await?;
            let pools = generation.writer.native_pools::<DB>()?;
            match checkout_pools(&pools).await {
                Err(sqlx::Error::PoolClosed)
                    if !Arc::ptr_eq(&generation, &self.pools.generation()?) =>
                {
                    continue;
                }
                result => return result.map_err(DatabaseError::driver("connect")),
            }
        }
    }

    /// 返回当前世代的首选 SQLx 写库池，用于跟踪其生命周期。
    #[doc(hidden)]
    pub async fn native_pool(&self) -> DatabaseResult<sqlx::Pool<DB>> {
        self.ensure_native_pool_access()?;
        let generation = self.pools.generation()?;
        self.establish_generation(&generation).await?;
        let pools = generation.writer.native_pools::<DB>()?;
        Ok(pools.first().expect("已配置写库连接池").clone())
    }

    fn ensure_native_pool_access(&self) -> DatabaseResult<()> {
        self.ensure_real_operation()?;
        if test_transaction::active(&self.connection) {
            return Err(DatabaseError::UnsupportedOperation(
                "回滚型测试作用域无法取用独立的 SQLx 池连接",
            ));
        }
        Ok(())
    }
}

impl PoolGroup {
    fn native_pools<DB: Database>(&self) -> DatabaseResult<Vec<sqlx::Pool<DB>>> {
        let mut pools = Vec::new();
        for pool in self.pools() {
            pools.extend(pool.native_pools::<DB>()?.iter().cloned());
        }
        Ok(pools)
    }
}

impl Pool {
    fn native_pools<DB: Database>(&self) -> DatabaseResult<&[sqlx::Pool<DB>]> {
        fn one<DB: Database>(pool: &dyn Any) -> Option<&[sqlx::Pool<DB>]> {
            pool.downcast_ref().map(std::slice::from_ref)
        }

        match self {
            Self::Sqlite(pool) => one(pool),
            Self::Postgres(pool, _) => one(pool),
            Self::Mysql(pools) => (pools as &dyn Any)
                .downcast_ref::<Arc<[sqlx::Pool<DB>]>>()
                .map(Arc::as_ref),
            Self::NativeSqlite(_)
            | Self::NativePostgres(_)
            | Self::NativeMysql(_)
            | Self::SqlServer(_) => None,
        }
        .ok_or(DatabaseError::UnsupportedOperation(
            "连接与请求的原生 SQLx 驱动不匹配",
        ))
    }
}

pub(super) async fn checkout_pools<DB: Database>(
    pools: &[sqlx::Pool<DB>],
) -> Result<PoolConnection<DB>, sqlx::Error> {
    let (last, alternatives) = pools.split_last().expect("至少配置了一个写库池");
    for pool in alternatives {
        if let Ok(connection) = checkout_pool(pool).await {
            return Ok(connection);
        }
    }
    checkout_pool(last).await
}

pub(super) async fn checkout_pool<DB: Database>(
    pool: &sqlx::Pool<DB>,
) -> Result<PoolConnection<DB>, sqlx::Error> {
    let delay = Duration::from_secs(3);
    if !matches!(DB::NAME, "MySQL" | "PostgreSQL")
        || pool.size() != 0
        || pool.options().get_acquire_timeout() <= delay
    {
        return pool.acquire().await;
    }

    // SQLx 对拒绝连接自动重试。空池连接长期未完成时，直接核对驱动的连接结果。
    let probe = async {
        tokio::time::sleep(delay).await;
        let options = pool.connect_options();
        match options.connect().await {
            Err(sqlx::Error::Io(source)) if source.kind() == io::ErrorKind::ConnectionRefused => {
                let endpoint = connection_endpoint(options.as_ref());
                sqlx::Error::Io(io::Error::new(
                    source.kind(),
                    RefusedEndpoint { endpoint, source },
                ))
            }
            Ok(connection) => {
                let _ = connection.close().await;
                std::future::pending().await
            }
            Err(_) => std::future::pending().await,
        }
    };
    tokio::select! {
        result = pool.acquire() => result,
        error = probe => Err(error),
    }
}

fn connection_endpoint(options: &dyn Any) -> String {
    let (host, port) =
        if let Some(options) = options.downcast_ref::<sqlx::postgres::PgConnectOptions>() {
            if let Some(directory) = options.get_socket() {
                return directory
                    .join(format!(".s.PGSQL.{}", options.get_port()))
                    .display()
                    .to_string();
            }
            (options.get_host(), options.get_port())
        } else if let Some(options) = options.downcast_ref::<sqlx::mysql::MySqlConnectOptions>() {
            if let Some(socket) = options.get_socket() {
                return socket.display().to_string();
            }
            (options.get_host(), options.get_port())
        } else {
            return String::new();
        };
    host_port_endpoint(host, port)
}

pub(super) fn host_port_endpoint(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

#[derive(Debug)]
pub(super) struct RefusedEndpoint {
    pub(super) endpoint: String,
    pub(super) source: io::Error,
}

impl fmt::Display for RefusedEndpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.endpoint, self.source)
    }
}

impl std::error::Error for RefusedEndpoint {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

impl PhysicalConnection {
    pub(super) fn sqlx<DB: Database>(&self) -> Option<&DB::Connection> {
        let connection: &dyn Any = match self {
            Self::Sqlite(lease) => &*lease.connection,
            Self::Mysql(lease) => &*lease.connection,
            Self::Postgres(lease, _) => &*lease.connection,
            Self::NativeSqlite(_)
            | Self::NativePostgres(_)
            | Self::NativeMysql(_)
            | Self::SqlServer(_) => return None,
        };
        connection.downcast_ref()
    }

    fn sqlx_mut<DB: Database>(&mut self) -> Option<&mut DB::Connection> {
        Some(&mut *self.sqlx_lease::<DB>()?.connection)
    }

    pub(super) fn sqlx_lease<DB: Database>(&mut self) -> Option<&mut Lease<DB>> {
        let lease: &mut dyn Any = match self {
            Self::Sqlite(lease) => lease,
            Self::Mysql(lease) => lease,
            Self::Postgres(lease, _) => lease,
            Self::NativeSqlite(_)
            | Self::NativePostgres(_)
            | Self::NativeMysql(_)
            | Self::SqlServer(_) => return None,
        };
        lease.downcast_mut()
    }
}

/// 持有事务写会话的 SQLx 连接，释放后允许框架查询继续使用事务。
pub struct NativeConnection<'transaction, DB: Database> {
    lease: TransactionLease,
    transaction: PhantomData<&'transaction mut Transaction>,
    driver: PhantomData<fn() -> DB>,
}

impl<'transaction, DB: Database> NativeConnection<'transaction, DB> {
    pub(super) fn from_lease(_: &'transaction mut Transaction, lease: TransactionLease) -> Self {
        Self {
            lease,
            transaction: PhantomData,
            driver: PhantomData,
        }
    }
}

impl<DB: Database> fmt::Debug for NativeConnection<'_, DB> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeConnection")
            .field("backend", &DB::NAME)
            .finish()
    }
}

impl<DB: Database> Deref for NativeConnection<'_, DB> {
    type Target = DB::Connection;

    fn deref(&self) -> &Self::Target {
        self.lease.sqlx::<DB>().expect("已确认事务的 SQLx 驱动")
    }
}

impl<DB: Database> DerefMut for NativeConnection<'_, DB> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.lease.sqlx_mut::<DB>().expect("已确认事务的 SQLx 驱动")
    }
}
