use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};
pub(super) struct Definition;
const TABLE: &str = "forum_sanctions";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create(TABLE, |t| {
                    t.id();
                    t.unsigned_big_integer("report_id");
                    t.unsigned_big_integer("board_id");
                    t.unsigned_big_integer("user_id");
                    t.unsigned_big_integer("issuer_id");
                    t.string("kind", 8);
                    t.string("reason", 500);
                    t.big_integer("issued_at");
                    t.big_integer("expires_at");
                    t.string("state", 16).default("issued");
                    t.string("appeal", 1000).nullable();
                    t.big_integer("appealed_at").nullable();
                    t.unsigned_big_integer("reviewer_id").nullable();
                    t.string("decision", 500).nullable();
                    t.big_integer("reviewed_at").nullable();
                    t.unsigned_big_integer("released_by").nullable();
                    t.string("release_reason", 500).nullable();
                    t.big_integer("released_at").nullable();
                    t.big_integer("revision").default(1_i64);
                    t.unique(&["report_id"], None);
                    t.index(&["user_id", "board_id", "expires_at"], None);
                    t.index(&["board_id", "state", "id"], None);
                    t.index(&["user_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = ctx.query_table(TABLE)
                && query.exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "已有处分或申诉记录，不能撤销迁移",
                ));
            }
            ctx.get_schema_builder().drop_if_exists(TABLE).await
        })
    }
}
