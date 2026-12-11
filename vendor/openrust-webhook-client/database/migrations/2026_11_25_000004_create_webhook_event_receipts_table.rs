use openrust::database::{DatabaseResult, Transaction, migrations::MigrationDefinition};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .create("webhook_event_receipts", |table| {
            table.string("event_key", 64).primary();
            table.string("fingerprint", 64);
            table.string("call_id", 36).unique();
            table
                .foreign(&["call_id"], None)
                .references("id")
                .on("webhook_calls")
                .cascade_on_delete();
            table.big_integer("expires_at").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .drop_if_exists("webhook_event_receipts")
        .await
}
