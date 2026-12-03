use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub struct CreateWebhookAttachmentStagingTable;
pub(crate) static MIGRATION: CreateWebhookAttachmentStagingTable =
    CreateWebhookAttachmentStagingTable;

impl Migration for CreateWebhookAttachmentStagingTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("webhook_attachment_staging", |table| {
                    table.string("id", 36).primary();
                    table.string("scope_key", 64);
                    table.string("disk", 128);
                    table.big_integer("created_at");
                    table.index(
                        &["scope_key", "created_at"],
                        Some("webhook_attachment_stage_age"),
                    );
                    table.boolean("detached").default(false);
                    table.string("cleanup_token", 36).nullable();
                    table.big_integer("cleanup_until").nullable();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(receipts) = context.query_table("webhook_calls")
                && receipts
                    .where_not_null("attachment_reference")
                    .exists()
                    .await?
            {
                return Err(DatabaseError::InvalidMigration(
                    "Webhook 磁盘附件记录仍在使用",
                ));
            }
            if let Some(staging) = context.query_table("webhook_attachment_staging")
                && staging.exists().await?
            {
                return Err(DatabaseError::InvalidMigration(
                    "Webhook 附件暂存登记仍在使用",
                ));
            }
            context
                .get_schema_builder()
                .drop_if_exists("webhook_attachment_staging")
                .await
        })
    }
}
