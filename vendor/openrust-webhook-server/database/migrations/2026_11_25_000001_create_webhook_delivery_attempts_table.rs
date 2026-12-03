use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub struct CreateWebhookDeliveryAttempts;
pub(crate) static MIGRATION: CreateWebhookDeliveryAttempts = CreateWebhookDeliveryAttempts;

impl Migration for CreateWebhookDeliveryAttempts {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("webhook_delivery_attempts", |table| {
                    table.string("id", 36).primary();
                    table.string("delivery_id", 64);
                    table.integer("number");
                    table.string("outcome", 16);
                    table.integer("http_status").nullable();
                    table.big_integer("started_at");
                    table.big_integer("finished_at").nullable();
                    table.unique(&["delivery_id", "number"], None);
                    table
                        .foreign(&["delivery_id"], None)
                        .references("id")
                        .on("webhook_deliveries")
                        .cascade_on_delete();
                    table.big_integer("transfer_time_micros").nullable();
                    table.integer("transport_failure").nullable();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table("webhook_deliveries")
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration(
                    "Webhook 投递及尝试记录仍在保留期内",
                ));
            }
            context
                .get_schema_builder()
                .drop_if_exists("webhook_delivery_attempts")
                .await
        })
    }
}
