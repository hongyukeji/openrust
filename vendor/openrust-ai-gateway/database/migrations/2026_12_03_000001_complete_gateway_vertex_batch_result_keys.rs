use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct Definition;

impl Migration for Definition {
    fn can_rollback(&self) -> bool {
        false
    }

    fn get_connection(&self, config: &dyn Repository) -> DatabaseResult<Option<String>> {
        match config.get("ai_gateway.usage.connection") {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(name)) if !name.trim().is_empty() => Ok(Some(name)),
            _ => Err(DatabaseError::InvalidConfiguration(
                "ai_gateway.usage.connection",
            )),
        }
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            // MySQL 在迁移账本写入失败时仍可能保留已提交的 DDL。
            if context
                .get_schema_builder()
                .has_column("ai_gateway_gemini_batches", "result_keys")
                .await?
            {
                return Ok(());
            }
            context
                .get_schema_builder()
                .table("ai_gateway_gemini_batches", |table| {
                    table.long_text("result_keys").nullable();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        _context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            Err(DatabaseError::InvalidMigration(
                "请保留历史 Vertex 批次的结果键",
            ))
        })
    }
}
