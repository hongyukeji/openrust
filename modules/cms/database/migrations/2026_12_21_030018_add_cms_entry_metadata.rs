use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entries";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for (field, length) in [
                ("url_slug", 80),
                ("seo_title", 160),
                ("seo_description", 320),
                ("published_slug", 80),
            ] {
                if !schema.has_column(TABLE, field).await? {
                    schema
                        .table(TABLE, |table| {
                            table.string(field, length).nullable();
                        })
                        .await?;
                }
            }
            if !schema.has_index(TABLE, "cms_url_slug_unique").await? {
                schema
                    .table(TABLE, |table| {
                        table.unique(&["url_slug"], Some("cms_url_slug_unique"));
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, "cms_url_slug_unique").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_unique("cms_url_slug_unique");
                    })
                    .await?;
            }
            for field in ["published_slug", "seo_description", "seo_title", "url_slug"] {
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
