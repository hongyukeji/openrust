use super::{
    identity::{hash_field, hex},
    lease::assignment,
};
use crate::{Error, Result};
use aws_lc_rs::digest::{Context, SHA256};
use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult, Transaction,
    migrations::{Migration, MigrationContext},
    query::Record,
};

const TABLE: &str = "webhook_stream_versions";

/// 在业务写库注册。清理接收历史不能重置已应用的版本。
pub struct WebhookVersionTable;

impl Migration for WebhookVersionTable {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create(TABLE, |table| {
                    table.string("stream_key", 64).primary();
                    table.big_integer("applied_version").default(-1_i64);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = ctx.query_table(TABLE)
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration("仍有 Webhook 业务版本记录"));
            }
            ctx.get_schema_builder().drop_if_exists(TABLE).await
        })
    }
}

/// 仅用于带单调版本的完整快照。返回 true 后在同一事务写入业务状态；失败须回滚。
pub async fn advance_version(
    tx: &mut Transaction,
    scope: &str,
    source: &str,
    resource: &str,
    version: i64,
) -> Result<bool> {
    if tx.transaction_level() == 0 || version < 0 {
        return Err(Error::InvalidConfig("webhook.version"));
    }
    let mut hash = Context::new(&SHA256);
    for field in [scope, source, resource] {
        if field.trim().is_empty() {
            return Err(Error::InvalidConfig("webhook.stream"));
        }
        hash_field(&mut hash, field.as_bytes());
    }
    let key = hex(hash);
    // 冲突时仅写回主键，绝不以初始值覆盖另一事务已提交的版本。
    let row = Record::from([("stream_key".into(), key.as_str().into())]);
    tx.table(TABLE)
        .upsert(&[row], &["stream_key"], Some(&["stream_key"]))
        .await?;
    Ok(tx
        .table(TABLE)
        .r#where("stream_key", "=", key.as_str())
        .r#where("applied_version", "<", version)
        .update_with(
            [assignment("applied_version", version)]
                .into_iter()
                .collect(),
        )
        .await?
        == 1)
}
