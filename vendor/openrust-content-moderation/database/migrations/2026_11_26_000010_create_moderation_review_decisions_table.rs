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
        .create("moderation_review_decisions", |table| {
            table.string("scope_key", 64);
            table.string("review_kind", 16);
            table.string("review_id", 36);
            table.big_integer("revision");
            table.string("decision", 8);
            table.string("actor", 64);
            table.text("reason");
            table.big_integer("decided_at");
            table.unique(
                &["scope_key", "review_kind", "review_id", "revision"],
                Some("moderation_decision_revision"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_review_decisions")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有人工审核裁决记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_review_decisions")
        .await
}
