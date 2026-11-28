use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct CreateAiGatewayXaiVideoTasksTable;
pub(crate) static MIGRATION: CreateAiGatewayXaiVideoTasksTable = CreateAiGatewayXaiVideoTasksTable;

impl Migration for CreateAiGatewayXaiVideoTasksTable {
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
                .create("ai_gateway_xai_video_tasks", |table| {
                    table.string("id", 26).primary();
                    table.string("model", 255);
                    table.string("owner", 64);
                    table.string("scope", 64);
                    table.string("upstream_id", 128).nullable();
                    table.string("operation", 16);
                    table.unique(
                        &["scope", "upstream_id"],
                        Some("ai_video_upstream_identity"),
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
                .drop_if_exists("ai_gateway_xai_video_tasks")
                .await
        })
    }
}
