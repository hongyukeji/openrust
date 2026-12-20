use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entries";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "page_layout").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("page_layout", 16).nullable();
                    })
                    .await?;
            }

            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();

            if schema.has_column(TABLE, "page_layout").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["page_layout"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
