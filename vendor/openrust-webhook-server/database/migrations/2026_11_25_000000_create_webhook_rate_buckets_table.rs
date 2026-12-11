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
        .create("webhook_rate_buckets", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("kind", 16);
            table.big_integer("used");
            table.big_integer("reset_at");
            table.index(&["scope_key", "kind"], Some("webhook_rate_scope_kind"));
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_rate_buckets").exists().await?
    {
        return Err(DatabaseError::InvalidMigration("Webhook 限额计数仍存在"));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_rate_buckets")
        .await
}
