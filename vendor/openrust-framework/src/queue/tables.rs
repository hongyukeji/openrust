use crate::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};
use crate::localization::__;

/// 默认队列驱动的数据库表。
pub struct QueueTables;

/// 数据库队列的待处理任务表。
pub struct JobsTable;
/// 批次及其任务明细表。
pub struct JobBatchTables;
/// 失败任务表。
pub struct FailedJobsTable;

impl Migration for QueueTables {
    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            JobsTable.up(connection).await?;
            JobBatchTables.up(connection).await?;
            FailedJobsTable.up(connection).await
        })
    }

    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            JobsTable.down(connection).await?;
            JobBatchTables.down(connection).await?;
            FailedJobsTable.down(connection).await
        })
    }
}

impl Migration for JobsTable {
    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = connection.get_schema_builder();
            schema
                .create("jobs", |table| -> DatabaseResult<()> {
                    table.comment(__("schema.tables.jobs", &Default::default())?);
                    table
                        .id()
                        .comment(__("schema.columns.id", &Default::default())?);
                    table
                        .string("queue", None)
                        .comment(__("schema.columns.queue", &Default::default())?);
                    table.index(&["queue", "id"], None);
                    table
                        .long_text("payload")
                        .comment(__("schema.columns.payload", &Default::default())?);
                    table
                        .unsigned_small_integer("attempts")
                        .comment(__("schema.columns.attempts", &Default::default())?);
                    table
                        .unsigned_big_integer("reserved_at")
                        .nullable()
                        .comment(__("schema.columns.reserved_at", &Default::default())?);
                    table
                        .unsigned_big_integer("available_at")
                        .comment(__("schema.columns.available_at", &Default::default())?);
                    table
                        .unsigned_big_integer("created_at")
                        .comment(__("schema.columns.created_at_unix", &Default::default())?);
                    Ok(())
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move { connection.get_schema_builder().drop_if_exists("jobs").await })
    }
}

impl Migration for JobBatchTables {
    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = connection.get_schema_builder();
            schema
                .create("job_batches", |table| -> DatabaseResult<()> {
                    table.comment(__("schema.tables.job_batches", &Default::default())?);
                    table
                        .string("id", None)
                        .primary()
                        .comment(__("schema.columns.id", &Default::default())?);
                    table
                        .string("name", None)
                        .comment(__("schema.columns.batch_name", &Default::default())?);
                    table
                        .integer("total_jobs")
                        .comment(__("schema.columns.total_jobs", &Default::default())?);
                    table
                        .integer("pending_jobs")
                        .comment(__("schema.columns.pending_jobs", &Default::default())?);
                    table
                        .integer("failed_jobs")
                        .comment(__("schema.columns.failed_jobs", &Default::default())?);
                    table
                        .long_text("failed_job_ids")
                        .comment(__("schema.columns.failed_job_ids", &Default::default())?);
                    table
                        .long_text("options")
                        .nullable()
                        .comment(__("schema.columns.options", &Default::default())?);
                    table
                        .integer("cancelled_at")
                        .nullable()
                        .comment(__("schema.columns.cancelled_at", &Default::default())?);
                    table
                        .integer("created_at")
                        .comment(__("schema.columns.created_at_unix", &Default::default())?);
                    table
                        .integer("finished_at")
                        .nullable()
                        .comment(__("schema.columns.finished_at", &Default::default())?);
                    Ok(())
                })
                .await?;
            schema
                .create("job_batch_jobs", |table| -> DatabaseResult<()> {
                    table.comment(__("schema.tables.job_batch_jobs", &Default::default())?);
                    table
                        .string("batch_id", Some(36))
                        .comment(__("schema.columns.batch_id", &Default::default())?);
                    table
                        .string("job_id", Some(36))
                        .comment(__("schema.columns.job_id", &Default::default())?);
                    table
                        .string("status", Some(16))
                        .comment(__("schema.columns.job_status", &Default::default())?);
                    table
                        .long_text("chain_publication")
                        .nullable()
                        .comment(__("schema.columns.chain_publication", &Default::default())?);
                    table.long_text("batch_continuation").nullable().comment(__(
                        "schema.columns.batch_continuation",
                        &Default::default(),
                    )?);
                    table
                        .long_text("batch_callbacks")
                        .nullable()
                        .comment(__("schema.columns.batch_callbacks", &Default::default())?);
                    table.primary(&["batch_id", "job_id"], None);
                    Ok(())
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = connection.get_schema_builder();
            schema.drop_if_exists("job_batch_jobs").await?;
            schema.drop_if_exists("job_batches").await
        })
    }
}

impl Migration for FailedJobsTable {
    fn up<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = connection.get_schema_builder();
            schema
                .create("failed_jobs", |table| -> DatabaseResult<()> {
                    table.comment(__("schema.tables.failed_jobs", &Default::default())?);
                    table
                        .id()
                        .comment(__("schema.columns.id", &Default::default())?);
                    table
                        .string("uuid", None)
                        .unique()
                        .comment(__("schema.columns.uuid", &Default::default())?);
                    table
                        .text("connection")
                        .comment(__("schema.columns.connection", &Default::default())?);
                    table
                        .text("queue")
                        .comment(__("schema.columns.queue", &Default::default())?);
                    table
                        .long_text("payload")
                        .comment(__("schema.columns.payload", &Default::default())?);
                    table
                        .long_text("exception")
                        .comment(__("schema.columns.exception", &Default::default())?);
                    table
                        .timestamp("failed_at", None)
                        .use_current()
                        .comment(__("schema.columns.failed_at", &Default::default())?);
                    table.index(&["failed_at"], None);
                    Ok(())
                })
                .await?;
            Ok(())
        })
    }

    fn down<'a>(
        &'a self,
        connection: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = connection.get_schema_builder();
            schema.drop_if_exists("failed_jobs").await
        })
    }
}
