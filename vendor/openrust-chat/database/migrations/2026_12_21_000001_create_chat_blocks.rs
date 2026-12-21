use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "chat_blocks";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.schema()
                .create(TABLE, |t| {
                    t.unsigned_big_integer("user_id");
                    t.unsigned_big_integer("blocked_id");
                    t.primary(&["user_id", "blocked_id"], None);
                    t.index(&["blocked_id", "user_id"], None);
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
                    "仍有成员屏蔽关系，不能撤销迁移",
                ));
            }
            ctx.schema().drop_if_exists(TABLE).await
        })
    }
}
