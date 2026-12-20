use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entries";
const LINKS: [(&str, &str); 2] = [
    ("section_id", "cms_entry_sections"),
    ("related_id", "cms_entry_references"),
];

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for (column, index) in LINKS {
                if !schema.has_column(TABLE, column).await? {
                    schema
                        .table(TABLE, |table| {
                            table.unsigned_big_integer(column).nullable();
                        })
                        .await?;
                }
                if !schema.has_index(TABLE, index).await? {
                    schema
                        .table(TABLE, |table| {
                            table.index(&["owner_id", column, "id"], Some(index));
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for (column, index) in LINKS.into_iter().rev() {
                if schema.has_index(TABLE, index).await? {
                    schema
                        .table(TABLE, |table| {
                            table.drop_index(index);
                        })
                        .await?;
                }
                if schema.has_column(TABLE, column).await? {
                    schema
                        .table(TABLE, |table| {
                            table.drop_column(&[column]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
