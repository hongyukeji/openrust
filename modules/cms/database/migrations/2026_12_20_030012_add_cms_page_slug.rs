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
            if !schema.has_column(TABLE, "page_slug").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("page_slug", 80).nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, "cms_page_slug_unique").await? {
                schema
                    .table(TABLE, |table| {
                        table.unique(&["page_slug"], Some("cms_page_slug_unique"));
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, "cms_page_slug_unique").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_unique("cms_page_slug_unique");
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "page_slug").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["page_slug"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
