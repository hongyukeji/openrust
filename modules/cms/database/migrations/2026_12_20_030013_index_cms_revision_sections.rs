use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entry_revisions";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "section_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.unsigned_big_integer("section_id").nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, "cms_visible_section").await? {
                schema
                    .table(TABLE, |table| {
                        table.index(
                            &["review_state", "section_id", "reviewed_at", "id"],
                            Some("cms_visible_section"),
                        );
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, "cms_visible_section").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_index("cms_visible_section");
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "section_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["section_id"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
