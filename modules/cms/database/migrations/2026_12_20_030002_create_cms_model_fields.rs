use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_model_fields", |table| {
                    table.id();
                    table.unsigned_big_integer("model_id");
                    table.big_integer("position");
                    table.string("handle", 48);
                    table.string("label", 100);
                    table.string("kind", 32);
                    table.unique(&["model_id", "handle"], None);
                    table.unique(&["model_id", "position"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_model_fields")
                .await
        })
    }
}
