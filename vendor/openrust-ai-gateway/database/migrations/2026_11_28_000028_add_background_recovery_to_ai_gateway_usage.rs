use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct AddBackgroundRecoveryToAiGatewayUsage;
pub(crate) static MIGRATION: AddBackgroundRecoveryToAiGatewayUsage =
    AddBackgroundRecoveryToAiGatewayUsage;

impl Migration for AddBackgroundRecoveryToAiGatewayUsage {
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
                .table("ai_gateway_usage", |table| {
                    table.string("background_target", Some(64)).nullable();
                    table.big_integer("background_poll_at").nullable();
                    table.index(
                        &["outcome", "background_poll_at"],
                        Some("ai_gateway_background_poll_index"),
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
                .table("ai_gateway_usage", |table| {
                    table.drop_index("ai_gateway_background_poll_index");
                    table.drop_column(&["background_target", "background_poll_at"]);
                })
                .await
        })
    }
}
