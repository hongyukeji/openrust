use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub struct CreateWebhookReplaysTable;
pub(crate) static MIGRATION: CreateWebhookReplaysTable = CreateWebhookReplaysTable;

impl Migration for CreateWebhookReplaysTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("webhook_replays", |table| {
                    table.string("call_id", 36);
                    table.integer("generation");
                    table.string("actor", 128);
                    table.string("reason", 512);
                    table.big_integer("created_at");
                    table.big_integer("expires_at");
                    table.primary(&["call_id", "generation"], None);
                    table
                        .foreign(&["call_id"], None)
                        .references("id")
                        .on("webhook_calls")
                        .cascade_on_delete();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table("webhook_replays")
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration(
                    "Webhook 重放审计仍在保留期内",
                ));
            }
            context
                .get_schema_builder()
                .drop_if_exists("webhook_replays")
                .await
        })
    }
}
