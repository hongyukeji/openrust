use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct AddClaimDeadlineToAiGatewayImageTasks;
pub(crate) static MIGRATION: AddClaimDeadlineToAiGatewayImageTasks =
    AddClaimDeadlineToAiGatewayImageTasks;

impl Migration for AddClaimDeadlineToAiGatewayImageTasks {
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
                .table("ai_gateway_image_tasks", |table| {
                    table.big_integer("claim_deadline").nullable();
                    table.index(
                        &["status", "claim_deadline"],
                        Some("ai_gateway_image_claim_index"),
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
                .table("ai_gateway_image_tasks", |table| {
                    table.drop_index("ai_gateway_image_claim_index");
                    table.drop_column(&["claim_deadline"]);
                })
                .await
        })
    }
}
