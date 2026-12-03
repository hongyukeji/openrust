use openrust::{
    contracts::config::Repository,
    database::{
        DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
};

pub(super) struct CreatePulseIngestBatches;
pub(super) static MIGRATION: CreatePulseIngestBatches = CreatePulseIngestBatches;

impl Migration for CreatePulseIngestBatches {
    fn get_connection(&self, config: &dyn Repository) -> DatabaseResult<Option<String>> {
        crate::CreatePulseTables.get_connection(config)
    }

    fn should_run<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<bool>> {
        crate::CreatePulseTables.should_run(context)
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("pulse_ingest_batches", |table| {
                    table.string("id", 36).primary();
                    table.big_integer("expires_at");
                    table.index(&["expires_at"], None);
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
                .drop_if_exists("pulse_ingest_batches")
                .await
        })
    }
}
