use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_topics";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "reply_count").await? {
                schema
                    .table(TABLE, |table| {
                        table.big_integer("reply_count").default(0_i64);
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "last_reply_at").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("last_reply_at", 40).nullable();
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_column(TABLE, "reply_count").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["reply_count"]);
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "last_reply_at").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["last_reply_at"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
