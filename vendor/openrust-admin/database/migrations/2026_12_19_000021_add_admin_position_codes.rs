use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000021_add_admin_position_codes.rs",
    &PositionCodes,
)];

struct PositionCodes;
const TABLE: &str = "admin_positions";
const INDEX: &str = "admin_positions_code_unique";

impl Migration for PositionCodes {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            // NULL 表示由原主键生成编码。旧岗位和任职不需要逐条改写。
            if !schema.has_column(TABLE, "code").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("code", 64).nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["code"], Some(INDEX));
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
            if schema.has_column(TABLE, "code").await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_column(&["code"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
