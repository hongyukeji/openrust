use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub struct AddWebhookDeferredKey;
pub(crate) static MIGRATION: AddWebhookDeferredKey = AddWebhookDeferredKey;

impl Migration for AddWebhookDeferredKey {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .table("webhook_calls", |table| {
                    table.string("processing_deferred_key", 64).nullable();
                    table.index(
                        &["scope_key", "processing_deferred_key", "processing_next_at"],
                        Some("webhook_deferred_lookup"),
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
                .table("webhook_calls", |table| {
                    table.drop_index("webhook_deferred_lookup");
                    table.drop_column(&["processing_deferred_key"]);
                })
                .await
        })
    }
}
