use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_comment_reports", |table| {
                    table.id();
                    table.unsigned_big_integer("article_id");
                    table.unsigned_big_integer("comment_id");
                    table.unsigned_big_integer("reporter_id");
                    table.unsigned_big_integer("author_id");
                    table.unsigned_big_integer("reviewer_id").nullable();
                    table.big_integer("revision").default(1_i64);
                    table.string("state", 16).default("pending");
                    table.string("reason", 500);
                    table.string("decision", 500).nullable();
                    table.string("created_at", 40);
                    table.string("resolved_at", 40).nullable();
                    table.unique(&["comment_id", "reporter_id"], None);
                    table.index(&["state", "id"], None);
                    table.index(&["article_id", "comment_id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_comment_reports")
                .await
        })
    }
}
