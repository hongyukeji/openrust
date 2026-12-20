use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("forum_reports", |table| {
                    table.id();
                    table.unsigned_big_integer("topic_id");
                    table.unsigned_big_integer("board_id");
                    table.long_text("evidence");
                    table.big_integer("target_version");
                    table.unsigned_big_integer("floor");
                    table.unsigned_big_integer("reporter_id");
                    table.unsigned_big_integer("author_id");
                    table.unsigned_big_integer("reviewer_id").nullable();
                    table.big_integer("revision").default(1_i64);
                    table.string("state", 16).default("pending");
                    table.string("reason", 500);
                    table.string("decision", 500).nullable();
                    table.string("created_at", 40);
                    table.string("resolved_at", 40).nullable();
                    table.unique(&["topic_id", "floor", "reporter_id"], None);
                    table.index(&["board_id", "state", "id"], None);
                    table.index(&["state", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = ctx.query_table("forum_reports")
                && query.r#where("state", "=", "sanctioned").exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "已有举报关联处分，不能移除举报证据",
                ));
            }
            ctx.get_schema_builder()
                .drop_if_exists("forum_reports")
                .await
        })
    }
}
