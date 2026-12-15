mod receipt;

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use mysql_async::prelude::Queryable as _;
use sqlx::{
    ConnectOptions as _, Connection as _, MySqlConnection, MySqlPool, mysql::MySqlConnectOptions,
};

use receipt::{Receipt, valid_hex};

use super::{DatabaseError, DatabaseResult, mysql_native, test_owners::TestDatabaseReopen};

const MARKER: &str = "fixture_owner";
const SESSION_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const ROUTINE_MARKER: &str = "SELECT ROUTINE_COMMENT FROM information_schema.ROUTINES
     WHERE BINARY ROUTINE_SCHEMA = BINARY ? AND ROUTINE_NAME = ?
     AND ROUTINE_TYPE = 'PROCEDURE' AND SECURITY_TYPE = 'INVOKER'";
const POOL_IDENTITY: &str = "SELECT @@server_uuid, DATABASE(), IS_USED_LOCK(?)";

#[derive(Clone)]
pub(crate) enum MySqlTestConnectOptions {
    Sqlx(Box<MySqlConnectOptions>),
    Native(mysql_async::Opts, crate::config::database::SslMode),
}

enum AdminSession {
    Sqlx(MySqlConnection),
    Native(mysql_async::Conn),
}

impl AdminSession {
    async fn first<R>(&mut self, sql: &str, values: &[&str]) -> DatabaseResult<Option<R>>
    where
        R: for<'row> sqlx::FromRow<'row, sqlx::mysql::MySqlRow>
            + mysql_async::prelude::FromRow
            + Send
            + Unpin,
    {
        match self {
            Self::Sqlx(connection) => {
                let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = query.bind(*value);
                }
                query
                    .fetch_optional(connection)
                    .await
                    .map_err(DatabaseError::driver("query test database"))
            }
            Self::Native(connection) => {
                let values = mysql_async::Params::Positional(
                    values.iter().map(|value| (*value).into()).collect(),
                );
                connection
                    .exec_first::<mysql_async::Row, _, _>(sql, values)
                    .await
                    .map_err(mysql_admin_error)?
                    .map(mysql_async::from_row_opt)
                    .transpose()
                    .map_err(|_| DatabaseError::InvalidQuery("无法读取 MySQL 测试库管理结果"))
            }
        }
    }

    async fn execute(&mut self, sql: &str) -> DatabaseResult<()> {
        match self {
            Self::Sqlx(connection) => sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                .execute(connection)
                .await
                .map(|_| ())
                .map_err(DatabaseError::driver("execute test database statement")),
            Self::Native(connection) => connection.query_drop(sql).await.map_err(mysql_admin_error),
        }
    }

    async fn close(self) -> DatabaseResult<()> {
        match self {
            Self::Sqlx(connection) => connection
                .close()
                .await
                .map_err(DatabaseError::driver("close test database")),
            Self::Native(connection) => connection.disconnect().await.map_err(mysql_admin_error),
        }
    }
}

fn mysql_admin_error(source: mysql_async::Error) -> DatabaseError {
    DatabaseError::Mysql {
        operation: "manage test database",
        server: super::ServerError::from_mysql(&source),
        source,
        query: None,
    }
}

pub(super) enum TestPool {
    Sqlx(MySqlPool),
    Native(mysql_native::Pool),
}

impl TestPool {
    fn retire(&self) {
        match self {
            Self::Sqlx(pool) => drop(pool.close()),
            Self::Native(pool) => pool.retire(),
        }
    }

    async fn close(&self) {
        match self {
            Self::Sqlx(pool) => pool.close().await,
            Self::Native(pool) => pool.wait_closed().await,
        }
    }
}

pub(crate) struct MySqlTestOwner {
    name: String,
    token: String,
    server: String,
    session: u64,
    active: AtomicBool,
    pools: Mutex<Vec<TestPool>>,
}

impl MySqlTestOwner {
    pub(crate) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub(crate) fn is_schema(&self, name: &str) -> bool {
        self.active() && self.name == name
    }

