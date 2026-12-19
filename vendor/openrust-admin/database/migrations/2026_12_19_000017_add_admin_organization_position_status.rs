use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const TABLES: [&str; 2] = ["admin_organizations", "admin_positions"];

impl Migration for Definition {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            for name in TABLES {
                schema
                    .table(name, |table| {
                        table.integer("enabled").default(1_i64);
                    })
                    .await?;
            }
            Ok(())
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            for name in TABLES.into_iter().rev() {
                schema
                    .table(name, |table| {
                        table.drop_column(&["enabled"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
