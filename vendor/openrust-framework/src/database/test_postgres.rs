use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sqlx::{PgConnection, PgPool};
use tokio::task::JoinHandle;
use tokio_postgres::Client;

use super::{
    DatabaseError, DatabaseResult, NativePostgresConnectOptions, postgres_native,
    test_owners::TestDatabaseReopen,
};

const MANAGEMENT_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const CURRENT_IDENTITY: &str =
    "SELECT datname, oid::bigint, pg_catalog.shobj_description(oid, 'pg_database')
     FROM pg_catalog.pg_database WHERE datname = pg_catalog.current_database()";
const INVALID_IDENTITY: &str = "PostgreSQL 测试库所有权校验失败";

pub(super) enum TestPool {
    Sqlx(PgPool),
    Native(postgres_native::Pool),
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

pub(crate) struct PostgresTestOwner {
    name: String,
    oid: i64,
    marker: String,
    active: AtomicBool,
    pools: Mutex<Vec<TestPool>>,
}

impl PostgresTestOwner {
    pub(super) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub(super) fn owns_database(&self, name: &str) -> bool {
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
        let mut pools = self
            .pools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let pools = std::mem::take(&mut *pools);
        for pool in &pools {
            pool.retire();
        }
        pools
    }

    pub(super) async fn verify_pool(
        &self,
        connection: &mut PgConnection,
    ) -> Result<(), sqlx::Error> {
        let rejected = || sqlx::Error::Protocol(INVALID_IDENTITY.into());
        let (name, oid, marker): (String, i64, Option<String>) = sqlx::query_as(CURRENT_IDENTITY)
            .fetch_one(connection)
            .await
            .map_err(|_| rejected())?;
        if !self.matches_identity(&name, oid, marker.as_deref()) {
            return Err(rejected());
        }
        Ok(())
    }

    pub(super) async fn verify_native(
        &self,
        client: &tokio_postgres::Client,
    ) -> DatabaseResult<()> {
        let identity = async {
            let row = client.query_one(CURRENT_IDENTITY, &[]).await?;
            Ok::<_, tokio_postgres::Error>(self.matches_identity(
                row.try_get(0)?,
                row.try_get(1)?,
                row.try_get(2)?,
            ))
        }
        .await;
        if identity.is_ok_and(|valid| valid) {
            Ok(())
        } else {
            Err(DatabaseError::InvalidConfiguration(INVALID_IDENTITY))
        }
    }

    fn matches_identity(&self, name: &str, oid: i64, marker: Option<&str>) -> bool {
        self.owns_database(name) && self.oid == oid && marker == Some(&self.marker)
    }
}

pub(crate) struct PostgresTestDatabase {
    pub(crate) owner: Arc<PostgresTestOwner>,
    admin: Option<AdminSession>,
    retained: bool,
}

impl PostgresTestDatabase {
    pub(crate) async fn create(options: &NativePostgresConnectOptions) -> io::Result<Self> {
        let random = || {
            crate::support::Str::uuid()
                .map(|id| id.simple().to_string())
                .map_err(|_| io::Error::other("无法生成 PostgreSQL 测试库标识"))
        };
        let name = format!("test_db_{}", random()?);
        let marker = random()?;
        let admin = AdminSession::connect(options, &name).await?;
        // 库名及所有权标记由十六进制标识生成，不使用配置中的文本作为 SQL 片段。
        admin
            .client
            .batch_execute(&format!("CREATE DATABASE \"{name}\""))
            .await
            .map_err(|_| failure(&name, "无法确认创建测试库"))?;
        admin
            .client
            .batch_execute(&format!("COMMENT ON DATABASE \"{name}\" IS '{marker}'"))
            .await
            .map_err(|_| failure(&name, "无法设置所有权标记"))?;
        let (oid, stored_marker) = identity(&admin.client, &name)
            .await?
            .ok_or_else(|| failure(&name, "无法读取测试库标识"))?;
        if stored_marker.as_deref() != Some(&marker) {
            return Err(failure(&name, "所有权标记已改变"));
        }
        Ok(Self::owned(
            admin,
            PostgresTestIdentity { name, oid, marker },
            false,
        ))
    }

    fn owned(admin: AdminSession, identity: PostgresTestIdentity, retained: bool) -> Self {
        Self {
            owner: Arc::new(PostgresTestOwner {
                name: identity.name,
                oid: identity.oid,
                marker: identity.marker,
                active: AtomicBool::new(true),
                pools: Mutex::default(),
            }),
            admin: Some(admin),
            retained,
        }
    }

    pub(crate) fn identity(&self) -> PostgresTestIdentity {
        PostgresTestIdentity {
            name: self.owner.name.clone(),
            oid: self.owner.oid,
            marker: self.owner.marker.clone(),
        }
    }

    pub(crate) async fn reopen(
        options: &NativePostgresConnectOptions,
        proof: PostgresTestIdentity,
    ) -> io::Result<TestDatabaseReopen<Self>> {
        let admin = AdminSession::connect(options, &proof.name).await?;
        let Some((oid, marker)) = identity(&admin.client, &proof.name).await? else {
            return Ok(TestDatabaseReopen::Missing);
        };
        if oid != proof.oid || marker.as_deref() != Some(&proof.marker) {
            return Err(failure(&proof.name, "所有权标记已改变"));
        }
        let database = Self::owned(admin, proof, true);
        if !database.try_lease().await? {
            return Ok(TestDatabaseReopen::Busy);
        }
        Ok(TestDatabaseReopen::Ready(database))
    }

