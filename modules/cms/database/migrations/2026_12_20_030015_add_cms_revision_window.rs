use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entry_revisions";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for column in ["opens_at", "closes_at"] {
                if !schema.has_column(TABLE, column).await? {
                    schema
                        .table(TABLE, |table| {
                            table.big_integer(column).nullable();
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();

            for column in ["closes_at", "opens_at"] {
                if schema.has_column(TABLE, column).await? {
                    schema
                        .table(TABLE, |table| {
                            table.drop_column(&[column]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
