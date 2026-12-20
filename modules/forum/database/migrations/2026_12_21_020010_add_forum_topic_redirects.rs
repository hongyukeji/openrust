use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_topics";
const INDEX: &str = "forum_topic_merge";
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for field in ["merged_into", "merged_floor"] {
                if !schema.has_column(TABLE, field).await? {
                    schema
                        .table(TABLE, |table| {
                            table.big_integer(field).nullable();
                        })
                        .await?;
                }
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |table| {
                        table.index(&["merged_into"], Some(INDEX));
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = ctx.query_table(TABLE)
                && query.r#where("state", "=", "merged").exists().await?
            {
                return Err(openrust::database::DatabaseError::InvalidMigration(
                    "已有主题合并记录，不能移除旧链接指向",
                ));
            }
            let mut schema = ctx.schema();
            if schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_index(INDEX);
                    })
                    .await?;
            }
            for field in ["merged_floor", "merged_into"] {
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
