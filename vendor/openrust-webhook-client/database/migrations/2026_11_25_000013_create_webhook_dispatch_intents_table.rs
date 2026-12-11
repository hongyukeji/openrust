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
        .create("webhook_dispatch_intents", |table| {
            table.string("call_id", 36).primary();
            table.string("scope_key", 64);
            table.text("route");
            table.big_integer("available_at").default(0);
            table.string("claim_token", 36).nullable();
            table.index(
                &["scope_key", "available_at", "call_id"],
                Some("webhook_dispatch_ready"),
            );
            table
                .foreign(&["call_id"], None)
                .references("id")
                .on("webhook_calls")
                .cascade_on_delete();
            table.integer("processing_retry_after").nullable();
            table.integer("processing_requeues_left").default(0);
            table.big_integer("enqueued_at").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("webhook_dispatch_intents")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 仍有待派发接收记录",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_dispatch_intents")
        .await
}
