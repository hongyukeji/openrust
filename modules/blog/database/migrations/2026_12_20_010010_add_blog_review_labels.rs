use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_article_revisions";
const LABELS: &str = "review_labels";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, LABELS).await? {
                schema
                    .table(TABLE, |table| {
                        table.text(LABELS).nullable();
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_column(TABLE, LABELS).await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&[LABELS]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
