use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_article_revisions";
const INDEX: &str = "blog_scheduled_review_index";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();

            if !schema.has_column(TABLE, "publish_at").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("publish_at", 20).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "publication_context").await? {
                schema
                    .table(TABLE, |table| {
                        table.text("publication_context").nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |table| {
                        table.index(&["review_state", "publish_at", "id"], Some(INDEX));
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
                    .table(TABLE, |table| {
                        table.drop_index(INDEX);
                    })
                    .await?;
            }
            for field in ["publication_context", "publish_at"] {
                if schema.has_column(TABLE, field).await? {
                    schema
                        .table(TABLE, |table| {
                            table.drop_column(&[field]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
