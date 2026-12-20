use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if !ctx.schema().has_column("admin_menus", "options").await? {
                ctx.schema()
                    .table("admin_menus", |t| {
                        t.text("options").nullable();
                    })
                    .await?;
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if ctx.schema().has_column("admin_menus", "options").await? {
                if let Some(query) = ctx.query_table("admin_menus")
                    && query.where_not_null("options").exists().await?
                {
                    return Err(DatabaseError::InvalidMigration(
                        "请先在菜单设置中清空个性化显示选项",
                    ));
                }
                ctx.schema()
                    .table("admin_menus", |t| {
                        t.drop_column(&["options"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
