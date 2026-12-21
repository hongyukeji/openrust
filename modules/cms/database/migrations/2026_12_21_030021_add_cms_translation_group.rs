use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "cms_entries";
const INDEX: &str = "cms_translation_locale_unique";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "content_locale").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("content_locale", 16).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "translation_of").await? {
                schema
                    .table(TABLE, |t| {
                        t.unsigned_big_integer("translation_of").nullable();
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["translation_of", "content_locale"], Some(INDEX));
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
            for key in ["translation_of", "content_locale"] {
                if schema.has_column(TABLE, key).await? {
                    schema
                        .table(TABLE, |t| {
                            t.drop_column(&[key]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
