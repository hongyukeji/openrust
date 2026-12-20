use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLE: &str = "forum_topics";

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            if !schema.has_column(TABLE, "board_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.unsigned_big_integer("board_id").nullable();
                    })
                    .await?;
            }
            if !schema.has_column(TABLE, "state").await? {
                schema
                    .table(TABLE, |table| {
                        table.string("state", 16).default("draft");
                    })
                    .await?;
            }
            if !schema.has_index(TABLE, "forum_topic_board_state").await? {
                schema
                    .table(TABLE, |table| {
                        table.index(
                            &["board_id", "state", "id"],
                            Some("forum_topic_board_state"),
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
            if schema.has_index(TABLE, "forum_topic_board_state").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_index("forum_topic_board_state");
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "state").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["state"]);
                    })
                    .await?;
            }
            if schema.has_column(TABLE, "board_id").await? {
                schema
                    .table(TABLE, |table| {
                        table.drop_column(&["board_id"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
