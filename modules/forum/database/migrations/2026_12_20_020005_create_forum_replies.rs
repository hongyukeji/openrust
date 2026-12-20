use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("forum_replies", |table| {
                    table.id();
                    table.unsigned_big_integer("topic_id");
                    table.unsigned_big_integer("author_id");
                    table.big_integer("floor");
                    table.big_integer("revision").default(1_i64);
                    table.big_integer("quoted_floor").nullable();
                    table.string("state", 16).default("visible");
                    table.string("request_id", 64);
                    table.long_text("content");
                    table.string("created_at", 40);
                    table.unique(&["topic_id", "floor"], None);
                    table.unique(&["topic_id", "author_id", "request_id"], None);
                    table.index(&["topic_id", "state", "floor"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("forum_replies")
                .await
        })
    }
}
