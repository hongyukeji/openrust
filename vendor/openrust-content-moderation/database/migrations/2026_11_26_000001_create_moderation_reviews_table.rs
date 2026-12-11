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
        .create("moderation_reviews", |table| {
            table.string("id", 36).primary();
            table.string("scope_key", 64);
            table.string("intent_key", 64);
            table.text("content_id");
            table.text("content_revision");
            table.text("profile_revision");
            table.string("disk", 128);
            table.text("object_key");
            table.text("object_version");
            table.string("state", 16);
            table.big_integer("created_at");
            table.big_integer("deadline_at");
            table.big_integer("version");
            table.unique(
                &["scope_key", "intent_key"],
                Some("moderation_review_intent"),
            );
            table.big_integer("video_duration_ms").nullable();
            table.integer("video_audio_track_count").nullable();
        })
        .await
}

async fn rollback(transaction: &mut Transaction) -> DatabaseResult<()> {
    if !transaction.get_connection().pretending()
        && transaction.table("moderation_reviews").exists().await?
    {
        return Err(DatabaseError::InvalidMigration("仍有内容审核记录"));
    }
    transaction
        .schema()
        .drop_if_exists("moderation_reviews")
        .await
}
