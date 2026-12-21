use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_banners", |table| {
                    table.id();
                    table.unsigned_big_integer("placement_id");
                    table.big_integer("position");
                    table.unsigned_big_integer("image_id");
                    table.string("alt_text", 160);
                    table.string("destination", 500);
                    table.string("starts_at", 20);
                    table.string("ends_at", 20);
                    table.unique(&["placement_id", "position"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move { ctx.get_schema_builder().drop_if_exists("cms_banners").await })
    }
}
