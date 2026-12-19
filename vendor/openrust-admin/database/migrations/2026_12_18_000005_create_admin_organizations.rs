use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

pub(super) struct Definition;
const PARENTS: [(&str, &str); 2] = [
    ("admin_departments", "organization_id"),
    ("admin_positions", "department_id"),
];

impl Migration for Definition {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = context.get_schema_builder();
            schema
                .create("admin_organizations", |table| {
                    table.id();
                    table.string("name", 100);
                    table.unique(&["name"], None);
                })
                .await?;
            for (name, parent) in PARENTS {
                schema
                    .table(name, |table| {
                        // 旧记录暂未归类，保留原主键与任职关系。
                        table.unsigned_big_integer(parent).default(0_i64);
                        table.unique(&[parent, "name"], None);
                        table.drop_unique_columns(&["name"]);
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
            for (name, parent) in PARENTS.into_iter().rev() {
                schema
                    .table(name, |table| {
                        table.unique(&["name"], None);
                        table.drop_unique_columns(&[parent, "name"]);
                        table.drop_column(&[parent]);
                    })
                    .await?;
            }
            schema.drop_if_exists("admin_organizations").await
        })
    }
}
