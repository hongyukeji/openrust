use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000011_create_admin_media_references.rs",
    &References,
)];
struct References;
impl Migration for References {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .create("admin_media_references", |t| {
                    t.string("settings_group", 100);
                    t.string("field_name", 100);
                    t.unsigned_big_integer("media_id");
                    t.unique(&["settings_group", "field_name"], Some("admin_media_slot"));
                    t.index(&["media_id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .drop_if_exists("admin_media_references")
                .await
        })
    }
}
