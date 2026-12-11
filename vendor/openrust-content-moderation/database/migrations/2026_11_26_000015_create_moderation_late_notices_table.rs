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
        .create("moderation_late_notices", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("review_id", 36);
            table.string("kind", 24);
            table.string("review_state", 16);
            table.big_integer("observed_at");
            table.string("receipt_id", 36).nullable();
            table.index(
                &["scope_key", "review_id"],
                Some("moderation_late_notice_scope"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_late_notices")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核迟到诊断记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_late_notices")
        .await
}
