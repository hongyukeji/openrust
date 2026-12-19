use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000013_create_admin_media_cleanup.rs",
    &Cleanup,
)];

struct Cleanup;
impl Migration for Cleanup {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .create("admin_media_cleanup", |t| {
                    t.unsigned_big_integer("media_id");
                    t.unsigned_big_integer("user_id");
                    t.string("path", 180);
                    t.unique(&["media_id"], None);
                    t.index(&["user_id", "media_id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .drop_if_exists("admin_media_cleanup")
                .await
        })
    }
}
