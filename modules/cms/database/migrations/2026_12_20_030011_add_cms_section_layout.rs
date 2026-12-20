use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_sections";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "layout").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("layout", 16).nullable();
                    })
                    .await?;
            }

            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();

            if schema.has_column(TABLE, "layout").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["layout"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