    pub(super) fn attach(&self, pool: TestPool) {
        let mut pools = self
            .pools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.active() {
            pools.push(pool);
        } else {
            pool.retire();
        }
    }

    fn deactivate(&self) -> Vec<TestPool> {
        self.active.store(false, Ordering::Release);
        let mut registered = self
            .pools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let pools = std::mem::take(&mut *registered);
        for pool in &pools {
            pool.retire();
        }
        pools
    }

    async fn owns(&self, connection: &mut MySqlConnection) -> Result<bool, sqlx::Error> {
        let marker: Option<String> = sqlx::query_scalar(ROUTINE_MARKER)
            .bind(&self.name)
            .bind(MARKER)
            .fetch_optional(connection)
            .await?;
        Ok(marker.as_deref() == Some(&self.token))
    }

    async fn owns_admin(&self, admin: &mut AdminSession) -> DatabaseResult<bool> {
        let marker: Option<(String,)> = admin.first(ROUTINE_MARKER, &[&self.name, MARKER]).await?;
        Ok(marker.as_ref().map(|(marker,)| marker.as_str()) == Some(&self.token))
    }

    pub(crate) async fn verify_pool(
        &self,
        connection: &mut MySqlConnection,
    ) -> Result<(), sqlx::Error> {
        let rejected = || sqlx::Error::Protocol("test MySQL schema verification failed".into());
        if !self.active() {
            return Err(rejected());
        }
        let identity: (String, Option<String>, Option<u64>) = sqlx::query_as(POOL_IDENTITY)
            .bind(&self.name)
            .fetch_one(&mut *connection)
            .await
            .map_err(|_| rejected())?;
        if identity.0 != self.server
            || identity.1.as_deref() != Some(&self.name)
            || identity.2 != Some(self.session)
            || !self.owns(connection).await.map_err(|_| rejected())?
            || !self.active()
        {
            return Err(rejected());
        }
        Ok(())
    }

    pub(super) async fn verify_native(
        &self,
        connection: &mut mysql_async::Conn,
    ) -> DatabaseResult<()> {
        let rejected =
            || DatabaseError::InvalidConfiguration("test MySQL schema verification failed");
        if !self.active() {
            return Err(rejected());
        }
        let identity: Option<(String, Option<String>, Option<u64>)> = connection
            .exec_first(POOL_IDENTITY, (&self.name,))
            .await
            .map_err(|_| rejected())?;
        if !identity.is_some_and(|(server, schema, holder)| {
            server == self.server
                && schema.as_deref() == Some(&self.name)
                && holder == Some(self.session)
        }) {
            return Err(rejected());
        }
        let marker: Option<String> = connection
            .exec_first(ROUTINE_MARKER, (&self.name, MARKER))
            .await
            .map_err(|_| rejected())?;
        if !self.active() || marker.as_deref() != Some(&self.token) {
            return Err(rejected());
        }
        Ok(())
    }
}

pub(crate) struct MySqlTestDatabase {
    pub(crate) owner: Arc<MySqlTestOwner>,
    admin: Option<AdminSession>,
    receipt: Option<PathBuf>,
    retained: bool,
}

impl MySqlTestDatabase {
    pub(crate) async fn create(
        admin_url: &str,
        journal: Option<&Path>,
    ) -> io::Result<(Self, String)> {
        let mut url = url::Url::parse(admin_url)
            .ok()
            .filter(|url| url.scheme() == "mysql")
            .ok_or_else(|| io::Error::other("expected a MySQL test server URL"))?;
        let database = Self::allocate(connect(admin_url).await?, journal).await?;
        url.set_path(&format!("/{}", database.name()));
        Ok((database, url.into()))
    }

    pub(crate) async fn create_from_options(options: &MySqlTestConnectOptions) -> io::Result<Self> {
        Self::allocate(connect_options(options).await?, None).await
    }

    pub(crate) fn slot_identity(&self) -> MySqlTestIdentity {
        MySqlTestIdentity {
            name: self.owner.name.clone(),
            token: self.owner.token.clone(),
            server: self.owner.server.clone(),
        }
    }

