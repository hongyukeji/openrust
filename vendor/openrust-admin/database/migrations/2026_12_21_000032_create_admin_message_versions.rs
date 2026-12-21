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
                .create("admin_message_versions", |table| {
                    table.id();
                    table.unsigned_big_integer("template_id");
                    table.unsigned_big_integer("version");
                    table.unsigned_big_integer("published_at");
                    table.long_text("definition");
                    table.unique(&["template_id", "version"], None);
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
                .drop_if_exists("admin_message_versions")
                .await
        })
    }
}
