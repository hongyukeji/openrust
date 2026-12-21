use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_page_blocks", |table| {
                    table.id();
                    table.unsigned_big_integer("entry_id");
                    table.big_integer("position");
                    table.string("block_kind", 32);
                    table.text("block_input");
                    table.unique(&["entry_id", "position"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_page_blocks")
                .await
        })
    }
}
