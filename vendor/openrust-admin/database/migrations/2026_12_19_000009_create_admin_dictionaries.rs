use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .create("admin_dictionaries", |t| {
                    t.id();
                    t.string("code", 64);
                    t.unique(&["code"], None);
                    t.string("label", 100);
                    t.string("hant", 100);
                    t.string("en", 100);
                    t.string("description", 500);
                    t.integer("enabled");
                    t.integer("revision");
                    t.long_text("entries");
                })
                .await
        })
    }
    fn down<'a>(&'a self, c: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            c.get_schema_builder()
                .drop_if_exists("admin_dictionaries")
                .await
        })
    }
}
