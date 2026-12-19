use openrust::{
    database::{
        DatabaseFuture, DatabaseResult,
        migrations::{Migration, MigrationContext},
    },
    notifications::DatabaseNotification,
};

pub(super) struct Definition;

impl Migration for Definition {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.get_schema_builder();
            if schema.has_table("notifications").await? {
                return Ok(());
            }
            schema
                .create("notifications", |table| {
                    DatabaseNotification::schema(table, |table| {
                        table.unsigned_big_integer("notifiable_id");
                    });
                })
                .await
        })
    }

    fn down<'a>(&'a self, _: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        // 此表也承载宿主和其他模块的消息，回滚后台时不能删除。
        Box::pin(async { Ok(()) })
    }
}
