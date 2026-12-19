use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000010_add_admin_department_parent.rs",
    &DepartmentParent,
)];

struct DepartmentParent;
impl Migration for DepartmentParent {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .table("admin_departments", |table| {
                    table.unsigned_big_integer("parent_id").default(0_i64);
                    table.index(&["parent_id"], None);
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
                    table.drop_index_columns(&["parent_id"]);
                    table.drop_column(&["parent_id"]);
                })
                .await
        })
    }
}
