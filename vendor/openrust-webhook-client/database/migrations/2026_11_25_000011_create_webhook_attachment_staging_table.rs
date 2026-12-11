use openrust::database::{
    DatabaseError, DatabaseResult, Transaction, migrations::MigrationDefinition,
};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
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
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("webhook_calls")
            .where_not_null("attachment_reference")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 磁盘附件记录仍在使用",
        ));
    }
    if !transaction.get_connection().pretending()
        && transaction
            .table("webhook_attachment_staging")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 附件暂存登记仍在使用",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_attachment_staging")
        .await
}
