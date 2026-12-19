use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "admin_roles";
const INDEX: &str = "admin_roles_code_unique";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            // 未填写编码的旧角色沿用主键生成标识，不改动既有授权关系。
            if !schema.has_column(TABLE, "code").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("code", 64).nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "description").await? {
                schema
                    .table(TABLE, |t| {
                        t.string("description", 500).default("");
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |t| {
                        t.unique(&["code"], Some(INDEX));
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
            for field in ["description", "code"] {
                if schema.has_column(TABLE, field).await? {
                    schema
                        .table(TABLE, |t| {
                            t.drop_column(&[field]);
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }
}
