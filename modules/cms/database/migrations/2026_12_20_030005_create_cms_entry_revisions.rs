use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_entry_revisions", |table| {
                    table.id();
                    table.unsigned_big_integer("entry_id");
                    table.big_integer("revision");
                    table.unsigned_big_integer("editor_id");
                    table.string("saved_at", 40);
                    table.big_integer("model_revision");
                    table.long_text("snapshot");
                    table.unique(&["entry_id", "revision"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_entry_revisions")
                .await
        })
    }
}
