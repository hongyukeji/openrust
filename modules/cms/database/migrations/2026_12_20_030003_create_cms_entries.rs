use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_entries", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.unsigned_big_integer("model_id");
                    table.big_integer("revision").default(1_i64);
                    table.string("title", 160);
                    table.long_text("content");
                    table.index(&["owner_id", "model_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move { ctx.get_schema_builder().drop_if_exists("cms_entries").await })
    }
}
