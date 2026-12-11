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
        .create("moderation_video_tombstones", |table| {
            table.string("id", 64).primary();
            table.string("scope_key", 64);
            table.big_integer("expires_at");
            table.index(
                &["scope_key", "expires_at"],
                Some("moderation_video_tombstone_expiry"),
            );
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction
            .table("moderation_video_tombstones")
            .exists()
            .await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核回调关联墓碑"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_video_tombstones")
        .await
}
