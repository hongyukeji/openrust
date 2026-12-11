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
        .create("webhook_replays", |table| {
            table.string("call_id", 36);
            table.integer("generation");
            table.string("actor", 128);
            table.string("reason", 512);
            table.big_integer("created_at");
            table.big_integer("expires_at");
            table.primary(&["call_id", "generation"], None);
            table
                .foreign(&["call_id"], None)
                .references("id")
                .on("webhook_calls")
                .cascade_on_delete();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_replays").exists().await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 重放审计仍在保留期内",
        ));
    }
    transaction.schema().drop_if_exists("webhook_replays").await
}
