use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_replies";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "screening").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("screening", 12).nullable();
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if !ctx.schema().has_column(TABLE, "screening").await? {
                return Ok(());
            }
            if let Some(query) = ctx.query_table(TABLE)
                && query.where_not_null("screening").exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "请先完成人工复核，避免丢失待处理的机审建议",
                ));
            }
            ctx.schema()
                .table(TABLE, |t| {
                    t.drop_column(&["screening"]);
                })
                .await
        })
    }
}
