use openrust::database::{DatabaseResult, Transaction, migrations::MigrationDefinition};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .create("webhook_hints", |table| {
            table.string("id", 36).primary();
            table.string("scope_key", 64).index();
            table.string("scope", 128);
            table.string("profile", 128);
            table.string("revision", 128);
            table.string("task_id", 128);
            table.string("status", 16);
            table.string("claim_key", 64).nullable();
            table.big_integer("expires_at");
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction.schema().drop_if_exists("webhook_hints").await
}
