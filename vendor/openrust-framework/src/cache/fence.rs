//! 独立于缓存拓扑的写库栅栏。所有竞争者必须共享同一份不可回退的代次表。

use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseResult, Driver, Transaction,
    migrations::{Migration, MigrationContext},
    query::Record,
};
use std::time::Duration;

const TABLE: &str = "cache_fences";

pub struct FenceTable;
impl Migration for FenceTable {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.schema()
                .create(TABLE, |t| {
                    t.string("resource", 180).primary();
                    t.big_integer("generation").default(0);
                    t.big_integer("expires_ms").default(0);
                    t.integer("touch_flag").default(0);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(q) = ctx.query_table(TABLE)
                && q.exists().await?
            {
                return Err(DatabaseError::InvalidMigration("仍有栅栏代次"));
            }
            ctx.schema().drop_if_exists(TABLE).await
        })
    }
}

/// 代次只在成功取得租约后发布。释放不删除行，防止旧代次再次生效。
pub struct Fence {
    db: Connection,
    resource: String,
    generation: i64,
}

fn clock(driver: Driver) -> &'static str {
    match driver {
        Driver::Sqlite => "cast((julianday('now') - 2440587.5) * 86400000 as integer)",
        Driver::Postgres => "floor(extract(epoch from clock_timestamp()) * 1000)::bigint",
        Driver::MySql | Driver::MariaDb => "floor(unix_timestamp(current_timestamp(3)) * 1000)",
        Driver::SqlServer => "datediff_big(millisecond, '19700101', sysutcdatetime())",
    }
}

fn millis(ttl: Duration) -> DatabaseResult<i64> {
    if ttl.as_millis() == 0 || ttl.as_secs() > 31_536_000 {
        return Err(DatabaseError::InvalidConfiguration("fence.ttl"));
    }
    Ok(ttl.as_millis() as i64)
}

impl Fence {
    pub async fn acquire(
        db: &Connection,
        resource: &str,
        ttl: Duration,
    ) -> DatabaseResult<Option<Self>> {
        let ms = millis(ttl)?;
        if resource.is_empty()
            || resource.len() > 180
            || !resource
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._:-".contains(&b))
        {
            return Err(DatabaseError::InvalidConfiguration("fence.resource"));
        }
        let db = db.clone().outside_transaction();
        let table = db.queue_table(TABLE)?;
        let now = clock(db.driver());
        let mut tx = db.begin_transaction().await?;
        let row = Record::from([("resource".into(), resource.into())]);
        if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
            // 重复插入后再升级共享锁会使多个领取者互相等待，直接取得排他锁。
            tx.statement(&format!("insert into {table} (resource) values (?) on duplicate key update generation=generation"), &[resource.into()]).await?;
        } else if tx.driver() == Driver::Postgres {
            tx.table(TABLE).insert_or_ignore(&[row]).await?;
        } else if let Err(e) = tx.table(TABLE).insert(&[row]).await
            && !e.is_unique_violation()
        {
            return Err(e);
        }
        let sql = format!(
            "update {table} set generation=generation+1, expires_ms={now}+? where resource=? and expires_ms<={now} and generation<9223372036854775807"
        );
        if tx
            .affecting_statement(&sql, &[ms.into(), resource.into()])
            .await?
            != 1
        {
            tx.rollback().await?;
            return Ok(None);
        }
        let generation = tx
            .table(TABLE)
            .r#where("resource", "=", resource)
            .value::<i64>("generation")
            .await?
            .ok_or(DatabaseError::InvalidQuery("fence.generation"))?;
        tx.commit().await?;
        Ok(Some(Self {
            db,
            resource: resource.into(),
            generation,
        }))
    }

    pub fn generation(&self) -> i64 {
        self.generation
    }

    /// 在业务事务中先锁定并校验当前代次，直至提交或回滚才允许继任者接管。
    pub async fn guard(&self, tx: &mut Transaction) -> DatabaseResult<bool> {
        if !tx.belongs_to(&self.db) || tx.transaction_level() == 0 {
            return Err(DatabaseError::InvalidConfiguration("fence.transaction"));
        }
        let sql = self.statement("touch_flag=1-touch_flag")?;
        Ok(tx
            .affecting_statement(
                &sql,
                &[self.resource.as_str().into(), self.generation.into()],
            )
            .await?
            == 1)
    }

    fn statement(&self, assignments: &str) -> DatabaseResult<String> {
        let table = self.db.queue_table(TABLE)?;
        let now = clock(self.db.driver());
        Ok(format!(
            "update {table} set {assignments} where resource=? and generation=? and expires_ms>{now}"
        ))
    }

    pub async fn refresh(&self, ttl: Duration) -> DatabaseResult<bool> {
        let now = clock(self.db.driver());
        let sql = self.statement(&format!("expires_ms={now}+?, touch_flag=1-touch_flag"))?;
        Ok(self
            .db
            .affecting_statement(
                &sql,
                &[
                    millis(ttl)?.into(),
                    self.resource.as_str().into(),
                    self.generation.into(),
                ],
            )
            .await?
            == 1)
    }

    pub async fn release(&self) -> DatabaseResult<bool> {
        Ok(self
            .db
            .affecting_statement(
                &self.statement("expires_ms=0")?,
                &[self.resource.as_str().into(), self.generation.into()],
            )
            .await?
            == 1)
    }
}
