use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(super) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_18_000006_create_admin_schedule_runs.rs",
    &Runs,
)];
struct Runs;
impl Migration for Runs {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("admin_schedule_runs", |table| {
                    table.id();
                    table.string("task", 64);
                    table.string("status", 20);
                    table.string("source", 16);
                    table.big_integer("ended_at");
                    table.big_integer("elapsed_ms");
                    table.string("reason", 80);
                    table.index(&["task", "id"], None);
                    table.index(&["ended_at"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("admin_schedule_runs")
                .await
        })
    }
}
