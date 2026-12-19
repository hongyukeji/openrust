use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_article_revisions", |table| {
                    table.id();
                    table.unsigned_big_integer("article_id");
                    table.unsigned_big_integer("editor_id");
                    table.string("saved_at", 40);
                    table.big_integer("restored_from").nullable();
                    table.big_integer("revision");
                    table.string("title", 160);
                    table.string("summary", 500).nullable();
                    table.long_text("content");
                    table.unique(&["article_id", "revision"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_article_revisions")
                .await
        })
    }
}
