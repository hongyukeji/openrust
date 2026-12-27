use openrust::database::{
    DatabaseError, DatabaseResult, Transaction, migrations::MigrationDefinition,
};

pub(crate) static MIGRATION: MigrationDefinition = MigrationDefinition::in_transaction(
    |transaction| Box::pin(migrate(transaction)),
    Some(|transaction| Box::pin(rollback(transaction))),
);

const TABLE: &str = "webhook_deliveries";
const LOOKUPS: [(&str, &str); 2] = [
    ("message_id_digest", "webhook_delivery_by_message"),
    ("endpoint_id", "webhook_delivery_by_endpoint"),
];

async fn migrate(transaction: &mut Transaction) -> DatabaseResult<()> {
    let mut schema = transaction.schema();
    for (column, index) in LOOKUPS {
        if !schema.has_column(TABLE, column).await? {
            schema
                .table(TABLE, |table| {
                    table.string(column, 64).nullable();
                })
                .await?;
        }
        if !schema.has_index(TABLE, index).await? {
            schema
                .table(TABLE, |table| {
                    table.index(&["scope_key", column, "id"], Some(index));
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
            .has_column(TABLE, "message_id_digest")
            .await?
        && transaction
            .table(TABLE)
            .where_not_null("message_id_digest")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration(
            "Webhook 投递查询记录仍存在",
        ));
    }
    let mut schema = transaction.schema();
    for (column, index) in LOOKUPS {
        if schema.has_index(TABLE, index).await? {
            schema
                .table(TABLE, |table| {
                    table.drop_index(index);
                })
                .await?;
        }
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
