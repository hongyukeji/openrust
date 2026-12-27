use openrust::database::{
    DatabaseError, DatabaseResult, Transaction, migrations::MigrationDefinition,
};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

const TABLE: &str = "webhook_messages";
const COLUMNS: [(&str, u32); 3] = [
    ("source_message_id", 64),
    ("copy_actor", 128),
    ("copy_reason", 512),
];

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    let mut schema = transaction.schema();
    // MySQL 的 DDL 可分别提交，中断后继续补齐剩余列。
    for (column, length) in COLUMNS {
        if !schema.has_column(TABLE, column).await? {
            schema
                .table(TABLE, |table| {
                    table.string(column, length).nullable();
                })
                .await?;
        }
    }
    Ok(())
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .schema()
            .has_column(TABLE, "source_message_id")
            .await?
        && transaction
            .table(TABLE)
            .where_not_null("source_message_id")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 消息复制审计仍存在",
        ));
    }
    let mut schema = transaction.schema();
    for (column, _) in COLUMNS.into_iter().rev() {
        if schema.has_column(TABLE, column).await? {
            schema
                .table(TABLE, |table| {
                    table.drop_column(&[column]);
                })
                .await?;
        }
    }
    Ok(())
}
