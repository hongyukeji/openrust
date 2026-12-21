use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_placements", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.big_integer("revision").default(1_i64);
                    table.string("handle", 48);
                    table.string("title", 100);
                    table.boolean("visible").default(false);
                    table.unique(&["owner_id", "handle"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_placements")
                .await
        })
    }
}
