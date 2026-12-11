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
        .create("webhook_messages", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("topic", 128);
            table.big_integer("schema_version");
            table.string("fingerprint", 64);
            table.long_text("body");
            table.string("body_digest", 64);
            table.text("delivery_ids");
            table.big_integer("created_at");
            table.big_integer("body_pruned_at").nullable();
            table.index(&["scope_key", "id"], Some("webhook_message_retention"));
            table.big_integer("idempotency_expired_at").nullable();
            table.index(
                &[
                    "scope_key",
                    "idempotency_expired_at",
                    "body_pruned_at",
                    "id",
                ],
                Some("webhook_messages_key_expiry"),
            );
            table.big_integer("retention_hold_at").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_messages").exists().await?
    {
        return Err(DatabaseError::InvalidMigration("Webhook 消息仍存在"));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_messages")
        .await
}
