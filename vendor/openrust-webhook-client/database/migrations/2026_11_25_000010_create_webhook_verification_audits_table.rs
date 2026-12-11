use openrust::database::{DatabaseResult, Transaction, migrations::MigrationDefinition};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .create("webhook_verification_audits", |table| {
            table.string("audit_key", 64).primary();
            table.string("scope_key", 64);
            table.string("scope", 128);
            table.string("profile", 128);
            table.string("revision", 128);
            table.string("validator", 128);
            table.string("policy", 128);
            table.string("classification", 16);
            table.string("evidence", 24);
            table.big_integer("observed_minute");
            table.index(
                &["scope_key", "observed_minute"],
                Some("webhook_audit_scope_minute"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .drop_if_exists("webhook_verification_audits")
        .await
}
