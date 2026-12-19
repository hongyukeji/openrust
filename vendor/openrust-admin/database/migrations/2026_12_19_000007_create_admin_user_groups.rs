use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000007_create_admin_user_groups.rs",
    &Groups,
)];
struct Groups;
impl Migration for Groups {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema
                .create("admin_user_groups", |t| {
                    t.id();
                    t.string("name", 100);
                    t.string("code", 64);
                    t.string("description", 500);
                    t.integer("enabled");
                    t.unique(&["code"], None);
                })
                .await?;
            schema
                .create("admin_group_members", |t| {
                    t.unsigned_big_integer("group_id");
                    t.unsigned_big_integer("user_id");
                    t.unique(&["group_id", "user_id"], None);
                    t.index(&["user_id"], None);
                })
                .await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema.drop_if_exists("admin_group_members").await?;
            schema.drop_if_exists("admin_user_groups").await
        })
    }
}
