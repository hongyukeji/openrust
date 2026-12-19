use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000023_add_admin_primary_assignment.rs",
    &PrimaryAssignment,
)];

struct PrimaryAssignment;
const TABLE: &str = "admin_assignments";
const INDEX: &str = "admin_assignments_one_primary";

impl Migration for PrimaryAssignment {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            // 1 表示主职；NULL 不参与唯一冲突。升级时不擅自指定旧任职的优先级。
            if !schema.has_column(TABLE, "is_primary").await? {
                schema
                    .table(TABLE, |t| {
                        t.integer("is_primary").nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["user_id", "is_primary"], Some(INDEX));
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_unique(INDEX);
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "is_primary").await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_column(&["is_primary"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
