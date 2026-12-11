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
        .create("webhook_delivery_replays", |table| {
            table.string("delivery_id", 64).primary();
            table.string("original_id", 64);
            table.string("scope_key", 64);
            table.integer("generation");
            table.string("actor", 128);
            table.string("reason", 512);
            table.string("source_state", 16);
            table.string("original_credential", 128).nullable();
            table.string("replay_credential", 128).nullable();
            table.big_integer("created_at");
            table.unique(
                &["original_id", "generation"],
                Some("webhook_replay_generation"),
            );
            table
                .foreign(&["original_id"], None)
                .references("id")
                .on("webhook_deliveries");
            table
                .foreign(&["delivery_id"], None)
                .references("id")
                .on("webhook_deliveries");
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("webhook_delivery_replays")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 重放审计记录仍存在",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_delivery_replays")
        .await
}
