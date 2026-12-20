use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_boards";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "review_required").await? {
                schema
                    .table(TABLE, |t| {
                        t.boolean("review_required").default(false);
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if !ctx.schema().has_column(TABLE, "review_required").await? {
                return Ok(());
            }
            if let Some(query) = ctx.query_table(TABLE)
                && query.r#where("review_required", "=", true).exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "请先停用版块的先审后发",
                ));
            }
            ctx.schema()
                .table(TABLE, |t| {
                    t.drop_column(&["review_required"]);
                })
                .await
        })
    }
}
