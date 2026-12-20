use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_comments", |table| {
                    table.id();
                    table.unsigned_big_integer("article_id");
                    table.unsigned_big_integer("author_id");
                    table.big_integer("parent_id").nullable();
                    table.string("thread_path", 256);
                    table.big_integer("hidden_parents").default(0_i64);
                    table.string("request_id", 48);
                    table.long_text("content");
                    table.string("state", 16).default("pending");
                    table.string("reason", 500).nullable();
                    table.big_integer("revision").default(1_i64);
                    table.string("created_at", 40);
                    table.unique(&["article_id", "author_id", "request_id"], None);
                    table.index(&["article_id", "thread_path"], None);
                    table.index(&["article_id", "state", "hidden_parents"], None);
                    table.index(&["state", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_comments")
                .await
        })
    }
}
