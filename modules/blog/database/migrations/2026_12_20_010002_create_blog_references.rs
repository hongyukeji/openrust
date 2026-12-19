use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_references", |table| {
                    table.id();
                    table.unsigned_big_integer("article_id");
                    table.big_integer("position");
                    table.string("title",160);
                    table.string("kind",16);
                    table.string("url",1024).nullable();
                    table.index(&["article_id","position"],None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_references")
                .await
        })
    }
}