    async fn try_lease(&self) -> io::Result<bool> {
        let name = &self.owner.name;
        let client = &self
            .admin
            .as_ref()
            .expect("PostgreSQL 租约缺少管理会话")
            .client;
        let acquired = client
            .query_one(
                "SELECT pg_catalog.pg_try_advisory_lock(pg_catalog.hashtextextended($1, 0))",
                &[name],
            )
            .await
            .and_then(|row| row.try_get::<_, bool>(0))
            .map_err(|_| failure(name, "无法取得测试槽位租约"))?;
        if !acquired {
            return Ok(false);
        }
        client.query_one(
            "SELECT NOT EXISTS (SELECT 1 FROM pg_catalog.pg_stat_activity WHERE datid::bigint = $1)",
            &[&self.owner.oid],
        ).await
            .and_then(|row| row.try_get(0))
            .map_err(|_| failure(name, "无法核对测试槽位活动连接"))
    }

    pub(crate) async fn lock_slot(&mut self) -> io::Result<()> {
        if !self.try_lease().await? {
            return Err(failure(self.name(), "已有会话正在使用此测试槽位"));
        }
        Ok(())
    }

    pub(crate) fn retain(&mut self) {
        self.retained = true;
    }

    pub(crate) fn name(&self) -> &str {
        &self.owner.name
    }

    pub(crate) async fn close(mut self) -> io::Result<()> {
        let pools = self.owner.deactivate();
        if let Some(admin) = self.admin.take() {
            if self.retained {
                close_pools(self.name(), pools).await?;
                admin.close(self.name()).await?;
            } else {
                cleanup(admin, &self.owner, pools).await?;
            }
        }
        Ok(())
    }
}

impl Drop for PostgresTestDatabase {
    fn drop(&mut self) {
        let pools = self.owner.deactivate();
        if !self.retained
            && let Some(admin) = self.admin.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let owner = self.owner.clone();
            runtime.spawn(async move {
                if let Err(error) = cleanup(admin, &owner, pools).await {
                    eprintln!("{error}");
                }
            });
        }
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PostgresTestIdentity {
    name: String,
    oid: i64,
    marker: String,
}

impl PostgresTestIdentity {
    pub(crate) fn is_valid(&self) -> bool {
        let valid = |text: &str| {
            text.len() == 32
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        };
        self.oid > 0 && self.name.strip_prefix("test_db_").is_some_and(valid) && valid(&self.marker)
    }
}

struct AdminSession {
    client: Client,
    task: JoinHandle<Result<(), tokio_postgres::Error>>,
}

impl AdminSession {
    async fn connect(options: &NativePostgresConnectOptions, name: &str) -> io::Result<Self> {
        let (client, task) = tokio::time::timeout(MANAGEMENT_TIMEOUT, options.connect(()))
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or_else(|| io::Error::other("无法连接 PostgreSQL 测试库管理端"))?;
        client
            .batch_execute("SET lock_timeout = '5s'")
            .await
            .map_err(|_| failure(name, "无法配置管理会话"))?;
        Ok(Self { client, task })
    }

    async fn close(self, name: &str) -> io::Result<()> {
        drop(self.client);
        let mut task = self.task;
        match tokio::time::timeout(CLOSE_TIMEOUT, &mut task).await {
            Ok(Ok(Ok(()))) => Ok(()),
            _ => {
                task.abort();
                Err(failure(name, "无法结束测试槽位租约"))
            }
        }
    }
}

async fn identity(client: &Client, name: &str) -> io::Result<Option<(i64, Option<String>)>> {
    client
        .query_opt(
            "SELECT oid::bigint, pg_catalog.shobj_description(oid, 'pg_database')
         FROM pg_catalog.pg_database WHERE datname = $1",
            &[&name],
        )
        .await
        .and_then(|row| {
            row.map(|row| Ok((row.try_get(0)?, row.try_get(1)?)))
                .transpose()
        })
        .map_err(|_| failure(name, "无法核验所有权标记"))
}

async fn close_pools(name: &str, pools: Vec<TestPool>) -> io::Result<()> {
    tokio::time::timeout(
        CLOSE_TIMEOUT,
        futures_util::future::join_all(pools.iter().map(TestPool::close)),
    )
    .await
    .map_err(|_| failure(name, "尚有测试连接"))?;
    Ok(())
}

async fn cleanup(
    admin: AdminSession,
    owner: &PostgresTestOwner,
    pools: Vec<TestPool>,
) -> io::Result<()> {
    close_pools(&owner.name, pools).await?;
    let identity = identity(&admin.client, &owner.name).await?;
    match identity {
        None => return admin.close(&owner.name).await,
        Some((oid, marker)) if oid == owner.oid && marker.as_deref() == Some(&owner.marker) => {}
        _ => return Err(failure(&owner.name, "所有权标记已改变")),
    }
    admin
        .client
        .batch_execute(&format!("DROP DATABASE \"{}\"", owner.name))
        .await
        .map_err(|_| failure(&owner.name, "无法回收测试库"))?;
    admin.close(&owner.name).await
}

fn failure(name: &str, reason: &str) -> io::Error {
    io::Error::other(format!("PostgreSQL 测试库 {name}：{reason}"))
}
