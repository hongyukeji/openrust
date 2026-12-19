use crate::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) const ARCHIVE: &str = "workflow_archives";

/// 可选归档表。存储已结束运行的记录、属性及步骤日志。
pub struct WorkflowArchiveTable;

impl Migration for WorkflowArchiveTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create(ARCHIVE, |table| {
                    table.string("run_id", 36).primary();
                    table.long_text("snapshot");
                    table.timestamp("archived_at", None).use_current();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table(ARCHIVE)
                && query.exists().await?
            {
                return Err(crate::database::DatabaseError::InvalidMigration(
                    "仍有工作流归档",
                ));
            }
            context.get_schema_builder().drop_if_exists(ARCHIVE).await
        })
    }
}

/// 默认数据库工作流 Store 的运行、步骤、等待、恢复值和属性表。
pub struct WorkflowTables;

impl Migration for WorkflowTables {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema
                .create("workflow_runs", |table| {
                    table.string("id", 36).primary();
                    table.string("workflow", None);
                    table.long_text("input");
                    table.long_text("context");
                    table.string("connection", None);
                    table.string("queue", None);
                    table.string("status", 16);
                    table.long_text("output").nullable();
                    table.text("error").nullable();
                    table.timestamp("wake_at", None).nullable();
                    table.integer("wake_nanos");
                    table.timestamp("leased_until", None).nullable();
                    table.integer("lease_nanos").default(0);
                    table.string("lease_token", 36).nullable();
                    table.timestamp("created_at", None);
                    table.timestamp("finished_at", None).nullable();
                    table.string("unique_key", None).nullable().unique();
                    table.boolean("purge_data").default(false);
                    table.index(&["workflow", "id"], None);
                    table.index(&["status", "wake_at"], None);
                    table.index(&["finished_at"], None);
                })
                .await?;
            schema
                .create("workflow_steps", |table| {
                    table.id();
                    table.string("run_id", 36);
                    table.string("kind", 8);
                    table.string("name", None);
                    table.string("status", 16);
                    table.integer("tries");
                    table.long_text("output").nullable();
                    table.text("error").nullable();
                    table.timestamp("wake_at", None).nullable();
                    table.integer("wake_nanos");
                    table.timestamp("started_at", None);
                    table.timestamp("finished_at", None).nullable();
                    table.unique(&["run_id", "kind", "name"], None);
                })
                .await?;
            schema
                .create("workflow_waits", |table| {
                    table.string("token", None).primary();
                    table.string("run_id", 36);
                    table.integer("number").nullable();
                    table.timestamp("resumed_at", None).nullable();
                    table.index(&["run_id"], None);
                })
                .await?;
            schema
                .create("workflow_resumes", |table| {
                    table.string("run_id", 36);
                    table.string("token", None);
                    table.big_integer("number");
                    table.long_text("value");
                    table.timestamp("created_at", None);
                    table.primary(&["run_id", "token", "number"], None);
                })
                .await?;
            schema
                .create("workflow_attributes", |table| {
                    table.string("run_id", 36);
                    table.string("name", None);
                    table.string("value", None);
                    table.primary(&["run_id", "name"], None);
                    table.index(&["name", "value"], None);
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            for table in [
                "workflow_attributes",
                "workflow_resumes",
                "workflow_waits",
                "workflow_steps",
                "workflow_runs",
            ] {
                schema.drop_if_exists(table).await?;
            }
            Ok(())
        })
    }
}
