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
        .create("webhook_deliveries", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.long_text("snapshot");
            table.string("digest", 64);
            table.string("state", 16);
            table.integer("attempts").default(0);
            table.integer("maximum_tries");
            table.integer("timeout_seconds");
            table.big_integer("available_at");
            table.big_integer("deadline");
            table.big_integer("lease_until").nullable();
            table.string("owner", 36).nullable();
            table.index(
                &["scope_key", "state", "available_at"],
                Some("webhook_delivery_ready"),
            );
            table.big_integer("next_wake_at").nullable();
            table.big_integer("payload_pruned_at").nullable();
            table.index(
                &["scope_key", "deadline", "id"],
                Some("webhook_delivery_retention"),
            );
            table.big_integer("idempotency_expired_at").nullable();
            table.index(
                &[
                    "scope_key",
                    "idempotency_expired_at",
                    "payload_pruned_at",
                    "id",
                ],
                Some("webhook_deliveries_key_expiry"),
            );
            table.big_integer("retention_hold_at").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_deliveries").exists().await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 投递及尝试记录仍在保留期内",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_deliveries")
        .await
}
