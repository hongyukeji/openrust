use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .create("cms_submissions", |table| {
                    table.id();
                    table.unsigned_big_integer("owner_id");
                    table.unsigned_big_integer("form_id");
                    table.big_integer("form_revision");
                    table.big_integer("revision").default(1_i64);
                    table.unsigned_big_integer("product_id").nullable();
                    table.unsigned_big_integer("assignee_id").nullable();
                    table.index(&["assignee_id", "id"], None);
                    table.string("token", 36);
                    table.string("title", 160);
                    table.string("kind", 16);
                    table.string("submitted_at", 40);
                    table.long_text("definition");
                    table.long_text("answers");
                    table.unique(&["form_id", "token"], None);
                    table.index(&["owner_id", "id"], None);
                })
                .await
        })
    }
    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            ctx.get_schema_builder()
                .drop_if_exists("cms_submissions")
                .await
        })
    }
}
