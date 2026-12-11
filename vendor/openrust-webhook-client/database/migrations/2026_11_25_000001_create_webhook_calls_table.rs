use openrust::database::{DatabaseResult, Transaction, migrations::MigrationDefinition};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction
        .schema()
        .create("webhook_calls", |table| {
            table.string("id", 36).primary();
            table.string("scope", 128);
            table.string("scope_key", 64).index();
            table.string("name", 128);
            table.string("revision", 128);
            table.text("url");
            table.string("method", 32);
            table.long_text("headers");
            table.long_text("raw_body");
            table.big_integer("created_at");
            table.text("exception").nullable();
            table.big_integer("updated_at");
            table.long_text("payload").nullable();
            table.long_text("attachment_media_type").nullable();
            table.string("processing_token", 36).nullable();
            table.big_integer("processing_generation").default(0_i64);
            table.big_integer("processing_until").nullable();
            table.big_integer("processed_at").nullable();
            table.big_integer("processing_next_at").nullable();
            table.big_integer("processing_deadline").nullable();
            table.big_integer("processing_deferrals").default(0_i64);
            table.big_integer("processing_stopped_at").nullable();
            table.text("processing_deferred_route").nullable();
            table.text("attachment_reference").nullable();
            table.integer("replay_generation").default(0);
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    transaction.schema().drop_if_exists("webhook_calls").await
}
