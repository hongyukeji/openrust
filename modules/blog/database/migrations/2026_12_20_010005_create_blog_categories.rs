use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_categories", |table| {
                    table.id();
                    table.unsigned_big_integer("author_id");
                    table.big_integer("revision").default(1_i64);
                    table.unsigned_big_integer("parent_id").default(0_i64);
                    table.string("name", 80);
                    table.index(&["author_id","parent_id","name"],None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_categories")
                .await
        })
    }
}
