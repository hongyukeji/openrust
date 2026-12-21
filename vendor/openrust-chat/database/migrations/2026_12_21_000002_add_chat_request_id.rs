use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "chat_messages";
const INDEX: &str = "chat_messages_request_id_unique";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            // 平台消息和未提供幂等标识的请求保留空值。
            if !schema.has_column(TABLE, "request_id").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("request_id", 64).nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["sender_id", "request_id"], Some(INDEX));
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if ctx.schema().has_column(TABLE, "request_id").await?
                && let Some(query) = ctx.query_table(TABLE)
                && query.where_not_null("request_id").exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "已有使用请求标识的消息，不能撤销迁移",
                ));
            }
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_unique(INDEX);
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "request_id").await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_column(&["request_id"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
