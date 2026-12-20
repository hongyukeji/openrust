use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_navigation", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.big_integer("revision").default(1_i64);
                    table.unsigned_big_integer("parent_id").default(0_i64);
                    table.string("title", 100);
                    table.big_integer("position").default(1000000_i64);
                    table.string("area", 8);
                    table.boolean("visible").default(false);
                    table.unsigned_big_integer("entry_id").nullable();
                    table.index(&["visible", "position", "id"], None);
                    table.index(&["owner_id", "parent_id", "position", "id"], None);
                    table.index(&["parent_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_navigation")
                .await
        })
    }
}
