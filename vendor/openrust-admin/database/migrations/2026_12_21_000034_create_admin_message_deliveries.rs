use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;

impl Migration for Definition {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("admin_message_deliveries", |table| {
                    table.id();
                    table.unsigned_big_integer("batch_id");
                    table.unsigned_big_integer("user_id");
                    table.string("status", 24);
                    table.string("reason", 48);
                    table.string("masked_address", 32);
                    table.integer("attempt");
                    table.unsigned_big_integer("updated_at");
                    table.unique(&["batch_id", "user_id"], None);
                    table.index(&["batch_id", "status"], None);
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
                .drop_if_exists("admin_message_deliveries")
                .await
        })
    }
}
