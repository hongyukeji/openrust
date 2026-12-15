use std::time::Duration;

use mysql_async::{
    ClientIdentity, Conn, DriverError, OptsBuilder, SslOpts, prelude::Queryable as _,
};
use sqlx::{
    Connection as _,
    mysql::{MySqlConnectOptions, MySqlConnection, MySqlSslMode},
};

use super::{DatabaseError, DatabaseResult, Row, Value, migrations::SchemaCredentials};

mod pool;
pub(super) use pool::{Lease, Pool};
mod query;
pub(super) use query::{cursor_kind, decode};

pub(super) fn supports_native(selected: &MySqlConnectOptions) -> bool {
    // mysql_async 不为 Unix 套接字建立 TLS，不能静默降级加密要求。
    selected.get_socket().is_none_or(|path| {
        cfg!(unix)
            && path.to_str().is_some()
            && matches!(selected.get_ssl_mode(), MySqlSslMode::Disabled)
    })
}

pub(super) async fn create_database(
    selected: &MySqlConnectOptions,
    credentials: &SchemaCredentials,
    timeout: Duration,
    sql: &str,
    native_driver: bool,
) -> DatabaseResult<()> {
    tokio::time::timeout(timeout, async {
        if !native_driver {
            return create_with_sqlx(selected, credentials, sql).await;
        }
        let options = connect_options(selected, credentials);
        let mut session = connect(options.into(), selected.get_ssl_mode())
            .await
            .map_err(error("connect without database"))?;
        session
            .query_drop(sql)
            .await
            .map_err(error("create database"))
    })
    .await
    .map_err(|_| DatabaseError::driver("create database")(sqlx::Error::PoolTimedOut))?
}

pub(super) fn connect_options(
    selected: &MySqlConnectOptions,
    credentials: &SchemaCredentials,
) -> OptsBuilder {
    let ssl = match selected.get_ssl_mode() {
        MySqlSslMode::Disabled => None,
        MySqlSslMode::Required | MySqlSslMode::Preferred => Some(
            SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true),
        ),
        MySqlSslMode::VerifyCa => Some(SslOpts::default().with_danger_skip_domain_validation(true)),
        MySqlSslMode::VerifyIdentity => Some(SslOpts::default()),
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
    let mut charset = format!("SET NAMES {}", selected.get_charset());
    if let Some(collation) = selected.get_collation() {
        charset.push_str(" COLLATE ");
        charset.push_str(collation);
    }
    OptsBuilder::default()
        .ip_or_hostname(selected.get_host())
        .tcp_port(selected.get_port())
        .user(Some(selected.get_username()))
        .pass(Some(credentials.password.clone()))
        .prefer_socket(false)
        .socket(
            selected
                .get_socket()
                .map(|path| path.to_str().expect("原生 MySQL 套接字路径须为 UTF-8")),
        )
        .ssl_opts(ssl)
        .init(vec![charset])
}

pub(super) async fn connect(
    options: mysql_async::Opts,
    ssl_mode: MySqlSslMode,
) -> mysql_async::Result<Conn> {
    crate::tls::install_crypto_provider();
    if matches!(ssl_mode, MySqlSslMode::Preferred) {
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

async fn create_with_sqlx(
    selected: &MySqlConnectOptions,
    credentials: &SchemaCredentials,
    sql: &str,
) -> DatabaseResult<()> {
    let mut options = MySqlConnectOptions::new()
        .host(selected.get_host())
        .port(selected.get_port())
        .username(selected.get_username())
        .password(&credentials.password)
        .charset(selected.get_charset())
        .ssl_mode(selected.get_ssl_mode());
    if let Some(socket) = selected.get_socket() {
        options = options.socket(socket);
    }
    if let Some(ca) = &credentials.ssl_ca {
        options = options.ssl_ca(ca);
    }
    if let Some((cert, key)) = &credentials.ssl_identity {
        options = options.ssl_client_cert(cert).ssl_client_key(key);
    }
    if let Some(collation) = selected.get_collation() {
        options = options.collation(collation);
    }
    let mut session = MySqlConnection::connect_with(&options)
        .await
        .map_err(DatabaseError::driver("connect without database"))?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut session)
        .await
        .map_err(DatabaseError::driver("create database"))?;
    Ok(())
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
            operation,
            source,
            query: None,
        },
    }
}
