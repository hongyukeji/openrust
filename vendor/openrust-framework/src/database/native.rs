use std::{any::Any, fmt, io, time::Duration};

use sqlx::{ConnectOptions as _, Connection as _, Database, pool::PoolConnection};

use super::connection::{Lease, PhysicalConnection};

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
