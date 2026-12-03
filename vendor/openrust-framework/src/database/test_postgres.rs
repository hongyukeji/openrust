use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use sqlx::{ConnectOptions as _, PgConnection, PgPool, postgres::PgConnectOptions};

const MANAGEMENT_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) struct PostgresTestOwner {
    name: String,
    oid: i64,
    marker: String,
    active: AtomicBool,
    pools: Mutex<Vec<PgPool>>,
}

impl PostgresTestOwner {
    pub(super) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub(super) fn owns_database(&self, name: &str) -> bool {
        self.active() && self.name == name
    }

    pub(super) fn attach(&self, pool: &PgPool) {
        let mut pools = self
            .pools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.active() {
            pools.push(pool.clone());
        } else {
            drop(pool.close());
        }
    }

    fn deactivate(&self) -> Vec<PgPool> {
        self.active.store(false, Ordering::Release);
        let mut pools = self
            .pools
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let pools = std::mem::take(&mut *pools);
        for pool in &pools {
            drop(pool.close());
        }
        pools
    }

    pub(super) async fn verify_pool(
        &self,
        connection: &mut PgConnection,
    ) -> Result<(), sqlx::Error> {
        let rejected = || sqlx::Error::Protocol("PostgreSQL 测试库所有权校验失败".into());
        let (name, oid, marker): (String, i64, Option<String>) = sqlx::query_as(
            "SELECT datname, oid::bigint, pg_catalog.shobj_description(oid, 'pg_database')
             FROM pg_catalog.pg_database WHERE datname = pg_catalog.current_database()",
        )
        .fetch_one(connection)
        .await
        .map_err(|_| rejected())?;
        if !self.owns_database(&name) || oid != self.oid || marker.as_deref() != Some(&self.marker)
        {
            return Err(rejected());
        }
        Ok(())
    }
}

pub(crate) struct PostgresTestDatabase {
    pub(crate) owner: Arc<PostgresTestOwner>,
    admin: Option<PgConnection>,
}

impl PostgresTestDatabase {
    pub(crate) async fn create(options: PgConnectOptions) -> io::Result<Self> {
        let random = || {
            crate::support::Str::uuid()
                .map(|id| id.simple().to_string())
                .map_err(|_| io::Error::other("无法生成 PostgreSQL 测试库标识"))
        };
        let name = format!("test_db_{}", random()?);
        let marker = random()?;
        let mut admin = tokio::time::timeout(MANAGEMENT_TIMEOUT, options.connect())
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or_else(|| io::Error::other("无法连接 PostgreSQL 测试库管理端"))?;
        sqlx::query("SET lock_timeout = '5s'")
            .execute(&mut admin)
            .await
            .map_err(|_| failure(&name, "无法配置管理会话"))?;
        // 库名及所有权标记由十六进制标识生成，不使用配置中的文本作为 SQL 片段。
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE \"{name}\"")))
            .execute(&mut admin)
            .await
            .map_err(|_| failure(&name, "无法确认创建测试库"))?;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "COMMENT ON DATABASE \"{name}\" IS '{marker}'"
        )))
        .execute(&mut admin)
        .await
        .map_err(|_| failure(&name, "无法设置所有权标记"))?;
        let oid =
            sqlx::query_scalar("SELECT oid::bigint FROM pg_catalog.pg_database WHERE datname = $1")
                .bind(&name)
                .fetch_one(&mut admin)
                .await
                .map_err(|_| failure(&name, "无法读取测试库标识"))?;
        Ok(Self {
            owner: Arc::new(PostgresTestOwner {
                name,
                oid,
                marker,
                active: AtomicBool::new(true),
                pools: Mutex::default(),
            }),
            admin: Some(admin),
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.owner.name
    }

    pub(crate) async fn close(mut self) -> io::Result<()> {
        let pools = self.owner.deactivate();
        if let Some(admin) = self.admin.take() {
            cleanup(admin, &self.owner, pools).await?;
        }
        Ok(())
    }
}

impl Drop for PostgresTestDatabase {
    fn drop(&mut self) {
        let pools = self.owner.deactivate();
        if let Some(admin) = self.admin.take()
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

async fn cleanup(
    mut admin: PgConnection,
    owner: &PostgresTestOwner,
    pools: Vec<PgPool>,
) -> io::Result<()> {
    tokio::time::timeout(
        CLOSE_TIMEOUT,
        futures_util::future::join_all(pools.iter().map(PgPool::close)),
    )
    .await
    .map_err(|_| failure(&owner.name, "尚有测试连接"))?;
    let identity: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT oid::bigint, pg_catalog.shobj_description(oid, 'pg_database')
         FROM pg_catalog.pg_database WHERE datname = $1",
    )
    .bind(&owner.name)
    .fetch_optional(&mut admin)
    .await
    .map_err(|_| failure(&owner.name, "无法核验所有权标记"))?;
    match identity {
        None => return Ok(()),
        Some((oid, marker)) if oid == owner.oid && marker.as_deref() == Some(&owner.marker) => {}
        _ => return Err(failure(&owner.name, "所有权标记已改变")),
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE \"{}\"",
        owner.name
    )))
    .execute(&mut admin)
    .await
    .map_err(|_| failure(&owner.name, "无法回收测试库"))?;
    Ok(())
}

fn failure(name: &str, reason: &str) -> io::Error {
    io::Error::other(format!("PostgreSQL 测试库 {name}：{reason}"))
}
