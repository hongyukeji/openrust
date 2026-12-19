use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_18_000004_create_admin_todos.rs",
    &Todos,
)];

struct Todos;

impl Migration for Todos {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("admin_todos", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.string("title", 160);
                    table.long_text("content").nullable();
                    table.string("priority", 16);
                    table.string("status", 16);
                    table.index(&["owner_id", "status", "id"], None);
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
                .drop_if_exists("admin_todos")
                .await
        })
    }
}
