use std::time::Duration;

use mysql_async::{Conn, OptsBuilder, SslOpts, prelude::Queryable as _};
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
    selected.get_socket().is_none()
        && matches!(
            selected.get_ssl_mode(),
            MySqlSslMode::Required | MySqlSslMode::VerifyCa | MySqlSslMode::VerifyIdentity
        )
}

pub(super) async fn create_database(
    selected: &MySqlConnectOptions,
    credentials: &SchemaCredentials,
    timeout: Duration,
    sql: &str,
) -> DatabaseResult<()> {
    tokio::time::timeout(timeout, async {
        if !supports_native(selected) {
            return create_with_sqlx(selected, credentials, sql).await;
        }
        let options = connect_options(selected, credentials)?;
        let mut session = connect(options.into())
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
) -> DatabaseResult<OptsBuilder> {
    let ssl = match selected.get_ssl_mode() {
        MySqlSslMode::Required => SslOpts::default()
            .with_danger_accept_invalid_certs(true)
            .with_danger_skip_domain_validation(true),
        MySqlSslMode::VerifyCa => SslOpts::default().with_danger_skip_domain_validation(true),
        MySqlSslMode::VerifyIdentity => SslOpts::default(),
        _ => return Err(DatabaseError::InvalidConfiguration("ssl_mode")),
    };
    let ssl = match &credentials.ssl_ca {
        Some(path) => ssl
            .with_root_certs(vec![path.clone().into()])
            .with_disable_built_in_roots(true),
        None => ssl,
    };
    let mut charset = format!("SET NAMES {}", selected.get_charset());
    if let Some(collation) = selected.get_collation() {
        charset.push_str(" COLLATE ");
        charset.push_str(collation);
    }
    Ok(OptsBuilder::default()
        .ip_or_hostname(selected.get_host())
        .tcp_port(selected.get_port())
        .user(Some(selected.get_username()))
        .pass(Some(credentials.password.clone()))
        .prefer_socket(false)
        .ssl_opts(Some(ssl))
        .init(vec![charset]))
}

pub(super) async fn connect(options: mysql_async::Opts) -> mysql_async::Result<Conn> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    Conn::new(options).await
}

async fn create_with_sqlx(
    selected: &MySqlConnectOptions,
    credentials: &SchemaCredentials,
    sql: &str,
) -> DatabaseResult<()> {
    // mysql_async 的 TLS 升级仅支持 TCP，Unix 套接字使用 SQLx 握手。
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
    move |source| DatabaseError::Mysql { operation, source }
}
