use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_18_000001_create_admin_media.rs",
    &Media,
)];

struct Media;
impl Migration for Media {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("admin_media", |table| {
                    table.id();
                    table.unsigned_big_integer("user_id");
                    table.string("name", 255);
                    table.string("path", 180);
                    table.string("mime", 100);
                    table.unsigned_big_integer("bytes");
                    table.index(&["user_id", "id"], None);
                    table.unique(&["path"], None);
                })
                .await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .drop_if_exists("admin_media")
                .await
        })
    }
}
