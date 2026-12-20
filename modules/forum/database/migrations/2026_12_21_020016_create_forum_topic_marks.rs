use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};
pub(super) struct Definition;
const TABLE: &str = "forum_topic_marks";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create(TABLE, |t| {
                    t.id();
                    t.unsigned_big_integer("topic_id");
                    t.unsigned_big_integer("user_id");
                    t.string("kind", 12);
                    t.unique(&["topic_id", "kind", "user_id"], None);
                    t.index(&["user_id", "kind", "id"], None);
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
                    "已有主题关注或收藏，不能撤销迁移",
                ));
            }
            ctx.get_schema_builder().drop_if_exists(TABLE).await
        })
    }
}
