use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
    query::Values,
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000018_default_admin_organization.rs",
    &DefaultOrganization,
)];
struct DefaultOrganization;
const COMPANIES: &str = "admin_organizations";
const DEPARTMENTS: &str = "admin_departments";
const POSITIONS: &str = "admin_positions";

impl Migration for DefaultOrganization {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            add_columns(context).await?;
            initialize(context).await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            // 组织及归属可能已用于业务，回滚不删除组织或清空部门。
            let mut schema = context.schema();
            schema
                .table(POSITIONS, |t| {
                    t.drop_column(&["shared_organization_id"]);
                })
                .await?;
            schema
                .table(COMPANIES, |t| {
                    t.drop_column(&["is_default", "code"]);
                })
                .await
        })
    }
}

fn add_columns(context: &mut MigrationContext) -> DatabaseFuture<'_, DatabaseResult<()>> {
    Box::pin(async move {
        let mut schema = context.schema();
        if !Box::pin(schema.has_column(COMPANIES, "is_default")).await? {
            schema
                .table(COMPANIES, |t| {
                    t.integer("is_default").default(0_i64);
                    t.string("code", 64).default("");
                })
                .await?;
        }
        if !Box::pin(schema.has_column(POSITIONS, "shared_organization_id")).await? {
            schema
                .table(POSITIONS, |t| {
                    t.unsigned_big_integer("shared_organization_id")
                        .default(0_i64);
                })
                .await?;
        }
        Ok(())
    })
}

fn initialize(context: &mut MigrationContext) -> DatabaseFuture<'_, DatabaseResult<()>> {
    Box::pin(async move {
        let Some(query) = context.query_table(COMPANIES) else {
            return Ok(());
        };
        let rows = query.order_by_column("id", "asc").get_rows().await?;
        let mut active = None;
        let mut current = None;
        for row in &rows {
            let id = row.try_get::<i64>("id")?;
            if row.try_get::<i64>("enabled")? != 0 {
                active.get_or_insert(id);
            }
            if row.try_get::<i64>("is_default")? != 0 {
                current = Some(id);
            }
        }
        // 旧的无组织部门不能自动并入已有公司，否则会改变原有组织边界。
        let orphan = context
            .query_table(DEPARTMENTS)
            .unwrap()
            .r#where("organization_id", "=", 0_i64)
            .exists()
            .await?;
        let id = if let Some(id) = current {
            id
        } else if let Some(id) = active.filter(|_| !orphan) {
            context
                .query_table(COMPANIES)
                .unwrap()
                .r#where("id", "=", id)
                .update(
                    Values::new()
                        .set("is_default", 1_i64)
                        .set("code", "default"),
                )
                .await?;
            id
        } else {
            let mut name = "默认组织".to_owned();
            let mut n = 1;
            while context
                .query_table(COMPANIES)
                .unwrap()
                .r#where("name", "=", name.clone())
                .exists()
                .await?
            {
                n += 1;
                name = format!("默认组织 {n}");
            }
            context
                .query_table(COMPANIES)
                .unwrap()
                .insert_get_id(
                    Values::new()
                        .set("name", name)
                        .set("is_default", 1_i64)
                        .set("code", "default"),
                    "id",
                )
                .await?
        };
        context
            .query_table(DEPARTMENTS)
            .unwrap()
            .r#where("organization_id", "=", 0_i64)
            .update(Values::new().set("organization_id", id))
            .await?;
        // 跨部门共用的旧岗位保留编号和任职，仅限原组织使用。
        context
            .query_table(POSITIONS)
            .unwrap()
            .r#where("department_id", "=", 0_i64)
            .r#where("shared_organization_id", "=", 0_i64)
            .update(Values::new().set("shared_organization_id", id))
            .await?;
        Ok(())
    })
}
