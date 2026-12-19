use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .table("admin_media", |t| {
                    t.unsigned_big_integer("uploaded_at").nullable();
                    t.unsigned_big_integer("width").nullable();
                    t.unsigned_big_integer("height").nullable();
                    t.index(&["uploaded_at", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .table("admin_media", |t| {
                    t.drop_index_columns(&["uploaded_at", "id"]);
                    t.drop_column(&["uploaded_at", "width", "height"]);
                })
                .await
        })
    }
}
