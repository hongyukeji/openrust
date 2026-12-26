use openrust::database::{
    DatabaseError, DatabaseResult, Transaction, migrations::MigrationDefinition,
};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    let mut schema = transaction.schema();
    // MySQL 的 DDL 可单独提交，重跑从尚未添加的列继续。
    if !schema
        .has_column("webhook_calls", "last_failed_attempt")
        .await?
    {
        schema
            .table("webhook_calls", |table| {
                table.string("last_failed_attempt", 64).nullable();
            })
            .await?;
    }
    if !schema
        .has_column("webhook_dispatch_intents", "terminal_generation")
        .await?
    {
        schema
            .table("webhook_dispatch_intents", |table| {
                table.big_integer("terminal_generation").nullable();
            })
            .await?;
    }
    if !schema
        .has_column("webhook_replays", "terminal_source")
        .await?
    {
        schema
            .table("webhook_replays", |table| {
                table.boolean("terminal_source").default(false);
            })
            .await?;
    }
    Ok(())
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    let has_source = transaction
        .schema()
        .has_column("webhook_replays", "terminal_source")
        .await?;
    if has_source && !transaction.get_connection().pretending() {
        let mut pending = transaction
            .get_connection()
            .table("webhook_calls")
            .select(["id"])
            .where_column("webhook_calls.id", "=", "webhook_replays.call_id")
            .where_column(
                "webhook_calls.replay_generation",
                "=",
                "webhook_replays.generation",
            )
            .where_null("processed_at")
            .where_null("processing_stopped_at");
        if transaction
            .table("webhook_replays")
            .r#where("terminal_source", "=", true)
            .where_exists(&mut pending)?
            .exists()
            .await?
        {
            return Err(DatabaseError::InvalidMigration(
                "Webhook 仍有业务终态失败的重放待处理",
            ));
        }
    }
    let mut schema = transaction.schema();
    if has_source {
        schema
            .table("webhook_replays", |table| {
                table.drop_column(&["terminal_source"]);
            })
            .await?;
    }
    if schema
        .has_column("webhook_dispatch_intents", "terminal_generation")
        .await?
    {
        schema
            .table("webhook_dispatch_intents", |table| {
                table.drop_column(&["terminal_generation"]);
            })
            .await?;
    }
    if schema
        .has_column("webhook_calls", "last_failed_attempt")
        .await?
    {
        schema
            .table("webhook_calls", |table| {
                table.drop_column(&["last_failed_attempt"]);
            })
            .await?;
    }
    Ok(())
}
