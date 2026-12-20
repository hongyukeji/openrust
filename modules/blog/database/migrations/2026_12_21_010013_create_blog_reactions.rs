use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_reactions", |table| {
                    table.unsigned_big_integer("article_id");
                    table.unsigned_big_integer("user_id");
                    table.string("kind", 16);
                    table.unique(&["article_id", "kind", "user_id"], None);
                    table.index(&["user_id", "kind", "article_id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_reactions")
                .await
        })
    }
}
