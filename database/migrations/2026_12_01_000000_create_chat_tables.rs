use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub struct Definition;

impl Migration for Definition {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema
                .create("chat_rooms", |table| {
                    table.id();
                    table.string("name", Some(80));
                    Ok(())
                })
                .await?;
            schema
                .create("chat_messages", |table| {
                    table.id();
                    table.string("conversation", Some(64));
                    table.foreign_id("sender_id").nullable();
                    table.text("body");
                    table.string("sent_at", Some(40));
                    table.index(&["conversation", "id"], None);
                    Ok(())
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema.drop_if_exists("chat_messages").await?;
            schema.drop_if_exists("chat_rooms").await
        })
    }
}
