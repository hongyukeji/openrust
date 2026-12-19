use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000015_add_admin_department_management.rs",
    &DepartmentManagement,
)];

struct DepartmentManagement;
impl Migration for DepartmentManagement {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .table("admin_departments", |table| {
                    table.unsigned_big_integer("leader_id").default(0_i64);
                    table.integer("sort_order").default(0_i64);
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
                .table("admin_departments", |table| {
                    table.drop_column(&["leader_id", "sort_order"]);
                })
                .await
        })
    }
}
