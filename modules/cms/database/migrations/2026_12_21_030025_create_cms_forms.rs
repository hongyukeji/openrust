use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_forms", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.big_integer("revision").default(1_i64);
                    table.unsigned_big_integer("model_id");
                    table.string("title", 160);
                    table.string("kind", 16);
                    table.boolean("visible").default(false);
                    table.big_integer("capacity").nullable();
                    table.string("deadline", 20).nullable();
                    table.unsigned_big_integer("product_id").nullable();
                    table.long_text("definition").nullable();
                    table.index(&["owner_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move { ctx.get_schema_builder().drop_if_exists("cms_forms").await })
    }
}
