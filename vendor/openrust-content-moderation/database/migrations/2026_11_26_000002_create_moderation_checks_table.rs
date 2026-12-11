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
        .create("moderation_checks", |table| {
            table.string("id", 36).primary();
            table.string("review_id", 36);
            table.string("kind", 16);
            table.text("modalities");
            table.string("submission", 16);
            table.big_integer("available_at");
            table.unique(&["review_id", "kind"], Some("moderation_review_check_kind"));
            table
                .foreign(&["review_id"], None)
                .references("id")
                .on("moderation_reviews");
            table.big_integer("submit_lease_until").nullable();
            table.string("remote_task_id", 256).nullable();
            table.string("submit_failure", 32).nullable();
            table.integer("query_attempts").default(0);
            table.big_integer("query_lease_until").nullable();
            table.string("query_failure", 32).nullable();
            table.text("assessment").nullable();
            table.big_integer("dispatch_lease_until").nullable();
            table.string("confirmation_callback_id", 36).nullable();
            table.index(
                &["remote_task_id", "review_id"],
                Some("moderation_remote_task"),
            );
            table.string("lookup_hint_id", 36).nullable();
            table.string("provider_cancellation", 24).nullable();
            table.big_integer("provider_retry_at").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("moderation_checks").exists().await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核子检查"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_checks")
        .await
}
