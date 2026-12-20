use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "blog_article_revisions";
const INDEX: &str = "blog_revision_review_index";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "review_state").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("review_state", 20).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "review_reason").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("review_reason", 500).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "reviewer_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.unsigned_big_integer("reviewer_id").nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "reviewed_at").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("reviewed_at", 40).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "review_version").await? {
                schema
                    .table(TABLE, |table| {
                        table.big_integer("review_version").default(1_i64);
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |table| {
                        table.index(&["review_state", "id"], Some(INDEX));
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
            for field in [
                "review_version",
                "reviewed_at",
                "reviewer_id",
                "review_reason",
                "review_state",
            ] {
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
