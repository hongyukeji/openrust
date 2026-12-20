use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_categories";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "position").await? {
                schema
                    .table(TABLE, |table| {
                        table.big_integer("position").default(1_000_000_i64);
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_column(TABLE, "position").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["position"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
