use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};
pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000008_create_admin_data_scopes.rs",
    &Scopes,
)];
struct Scopes;
impl Migration for Scopes {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = c.get_schema_builder();
            schema
                .create("admin_data_scopes", |t| {
                    t.unsigned_big_integer("role_id");
                    t.string("resource", 100);
                    t.string("operation", 16);
                    t.string("mode", 16);
                    t.unique(
                        &["role_id", "resource", "operation"],
                        Some("admin_scopes_key"),
                    );
                })
                .await?;
            schema
                .create("admin_scope_departments", |t| {
                    t.unsigned_big_integer("role_id");
                    t.string("resource", 100);
                    t.string("operation", 16);
                    t.unsigned_big_integer("department_id");
                    t.unique(
                        &["role_id", "resource", "operation", "department_id"],
                        Some("admin_scope_departments_key"),
                    );
                    t.index(&["department_id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = c.get_schema_builder();
            schema.drop_if_exists("admin_scope_departments").await?;
            schema.drop_if_exists("admin_data_scopes").await
        })
    }
}
