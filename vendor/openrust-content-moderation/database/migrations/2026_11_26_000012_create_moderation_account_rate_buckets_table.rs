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
        .create("moderation_account_rate_buckets", |table| {
            table.string("id", 64).primary();
            table.string("operation", 8);
            table.big_integer("used");
            table.big_integer("reset_at");
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_account_rate_buckets")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核账户速率记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_account_rate_buckets")
        .await
}
