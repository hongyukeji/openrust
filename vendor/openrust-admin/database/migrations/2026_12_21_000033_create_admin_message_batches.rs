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
                .create("admin_message_batches", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.unsigned_big_integer("template_id");
                    table.unsigned_big_integer("version");
                    table.string("code", 64);
                    table.string("channel", 16);
                    table.string("token", 48);
                    table.string("guard_name", 255);
                    table.string("provider_name", 255);
                    table.long_text("envelope");
                    table.unsigned_big_integer("scheduled_at");
                    table.unsigned_big_integer("created_at");
                    table.integer("cancelled");
                    table.unique(&["token"], None);
                    table.index(&["owner_id", "created_at"], None);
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
                .drop_if_exists("admin_message_batches")
                .await
        })
    }
}
