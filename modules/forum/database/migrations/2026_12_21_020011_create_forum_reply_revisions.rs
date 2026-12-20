use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("forum_reply_revisions", |table| {
                    table.id();
                    table.unsigned_big_integer("reply_id");
                    table.big_integer("revision");
                    table.unsigned_big_integer("editor_id");
                    table.long_text("content");
                    table.string("edited_at", 40);
                    table.unique(&["reply_id", "revision"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("forum_reply_revisions")
                .await
        })
    }
}
