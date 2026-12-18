use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(super) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "modules/forum/database/migrations/2026_12_18_020000_create_forum_topics.rs",
    &Topics,
)];
struct Topics;
impl Migration for Topics {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("forum_topics", |table| {
                    table.id();
                    table.unsigned_big_integer("author_id");
                    table.string("title", 160);
                    table.string("kind", 24);
                    table.long_text("content");
                    table.index(&["author_id", "kind", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("forum_topics")
                .await
        })
    }
}
