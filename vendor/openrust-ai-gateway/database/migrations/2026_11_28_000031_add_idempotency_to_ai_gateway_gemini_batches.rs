use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct AddIdempotencyToAiGatewayGeminiBatches;
pub(crate) static MIGRATION: AddIdempotencyToAiGatewayGeminiBatches =
    AddIdempotencyToAiGatewayGeminiBatches;

impl Migration for AddIdempotencyToAiGatewayGeminiBatches {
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
                .table("ai_gateway_gemini_batches", |table| {
                    table.string("idempotency_scope", 64).nullable();
                    table.string("request_digest", 64).nullable();
                    table.unique(
                        &["idempotency_scope"],
                        Some("ai_gateway_gemini_batch_idempotency"),
                    );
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
                .table("ai_gateway_gemini_batches", |table| {
                    table.drop_unique("ai_gateway_gemini_batch_idempotency");
                    table.drop_column(&["idempotency_scope", "request_digest"]);
                })
                .await
        })
    }
}
