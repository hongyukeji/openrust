use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_model_fields";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "extension").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("extension", 32).nullable();
                    })
                    .await?;
            }

            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();

            if schema.has_column(TABLE, "extension").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["extension"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
