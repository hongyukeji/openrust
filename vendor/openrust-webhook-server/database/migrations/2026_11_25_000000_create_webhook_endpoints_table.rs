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
        .create("webhook_endpoints", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.string("name", 128);
            table.integer("revision");
            table.string("state", 16);
            table.text("url");
            table.string("credential", 128).nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_endpoints").exists().await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 端点与控制状态仍存在",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_endpoints")
        .await
}
