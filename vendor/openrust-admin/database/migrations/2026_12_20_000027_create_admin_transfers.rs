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
                .create("admin_transfers", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.string("resource", 100);
                    table.string("direction", 12);
                    table.string("format", 8);
                    table.string("status", 16);
                    table.string("guard", 100);
                    table.string("provider", 100);
                    table.string("disk", 64);
                    table.string("file_key", 40).nullable();
                    table.string("checksum", 64);
                    table.long_text("criteria").nullable();
                    table.string("projection", 64).nullable();
                    table.string("batch_id", 64).nullable();
                    table.big_integer("attempt").default(1_i64);
                    table.big_integer("total");
                    table.big_integer("created_at");
                    table.big_integer("expires_at");
                    table.index(&["owner_id", "resource", "id"], None);
                    table.index(&["expires_at", "id"], None);
                    table.index(&["owner_id", "direction", "status", "created_at"], None);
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
                .drop_if_exists("admin_transfers")
                .await
        })
    }
}
