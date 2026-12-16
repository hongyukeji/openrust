use std::time::Duration;

use mysql_async::{
    ClientIdentity, Conn, DriverError, OptsBuilder, SslOpts, prelude::Queryable as _,
};

use super::{DatabaseError, DatabaseResult, Row, Value, migrations::SchemaCredentials};
use crate::config::database::SslMode;

/// 端点可用于跨库比较和迁移命令，密码和证书由 SchemaCredentials 单独提供。
#[derive(Clone)]
pub(super) struct Endpoint {
    pub host: String,
    pub port: u16,
    pub socket: Option<std::path::PathBuf>,
    pub username: String,
    pub database: Option<String>,
    pub charset: String,
    pub collation: Option<String>,
    pub ssl_mode: SslMode,
}

impl Endpoint {
    pub(super) fn host(mut self, host: &str) -> Self {
        self.host = host.to_owned();
        self
    }
}

mod pool;
pub(super) use pool::{Lease, Pool};
mod query;
pub(super) use query::{cursor_kind, decode};

pub(super) fn supports_native(selected: &Endpoint) -> bool {
    // mysql_async 不为 Unix 套接字建立 TLS，不能静默降级加密要求。
    selected.socket.as_ref().is_none_or(|path| {
        cfg!(unix) && path.to_str().is_some() && matches!(selected.ssl_mode, SslMode::Disable)
    })
}

pub(super) async fn create_database(
    selected: &Endpoint,
    credentials: &SchemaCredentials,
    timeout: Duration,
    sql: &str,
) -> DatabaseResult<()> {
    tokio::time::timeout(timeout, async {
        if !supports_native(selected) {
            return Err(DatabaseError::InvalidConfiguration("unix_socket"));
        }
        let options = connect_options(selected, credentials);
        let mut session = connect(options.into(), selected.ssl_mode)
            .await
            .map_err(error("connect without database"))?;
        session
            .query_drop(sql)
            .await
            .map_err(error("create database"))
    })
    .await
    .map_err(|_| DatabaseError::pool_timeout("create database"))?
}

pub(super) fn connect_options(selected: &Endpoint, credentials: &SchemaCredentials) -> OptsBuilder {
    let ssl = match selected.ssl_mode {
        SslMode::Disable => None,
        SslMode::Allow | SslMode::Require | SslMode::Prefer => Some(
            SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true),
        ),
        SslMode::VerifyCa => Some(SslOpts::default().with_danger_skip_domain_validation(true)),
        SslMode::VerifyFull => Some(SslOpts::default()),
    };
    let ssl = ssl.map(|mut ssl| {
        if let Some(path) = &credentials.ssl_ca {
            ssl = ssl
                .with_root_certs(vec![path.clone().into()])
                .with_disable_built_in_roots(true);
        }
        if let Some((cert, key)) = &credentials.ssl_identity {
            ssl = ssl.with_client_identity(Some(ClientIdentity::new(
                cert.clone().into(),
                key.clone().into(),
            )));
        }
        ssl
    });
    let mut charset = format!("SET NAMES {}", selected.charset.as_str());
    if let Some(collation) = selected.collation.as_deref() {
        charset.push_str(" COLLATE ");
        charset.push_str(collation);
    }
    OptsBuilder::default()
        .ip_or_hostname(selected.host.as_str())
        .tcp_port(selected.port)
        .user(Some(selected.username.as_str()))
        .pass(Some(credentials.password.clone()))
        .prefer_socket(false)
        .socket(
            selected
                .socket
                .as_ref()
                .map(|path| path.to_str().expect("原生 MySQL 套接字路径须为 UTF-8")),
        )
        .ssl_opts(ssl)
        .init(vec![charset])
}

pub(super) async fn connect(
    options: mysql_async::Opts,
    ssl_mode: SslMode,
) -> mysql_async::Result<Conn> {
    // Windows 主线程栈较小，握手不与 Artisan 迁移共用调用栈。超时或取消时中止握手。
    #[cfg(windows)]
    {
        let task = tokio::spawn(handshake(options, ssl_mode));
        tokio_util::task::AbortOnDropHandle::new(task)
            .await
            .map_err(std::io::Error::other)?
    }
    #[cfg(not(windows))]
    handshake(options, ssl_mode).await
}

async fn handshake(options: mysql_async::Opts, ssl_mode: SslMode) -> mysql_async::Result<Conn> {
    crate::tls::install_crypto_provider();
    if matches!(ssl_mode, SslMode::Prefer) {
        match Conn::new(options.clone()).await {
            Err(mysql_async::Error::Driver(DriverError::NoClientSslFlagFromServer)) => {
                Conn::new(OptsBuilder::from_opts(options).ssl_opts(None)).await
            }
            result => result,
        }
    } else {
        Conn::new(options).await
    }
}

fn error(operation: &'static str) -> impl FnOnce(mysql_async::Error) -> DatabaseError {
    move |source| match source {
        mysql_async::Error::Driver(DriverError::StmtParamsMismatch { required, supplied }) => {
            DatabaseError::InvalidBindings {
                expected: usize::from(required),
                actual: supplied,
            }
        }
        source => DatabaseError::Mysql {
            server: super::ServerError::from_mysql(&source),
            operation,
            source,
            query: None,
        },
    }
}
