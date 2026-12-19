use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_18_000000_create_admin_tables.rs",
    &Tables,
)];

struct Tables;
impl Migration for Tables {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema
                .create("admin_roles", |table| {
                    table.id();
                    table.string("name", 100);
                    table.unique(&["name"], None);
                })
                .await?;
            schema
                .create("admin_role_users", |table| {
                    table.unsigned_big_integer("role_id");
                    table.unsigned_big_integer("user_id");
                    table.unique(&["user_id", "role_id"], None);
                    table.index(&["role_id"], None);
                })
                .await?;
            schema
                .create("admin_role_permissions", |table| {
                    table.unsigned_big_integer("role_id");
                    table.string("ability", 150);
                    table.unique(&["role_id", "ability"], None);
                })
                .await?;
            schema
                .create("admin_menus", |table| {
                    table.id();
                    table.unsigned_big_integer("parent_id").nullable();
                    table.string("name", 100);
                    table.string("resource", 100).nullable();
                    table.integer("position").default(0);
                    table.index(&["parent_id", "position"], None);
                })
                .await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            for name in [
                "admin_menus",
                "admin_role_permissions",
                "admin_role_users",
                "admin_roles",
            ] {
                context.get_schema_builder().drop_if_exists(name).await?;
            }
            Ok(())
        })
    }
}
