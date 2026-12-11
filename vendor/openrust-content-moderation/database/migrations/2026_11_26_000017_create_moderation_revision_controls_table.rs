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
        .create("moderation_revision_controls", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.big_integer("withdrawn_at").nullable();
            table.index(&["scope_key"], Some("moderation_revision_control_scope"));
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_revision_controls")
            .where_not_null("withdrawn_at")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容修订撤回记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_revision_controls")
        .await
}
