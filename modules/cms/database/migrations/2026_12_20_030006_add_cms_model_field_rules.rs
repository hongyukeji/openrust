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
            if !schema.has_column(TABLE, "is_required").await? {
                schema
                    .table(TABLE, |table| {
                        table.boolean("is_required").nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "max_length").await? {
                schema
                    .table(TABLE, |table| {
                        table.big_integer("max_length").nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "required_with").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("required_with", 48).nullable();
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for column in ["required_with", "max_length", "is_required"] {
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
