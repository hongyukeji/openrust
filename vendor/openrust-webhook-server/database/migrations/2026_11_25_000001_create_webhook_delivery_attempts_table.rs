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
        .create("webhook_delivery_attempts", |table| {
            table.string("id", 36).primary();
            table.string("delivery_id", 64);
            table.integer("number");
            table.string("outcome", 16);
            table.integer("http_status").nullable();
            table.big_integer("started_at");
            table.big_integer("finished_at").nullable();
            table.unique(&["delivery_id", "number"], None);
            table
                .foreign(&["delivery_id"], None)
                .references("id")
                .on("webhook_deliveries")
                .cascade_on_delete();
            table.big_integer("transfer_time_micros").nullable();
            table.integer("transport_failure").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("webhook_deliveries").exists().await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 投递及尝试记录仍在保留期内",
        ));
    }
    transaction
        .schema()
        .drop_if_exists("webhook_delivery_attempts")
        .await
}
