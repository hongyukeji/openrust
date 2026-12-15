use openrust::database::migrations::MigrationEntry;

openrust::database::migrations!(fn discovered = "database/migrations");

// 将跨模块入口留在源码中，迁移文件的发现和排序仍由宏负责。
pub(crate) const fn entries() -> &'static [MigrationEntry] {
    discovered()
}
