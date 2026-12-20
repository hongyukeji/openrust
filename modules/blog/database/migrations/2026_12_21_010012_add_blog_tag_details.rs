use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_tags";
const INDEX: &str = "blog_tags_author_slug_unique";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "slug").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("slug", 80).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "description").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("description", 500).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "status").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("status", 16).default("active");
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["author_id", "slug"], Some(INDEX));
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
            for column in ["status", "description", "slug"] {
                if schema.has_column(TABLE, column).await? {
                    schema
                        .table(TABLE, |t| {
                            t.drop_column(&[column]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
