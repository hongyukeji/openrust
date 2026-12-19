use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000022_add_admin_organization_leader.rs",
    &OrganizationLeader,
)];

struct OrganizationLeader;
const TABLE: &str = "admin_organizations";

impl Migration for OrganizationLeader {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "leader_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.unsigned_big_integer("leader_id").default(0_i64);
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_column(TABLE, "leader_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["leader_id"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
