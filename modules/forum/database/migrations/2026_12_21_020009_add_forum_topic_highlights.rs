use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_topics";
const INDEX: &str = "forum_topic_board_pin";
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for field in ["pinned", "featured"] {
                if !schema.has_column(TABLE, field).await? {
                    schema
                        .table(TABLE, |table| {
                            table.boolean(field).default(false);
                        })
                        .await?;
                }
            }
            if !schema.has_index(TABLE, INDEX).await? {
                schema
                    .table(TABLE, |table| {
                        table.index(&["board_id", "pinned", "id"], Some(INDEX));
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
            for field in ["featured", "pinned"] {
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
