use openrust::database::{
    DatabaseError, DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext, MigrationEntry},
};

pub(crate) static ENTRIES: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-admin/database/migrations/2026_12_19_000025_add_admin_media_disk.rs",
    &MediaDisk,
)];

struct MediaDisk;
const TABLES: [&str; 2] = ["admin_media", "admin_media_cleanup"];

impl Migration for MediaDisk {
    fn up<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut schema = ctx.schema();
            for table in TABLES {
                if !schema.has_column(table, "disk").await? {
                    schema
                        .table(table, |t| {
                            t.string("disk", 64).default("local");
                        })
                        .await?;
                }
            }
            Ok(())
        })
    }

    fn down<'a>(&'a self, ctx: &'a mut MigrationContext) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            // 先检查两张表，避免旧版本把远端文件或清理任务当成本地路径处理。
            let mut columns = Vec::new();
            for table in TABLES {
                if ctx.schema().has_column(table, "disk").await? {
                    if let Some(query) = ctx.query_table(table)
                        && query.r#where("disk", "<>", "local").exists().await?
                    {
                        return Err(DatabaseError::InvalidMigration(
                            "仍有非本地附件或待清理文件，请先迁移附件并完成清理",
                        ));
                    }
                    columns.push(table);
                }
            }
            for table in columns {
                ctx.schema()
                    .table(table, |t| {
                        t.drop_column(&["disk"]);
                    })
                    .await?;
            }
            Ok(())
        })
    }
}