    pub(crate) async fn reopen(
        options: &MySqlTestConnectOptions,
        proof: MySqlTestIdentity,
    ) -> io::Result<TestDatabaseReopen<Self>> {
        let mut admin = connect_options(options).await?;
        let name = &proof.name;
        let (server, session) = identity(&mut admin, name).await?;
        if server != proof.server {
            return Err(failure(name, "测试槽位记录属于另一台服务器"));
        }
        if !try_lease(&mut admin, name).await? {
            return Ok(TestDatabaseReopen::Busy);
        }
        if !select_recorded_schema(&mut admin, name).await? {
            return Ok(TestDatabaseReopen::Missing);
        }
        let owner = Arc::new(MySqlTestOwner {
            name: proof.name,
            token: proof.token,
            server,
            session,
            active: AtomicBool::new(true),
            pools: Mutex::default(),
        });
        if !owner.owns_admin(&mut admin).await.unwrap_or(false) {
            return Err(failure(&owner.name, "测试槽位所有权标记已改变"));
        }
        if !is_idle(&mut admin, &owner.name).await? {
            return Ok(TestDatabaseReopen::Busy);
        }
        Ok(TestDatabaseReopen::Ready(Self {
            owner,
            admin: Some(admin),
            receipt: None,
            retained: true,
        }))
    }

    pub(crate) fn retain(&mut self) {
        self.retained = true;
    }

    pub(crate) fn name(&self) -> &str {
        &self.owner.name
    }

    async fn allocate(mut admin: AdminSession, journal: Option<&Path>) -> io::Result<Self> {
        let random = || {
            crate::support::Str::uuid()
                .map(|id| id.simple().to_string())
                .map_err(|_| io::Error::other("could not generate a MySQL test schema identifier"))
        };
        let name = format!("test_db_{}", random()?);
        let token = random()?;
        let (server, session) = identity(&mut admin, &name).await?;
        lease(&mut admin, &name).await?;
        // The record must exist before CREATE. A record alone never authorizes DROP.
        let receipt = journal
            .map(|directory| Receipt::publish(directory, &name, &server, &token))
            .transpose()?;
        // Both the schema name and the marker token use generated hexadecimal identifiers.
        admin
            .execute(&format!("CREATE DATABASE `{name}`"))
            .await
            .map_err(|_| failure(&name, "database creation was not confirmed"))?;
        admin
            .execute(&format!(
                "CREATE PROCEDURE `{name}`.`{MARKER}`() COMMENT '{token}'
             SQL SECURITY INVOKER BEGIN END"
            ))
            .await
            .map_err(|_| failure(&name, "could not install the ownership marker"))?;
        Ok(Self {
            owner: Arc::new(MySqlTestOwner {
                name,
                token,
                server,
                session,
                active: AtomicBool::new(true),
                pools: Mutex::default(),
            }),
            admin: Some(admin),
            receipt,
            retained: false,
        })
    }

    pub(crate) async fn recover(admin_url: &str, path: &Path) -> io::Result<()> {
        let Some((name, receipt)) = Receipt::read(path)? else {
            return Ok(());
        };
        let mut admin = connect(admin_url).await?;
        let (server, session) = identity(&mut admin, name).await?;
        if server != receipt.server {
            return Err(failure(
                name,
                "the recovery receipt belongs to another server",
            ));
        }
        lease(&mut admin, name).await?;
        if select_recorded_schema(&mut admin, name).await? {
            let owner = MySqlTestOwner {
                name: name.into(),
                token: receipt.token,
                server,
                session,
                active: AtomicBool::new(false),
                pools: Mutex::default(),
            };
            cleanup(admin, &owner, Vec::new()).await?;
        }
        Receipt::remove(path)
    }

