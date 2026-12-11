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
        .create("moderation_review_groups", |table| {
            table.string("id", 36).primary();
            table.string("scope_key", 64);
            table.string("intent_key", 64);
            table.text("member_ids");
            table.unique(
                &["scope_key", "intent_key"],
                Some("moderation_group_intent"),
            );
            table.text("segment_plan").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_review_groups")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有复合内容审核记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_review_groups")
        .await
}
