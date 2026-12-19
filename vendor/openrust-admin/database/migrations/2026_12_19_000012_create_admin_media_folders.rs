use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = c.get_schema_builder();
            schema
                .create("admin_media_folders", |t| {
                    t.id();
                    t.unsigned_big_integer("user_id");
                    t.string("name", 80);
                    t.unique(&["user_id", "name"], Some("admin_media_folder_name"));
                })
                .await?;
            schema
                .table("admin_media", |t| {
                    t.unsigned_big_integer("folder_id").default(0_i64);
                    t.index(&["folder_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = c.get_schema_builder();
            schema
                .table("admin_media", |t| {
                    t.drop_index_columns(&["folder_id", "id"]);
                    t.drop_column(&["folder_id"]);
                })
                .await?;
            schema.drop_if_exists("admin_media_folders").await
        })
    }
}
