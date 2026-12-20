use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_articles";
const INDEX: &str = "blog_articles_legacy_slug_unique";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "legacy_slug").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("legacy_slug", 160).nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["legacy_slug"], Some(INDEX));
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.drop_unique(INDEX);
                    })
                    .await?;
            }
            if schema.has_column(TABLE,"legacy_slug").await?{
                schema.table(TABLE,|t|{t.drop_column(&["legacy_slug"]);}).await?;
            }
            Ok(())
        })
    }
}
