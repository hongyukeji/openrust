use crate::{
    FeatureManager,
    drivers::{ArrayDriver, DatabaseDriver},
    feature_manager::FeatureRegistry,
    typed_store::TypedStore,
};
use openrust::{
    config::features::{Features, Store},
    contracts::{container::Container as _, foundation::Application as _},
    database::migrations::Migrator,
    feature::{__PACKAGE_FEATURE_MIGRATION_NAME, __Store, __registered_store},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;

pub struct PennantServiceProvider;
impl ServiceProvider for PennantServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        let testing = config
            .get("app.env")
            .is_some_and(|value| value == "testing")
            && config.get("pennant.default").is_none();
        self.merge_startup_config(config, crate::configuration::load(env)?, "pennant")?;
        self.merge_startup_config(
            config,
            crate::configuration::load_features(env, testing)?,
            "features",
        )
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .singleton::<FeatureRegistry, _>(|_| Ok(Arc::new(FeatureRegistry::default())))?;
            app.container().scoped::<FeatureManager, _>(|container| {
                Ok(Arc::new(FeatureManager::new(
                    container.get::<dyn openrust::contracts::config::Repository>("config")?,
                    container.make::<openrust::database::DatabaseManager>()?,
                    container.make::<openrust::auth::AuthManager>()?,
                    container.make::<openrust::events::Dispatcher>()?,
                    container.make::<FeatureRegistry>()?,
                )))
            })?;
            let memory = Arc::new(ArrayDriver::default());
            app.container()
                .singleton::<openrust::feature::Fakes, _>(|_| Ok(Arc::default()))?;
            app.container()
                .scoped::<openrust::feature::Memos, _>(|_| Ok(Arc::default()))?;
            app.container().scoped::<dyn __Store, _>(move |container| {
                Ok(Arc::new(TypedStore::Legacy {
                    manager: container.make::<FeatureManager>()?,
                    memory: memory.clone(),
                }))
            })?;
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            crate::typed_store::ensure_unique_flags()?;
            self.publishes(
                app,
                &[("config/pennant.rs", include_bytes!("../config/pennant.rs"))],
                "pennant-config",
            )?;
            self.commands(app, crate::commands::register);
            let config = app.config()?;
            let legacy_migration = config
                .get("pennant.stores.database.table")
                .and_then(|value| value.as_str().map(str::to_owned))
                .as_deref()
                == Some("features")
                && config
                    .get("pennant.stores.database.connection")
                    .is_none_or(|value| value.is_null());
            let typed_migration = boot_typed_store(app, config.as_ref())
                .await
                .map_err(|error| openrust::foundation::StartupError::Features(error.to_string()))?;
            let migrator = app.make::<Migrator>().await?;
            let mut feature_tables = migrator.application_entries().filter(|entry| {
                entry.migration.__covered_by() == Some(__PACKAGE_FEATURE_MIGRATION_NAME)
            });
            let application_table = feature_tables.next();
            if feature_tables.next().is_some() {
                return Err(openrust::fail("应用只能登记一个 feature::table!() 迁移").into());
            }
            let enable_package =
                application_table.map_or(legacy_migration || typed_migration, |entry| {
                    std::path::Path::new(entry.path)
                        .file_stem()
                        .and_then(std::ffi::OsStr::to_str)
                        == Some(__PACKAGE_FEATURE_MIGRATION_NAME)
                });
            self.load_conditional_package_migrations(app, Self::migrations(), enable_package)
                .await?;
            Ok(())
        })
    }
}

async fn boot_typed_store(
    app: &Application,
    config: &dyn openrust::contracts::config::Repository,
) -> openrust::Result<bool> {
    if config
        .get("features.store")
        .is_none_or(|value| value.is_null())
    {
        return Ok(false);
    }
    let features = config.section::<Features>()?;
    if let Some(store) = __registered_store(app, features.store.name()).await? {
        app.container()
            .singleton::<dyn __Store, _>(move |_| Ok(store.clone()))?;
        return Ok(false);
    }
    let (store, migration) = match &features.store {
        Store::Memory => (TypedStore::Memory(Arc::new(ArrayDriver::default())), false),
        Store::Database => {
            let connection = features.connection.as_deref();
            let database = app.make::<openrust::database::DatabaseManager>().await?;
            let mut driver = DatabaseDriver::new(database.connection(connection)?)
                .with_table(&features.table)?;
            if let Some(timezone) = config
                .get("app.timezone")
                .and_then(|value| value.as_str().map(str::to_owned))
            {
                driver = driver.with_timezone(&timezone)?;
            }
            (
                TypedStore::Configured(Arc::new(driver)),
                connection.is_none() && features.table == "features",
            )
        }
        Store::Custom(name) => return Err(openrust::fail(format!("特性存储驱动 `{name}` 未注册"))),
    };
    let store = Arc::new(store);
    app.container()
        .singleton::<dyn __Store, _>(move |_| Ok(store.clone()))?;
    Ok(migration)
}
impl PennantServiceProvider {
    pub fn migrations() -> &'static [openrust::database::migrations::MigrationEntry] {
        static ENTRIES: &[openrust::database::migrations::MigrationEntry] = &[
            openrust::database::migrations::MigrationEntry::new(
                "vendor/openrust-pennant/database/migrations/2026_11_21_000000_create_features_table.rs",
                &crate::create_features_table::MIGRATION,
            ),
        ];
        ENTRIES
    }
}
