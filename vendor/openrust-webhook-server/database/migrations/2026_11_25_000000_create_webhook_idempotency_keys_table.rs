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
        .create("webhook_idempotency_keys", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("kind", 16);
            table.string("record_id", 64);
            table.index(
                &["scope_key", "kind", "id"],
                Some("webhook_idempotency_scope"),
            );
            table.index(
                &["scope_key", "kind", "record_id"],
                Some("webhook_idempotency_record"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("webhook_idempotency_keys")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("Webhook 幂等键映射仍存在"));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_idempotency_keys")
        .await
}
