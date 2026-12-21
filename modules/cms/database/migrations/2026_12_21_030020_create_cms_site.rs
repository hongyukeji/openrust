use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
    query::Values,
};

pub(super) struct Definition;

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_table("cms_site").await? {
                schema
                    .create("cms_site", |table| {
                        table.big_integer("id");
                        table.primary(&["id"], None);
                        table.big_integer("revision").default(1_i64);
                        table.string("theme", 32);
                    })
                    .await?;
            }
            if let Some(site) = ctx.query_table("cms_site")
                && !site.r#where("id", "=", 1_i64).exists().await?
                && let Some(seed) = ctx.query_table("cms_site")
            {
                seed.insert(Values::new().set("id", 1_i64).set("theme", "journal"))
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move { ctx.schema().drop_if_exists("cms_site").await })
    }
}
