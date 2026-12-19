use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_18_000002_create_admin_organization.rs",
    &Organization,
)];

struct Organization;
impl Migration for Organization {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            for name in ["admin_departments", "admin_positions"] {
                schema
                    .create(name, |table| {
                        table.id();
                        table.string("name", 100);
                        table.unique(&["name"], None);
                    })
                    .await?;
            }
            schema
                .create("admin_assignments", |table| {
                    table.unsigned_big_integer("user_id");
                    table.unsigned_big_integer("department_id");
                    table.unsigned_big_integer("position_id");
                    table.unique(&["user_id", "department_id", "position_id"], None);
                    table.index(&["department_id", "user_id"], None);
                    table.index(&["position_id"], None);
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
            for table in ["admin_assignments", "admin_positions", "admin_departments"] {
                schema.drop_if_exists(table).await?;
            }
            Ok(())
        })
    }
}
