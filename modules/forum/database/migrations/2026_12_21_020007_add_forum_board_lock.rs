use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_boards";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "locked").await? {
                schema
                    .table(TABLE, |t| {
                        t.boolean("locked").default(false);
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_column(TABLE, "locked").await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_column(&["locked"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
