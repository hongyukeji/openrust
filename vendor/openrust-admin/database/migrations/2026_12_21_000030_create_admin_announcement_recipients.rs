use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;

impl Migration for Definition {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("admin_announcement_recipients", |table| {
                    table.id();
                    table.unsigned_big_integer("announcement_id");
                    table.unsigned_big_integer("user_id");
                    table.unique(&["announcement_id", "user_id"], None);
                    table.index(&["user_id", "announcement_id"], None);
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .drop_if_exists("admin_announcement_recipients")
                .await
        })
    }
}
