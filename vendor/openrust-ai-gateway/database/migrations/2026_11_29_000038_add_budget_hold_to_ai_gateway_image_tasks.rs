use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub struct AddBudgetHoldToAiGatewayImageTasks;
pub(crate) static MIGRATION: AddBudgetHoldToAiGatewayImageTasks =
    AddBudgetHoldToAiGatewayImageTasks;

impl Migration for AddBudgetHoldToAiGatewayImageTasks {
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
                    table.text("budget_hold").nullable();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table("ai_gateway_image_tasks")
                && query.where_not_null("budget_hold").exists().await?
            {
                return Err(DatabaseError::InvalidQuery(
                    "请先处理或清理仍有预算预占的图片任务，再回滚迁移",
                ));
            }
            context
                .get_schema_builder()
                .table("ai_gateway_image_tasks", |table| {
                    table.drop_column(&["budget_hold"]);
                })
                .await
        })
    }
}
