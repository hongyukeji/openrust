use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct Definition;

impl Migration for Definition {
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
            context
                .get_schema_builder()
                .create("ai_gateway_gemini_batches", |table| {
                    table.string("id", 26).primary();
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("provider", 255);
                    table.string("model", 255);
                    table.string("upstream_model", 255);
                    table.string("upstream_name", 136).nullable();
                    table.string("upstream_identity", 64).nullable().unique();
                    table.string("endpoint", 32);
                    table.integer("item_count");
                    table.big_integer("deleted_at").nullable();
                    table.index(
                        &["owner", "id"],
                        Some("ai_gateway_gemini_batches_owner_idx"),
                    );
                    table.string("idempotency_scope", 64).nullable();
                    table.string("request_digest", 64).nullable();
                    table.unique(
                        &["idempotency_scope"],
                        Some("ai_gateway_gemini_batch_idempotency"),
                    );
                    table.big_integer("downloaded_at").nullable();
                    table.big_integer("output_deleted_at").nullable();
                    table.string("parent_id", 26).nullable();
                    table.long_text("result_keys").nullable();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .drop_if_exists("ai_gateway_gemini_batches")
                .await
        })
    }
}
