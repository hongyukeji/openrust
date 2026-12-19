use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
    schema::KeySelector,
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000020_unique_admin_department_siblings.rs",
    &SiblingNames,
)];

struct SiblingNames;
const TABLE: &str = "admin_departments";
const ORGANIZATION: &[&str] = &["organization_id", "name"];
const SIBLINGS: &[&str] = &["organization_id", "parent_id", "name"];

impl Migration for SiblingNames {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(replace(ctx, ORGANIZATION, SIBLINGS))
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(replace(ctx, SIBLINGS, ORGANIZATION))
    }
}

async fn replace(ctx: &mut MigrationContext, old: &[&str], new: &[&str]) -> DatabaseResult<()> {
    let mut schema = ctx.get_schema_builder();
    // 先建立新约束。回滚时若已有跨分支同名部门，保留现有约束和业务记录。
    if !schema
        .has_index_with(TABLE, KeySelector::Columns(new), Some("unique"))
        .await?
    {
        schema
            .table(TABLE, |t| {
                t.unique(new, None);
            })
            .await?;
    }
    if schema
        .has_index_with(TABLE, KeySelector::Columns(old), Some("unique"))
        .await?
    {
        schema
            .table(TABLE, |t| {
                t.drop_unique_columns(old);
            })
            .await?;
    }
    Ok(())
}
