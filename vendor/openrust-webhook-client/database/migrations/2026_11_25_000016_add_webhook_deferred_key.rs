use openrust::database::{DatabaseResult, Transaction, migrations::MigrationDefinition};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .table("webhook_calls", |table| {
            table.string("processing_deferred_key", 64).nullable();
            table.index(
                &["scope_key", "processing_deferred_key", "processing_next_at"],
                Some("webhook_deferred_lookup"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .table("webhook_calls", |table| {
            table.drop_index("webhook_deferred_lookup");
            table.drop_column(&["processing_deferred_key"]);
        })
        .await
}
