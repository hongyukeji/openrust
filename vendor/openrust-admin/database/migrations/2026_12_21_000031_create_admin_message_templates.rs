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
                .create("admin_message_templates", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.string("code", 64);
                    table.string("locale", 35);
                    table.string("channel", 16);
                    table.unsigned_big_integer("revision");
                    table.unsigned_big_integer("published_version");
                    table.integer("enabled");
                    table.long_text("draft");
                    table.unique(&["owner_id", "code", "locale", "channel"], None);
                    table.index(&["owner_id", "channel", "locale", "enabled"], None);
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
                .drop_if_exists("admin_message_templates")
                .await
        })
    }
}
