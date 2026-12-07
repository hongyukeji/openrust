use crate::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

#[doc(hidden)]
pub const __PACKAGE_FEATURE_MIGRATION_NAME: &str = "2026_11_21_000000_create_features_table";

#[doc(hidden)]
pub struct CreateFeaturesTable;

impl Migration for CreateFeaturesTable {
    fn __covered_by(&self) -> Option<&'static str> {
        Some(__PACKAGE_FEATURE_MIGRATION_NAME)
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("features", |table| {
                    table.id();
                    table.string("name", None);
                    table.string("scope", None);
                    table.text("value");
                    table.timestamps();
                    table.unique(&["name", "scope"], None);
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .drop_if_exists("features")
                .await
        })
    }
}

/// 在应用迁移文件中定义标准特性表及其回滚操作。
#[macro_export]
macro_rules! feature_table {
    () => {
        pub static MIGRATION: $crate::feature::CreateFeaturesTable =
            $crate::feature::CreateFeaturesTable;
        pub use self::MIGRATION as Definition;
    };
}
