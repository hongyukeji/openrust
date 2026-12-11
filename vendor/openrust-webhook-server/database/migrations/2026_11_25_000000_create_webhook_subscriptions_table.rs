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
        .create("webhook_subscriptions", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("topic_key", 64);
            table.string("endpoint_id", 64);
            table.index(
                &["scope_key", "topic_key", "endpoint_id"],
                Some("webhook_subscriptions_select"),
            );
            table
                .foreign(&["endpoint_id"], None)
                .references("id")
                .on("webhook_endpoints");
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_subscriptions").exists().await?
    {
        return Err(DatabaseError::InvalidMigration("Webhook 订阅仍存在"));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_subscriptions")
        .await
}