    pub(crate) async fn close(mut self) -> io::Result<()> {
        let pools = self.owner.deactivate();
        if let Some(admin) = self.admin.take() {
            if self.retained {
                close_pools(self.name(), pools).await?;
                admin
                    .close()
                    .await
                    .map_err(|_| failure(self.name(), "无法结束测试槽位租约"))?;
            } else {
                cleanup(admin, &self.owner, pools).await?;
                if let Some(receipt) = self.receipt.take() {
                    Receipt::remove(&receipt)?;
                }
            }
        }
        Ok(())
    }
}

impl Drop for MySqlTestDatabase {
    fn drop(&mut self) {
        let pools = self.owner.deactivate();
        if !self.retained
            && let Some(admin) = self.admin.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let owner = self.owner.clone();
            let receipt = self.receipt.take();
            runtime.spawn(async move {
                let result = cleanup(admin, &owner, pools)
                    .await
                    .and_then(|()| receipt.as_deref().map_or(Ok(()), Receipt::remove));
                if let Err(error) = result {
                    eprintln!("{error}");
                }
            });
        }
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MySqlTestIdentity {
    name: String,
    token: String,
    server: String,
}

impl MySqlTestIdentity {
    pub(crate) fn is_valid(&self) -> bool {
        self.name.strip_prefix("test_db_").is_some_and(valid_hex)
            && valid_hex(&self.token)
            && uuid::Uuid::parse_str(&self.server).is_ok()
    }
}

async fn connect_options(options: &MySqlTestConnectOptions) -> io::Result<AdminSession> {
    tokio::time::timeout(SESSION_TIMEOUT, async {
        match options {
            MySqlTestConnectOptions::Sqlx(options) => options
                .connect()
                .await
                .map(AdminSession::Sqlx)
                .map_err(DatabaseError::driver("connect test database")),
            MySqlTestConnectOptions::Native(options, ssl_mode) => {
                mysql_native::connect(options.clone(), *ssl_mode)
                    .await
                    .map(AdminSession::Native)
                    .map_err(mysql_admin_error)
            }
        }
    })
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or_else(|| io::Error::other("无法连接 MySQL 测试库管理端"))
}

async fn select_recorded_schema(admin: &mut AdminSession, name: &str) -> io::Result<bool> {
    // 权限不足也可能使信息架构隐藏数据库，因此直接核对 USE 的服务器结果。
    match admin.execute(&format!("USE `{name}`")).await {
        Ok(_) => Ok(true),
        Err(DatabaseError::Mysql {
            source: mysql_async::Error::Server(error),
            ..
        }) if error.code == 1049 => Ok(false),
        Err(DatabaseError::Driver { source: error, .. })
            if error
                .as_database_error()
                .and_then(|error| error.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>())
                .is_some_and(|error| error.number() == 1049) =>
        {
            Ok(false)
        }
        Err(_) => Err(failure(name, "could not verify the recorded schema")),
    }
}

async fn connect(admin_url: &str) -> io::Result<AdminSession> {
    let url = url::Url::parse(admin_url)
        .ok()
        .filter(|url| url.scheme() == "mysql")
        .ok_or_else(|| io::Error::other("expected a MySQL test server URL"))?;
    let native_driver = url
        .query_pairs()
        .filter(|(key, _)| key == "native_driver")
        .last()
        .map(|(_, value)| value);
    match native_driver.as_deref() {
        None | Some("true") => {
            let root = std::env::current_dir()?;
            let options = super::connectors::mysql_test_url_options(admin_url, &root)
                .map_err(io::Error::other)?;
            return connect_options(&options).await;
        }
        Some("false") => {}
        _ => return Err(io::Error::other("invalid database option native_driver")),
    }
    tokio::time::timeout(SESSION_TIMEOUT, MySqlConnection::connect(admin_url))
        .await
        .ok()
        .and_then(Result::ok)
        .map(AdminSession::Sqlx)
        .ok_or_else(|| io::Error::other("could not connect to the MySQL test server"))
}

async fn identity(admin: &mut AdminSession, name: &str) -> io::Result<(String, u64)> {
    admin
        .first("SELECT @@server_uuid, CONNECTION_ID()", &[])
        .await
        .and_then(|result| result.ok_or(DatabaseError::InvalidQuery("MySQL 管理会话未返回身份")))
        .map_err(|_| failure(name, "could not verify the management session"))
}

async fn lease(admin: &mut AdminSession, name: &str) -> io::Result<()> {
    if try_lease(admin, name).await? {
        return Ok(());
    }
    Err(failure(name, "the lease is already held"))
}

async fn try_lease(admin: &mut AdminSession, name: &str) -> io::Result<bool> {
    let held: Option<(Option<i64>,)> = admin
        .first("SELECT GET_LOCK(?, 0)", &[name])
        .await
        .map_err(|_| failure(name, "could not acquire the lease"))?;
    held.and_then(|(value,)| value)
        .map(|value| value == 1)
        .ok_or_else(|| failure(name, "could not acquire the lease"))
}

async fn close_pools(name: &str, pools: Vec<TestPool>) -> io::Result<()> {
    tokio::time::timeout(
        CLOSE_TIMEOUT,
        futures_util::future::join_all(pools.iter().map(TestPool::close)),
    )
    .await
    .map_err(|_| failure(name, "application pools are still busy"))?;
    Ok(())
}

async fn cleanup(
    mut admin: AdminSession,
    owner: &MySqlTestOwner,
    pools: Vec<TestPool>,
) -> io::Result<()> {
    let name = &owner.name;
    close_pools(name, pools).await?;
    let verify = async {
        loop {
            let identity: Option<(String, u64, Option<u64>)> = admin
                .first(
                    "SELECT @@server_uuid, CONNECTION_ID(), IS_USED_LOCK(?)",
                    &[name],
                )
                .await
                .map_err(|_| failure(name, "could not verify the management session"))?;
            let (server, connection_id, holder) =
                identity.ok_or_else(|| failure(name, "could not verify the management session"))?;
            if server != owner.server
                || connection_id != owner.session
                || holder != Some(owner.session)
            {
                return Err(failure(name, "the management lease changed"));
            }
            if !owner.owns_admin(&mut admin).await.unwrap_or(false) {
                return Err(failure(name, "the ownership marker changed"));
            }
            if is_idle(&mut admin, name).await? {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    tokio::time::timeout(CLOSE_TIMEOUT, verify)
        .await
        .map_err(|_| failure(name, "database is busy or the ownership check timed out"))??;
    tokio::time::timeout(
        CLOSE_TIMEOUT,
        admin.execute(&format!("DROP DATABASE `{name}`")),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .ok_or_else(|| failure(name, "database cleanup was not confirmed"))?;
    Ok(())
}

async fn is_idle(admin: &mut AdminSession, name: &str) -> io::Result<bool> {
    let lost: Option<(String,)> = admin
        .first(
            "SELECT VARIABLE_VALUE FROM performance_schema.global_status
         WHERE VARIABLE_NAME = 'Performance_schema_thread_instances_lost'",
            &[],
        )
        .await
        .map_err(|_| failure(name, "could not verify server activity"))?;
    let threads: Option<(i64, i64)> = admin
        .first(
            "SELECT CAST(COUNT(CASE WHEN PROCESSLIST_ID = CONNECTION_ID() THEN 1 END) AS SIGNED),
         CAST(COUNT(CASE WHEN BINARY PROCESSLIST_DB = BINARY ?
         AND PROCESSLIST_ID <> CONNECTION_ID() THEN 1 END) AS SIGNED)
         FROM performance_schema.threads WHERE TYPE = 'FOREGROUND'",
            &[name],
        )
        .await
        .map_err(|_| failure(name, "could not verify database activity"))?;
    let Some((1, users)) = threads else {
        return Err(failure(name, "server activity information is incomplete"));
    };
    if lost.as_ref().map(|(lost,)| lost.as_str()) != Some("0") {
        return Err(failure(name, "server activity information is incomplete"));
    }
    Ok(users == 0)
}

fn failure(name: &str, reason: &str) -> io::Error {
    io::Error::other(format!("MySQL test schema {name}: {reason}"))
}
