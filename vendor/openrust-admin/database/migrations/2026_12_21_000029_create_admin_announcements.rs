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
                .create("admin_announcements", |table| {
                    table.id();
                    table.unsigned_big_integer("issuer_id");
                    table.unsigned_big_integer("department_id");
                    table.string("department_name", 255);
                    table.string("title", 160);
                    table.long_text("content");
                    table.string("status", 16);
                    table.unsigned_big_integer("pinned");
                    table.unsigned_big_integer("starts_at");
                    table.unsigned_big_integer("expires_at");
                    table.unsigned_big_integer("published_at");
                    table.unsigned_big_integer("withdrawn_at");
                    table.unsigned_big_integer("recipient_count");
                    table.unsigned_big_integer("revision");
                    table.index(&["issuer_id", "status", "starts_at"], None);
                    table.index(&["status", "pinned", "starts_at"], None);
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
                .drop_if_exists("admin_announcements")
                .await
        })
    }
}
