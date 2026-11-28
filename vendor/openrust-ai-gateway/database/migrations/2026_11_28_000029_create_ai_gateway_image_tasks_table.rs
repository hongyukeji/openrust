use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct CreateAiGatewayImageTasksTable;
pub(crate) static MIGRATION: CreateAiGatewayImageTasksTable = CreateAiGatewayImageTasksTable;

impl Migration for CreateAiGatewayImageTasksTable {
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
                .create("ai_gateway_image_tasks", |table| {
                    table.string("id", 34).primary();
                    table.string("owner", 64);
                    table.string("status", 16);
                    table.big_integer("created_at");
                    table.big_integer("completed_at").nullable();
                    table.big_integer("expires_at").index();
                    table.integer("http_status").nullable();
                    table.text("response").nullable();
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
                .drop_if_exists("ai_gateway_image_tasks")
                .await
        })
    }
}
