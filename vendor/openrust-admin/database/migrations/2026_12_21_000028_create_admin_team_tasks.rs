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
                .create("admin_team_tasks", |table| {
                    table.id();
                    table.unsigned_big_integer("issuer_id");
                    table.unsigned_big_integer("assignee_id");
                    table.unsigned_big_integer("revision");
                    table.unsigned_big_integer("due_at");
                    table.unsigned_big_integer("reminded_at");
                    table.long_text("result");
                    table.string("title", 160);
                    table.long_text("content");
                    table.string("priority", 16);
                    table.string("status", 16);
                    table.index(&["issuer_id", "status", "due_at"], None);
                    table.index(&["assignee_id", "status", "due_at"], None);
                    table.index(&["issuer_id", "reminded_at", "id"], None);
                    table.index(&["assignee_id", "reminded_at", "id"], None);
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
                .drop_if_exists("admin_team_tasks")
                .await
        })
    }
}
