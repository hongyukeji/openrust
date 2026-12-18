use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(super) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "modules/blog/database/migrations/2026_12_18_010000_create_blog_articles.rs",
    &Articles,
)];
struct Articles;
impl Migration for Articles {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("blog_articles", |table| {
                    table.id();
                    table.unsigned_big_integer("author_id");
                    table.string("title", 160);
                    table.string("summary", 500).nullable();
                    table.long_text("content");
                    table.index(&["author_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("blog_articles")
                .await
        })
    }
}
