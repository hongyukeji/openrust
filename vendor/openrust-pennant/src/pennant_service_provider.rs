use crate::{
    FeatureManager,
    drivers::{ArrayDriver, DatabaseDriver},
    feature_manager::FeatureRegistry,
    typed_store::TypedStore,
};
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    feature::{__Store, __registered_store},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;

pub struct PennantServiceProvider;
impl ServiceProvider for PennantServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            if !app.configuration_is_cached() {
                let env = app.make::<openrust::config::Environment>().await?;
                self.merge_config_from(app, crate::configuration::load(&env)?, "pennant")?;
                self.merge_config_from(
                    app,
                    crate::configuration::load_features(&env)?,
                    "features",
                )?;
            }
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
            let typed_migration = boot_typed_store(app, config.as_ref()).await?;
            if legacy_migration || typed_migration {
                self.load_migrations_from(app, Self::migrations()).await?;
            }
            Ok(())
        })
    }
}

async fn boot_typed_store(
    app: &Application,
    config: &dyn openrust::contracts::config::Repository,
) -> openrust::Result<bool> {
    let Some(name) = config.get("features.store").filter(|name| !name.is_null()) else {
        return Ok(false);
    };
    let name = name
        .as_str()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| openrust::fail("features.store 须为非空的存储驱动名称"))?
        .to_ascii_lowercase();
    if let Some(store) = __registered_store(app, &name).await? {
        app.container()
            .singleton::<dyn __Store, _>(move |_| Ok(store.clone()))?;
        return Ok(false);
    }
    let (store, migration) = match name.as_str() {
        "memory" => (
            TypedStore::Configured(Arc::new(ArrayDriver::default())),
            false,
        ),
        "database" => {
            let connection = config
                .get("features.connection")
                .filter(|value| !value.is_null());
            let connection = connection
                .as_ref()
                .map(|value| {
                    value
                        .as_str()
                        .ok_or_else(|| openrust::fail("features.connection 须为连接名称"))
                })
                .transpose()?;
            let table = config.get("features.table");
            let table = match table.as_ref() {
                None => "features",
                Some(value) => value
                    .as_str()
                    .ok_or_else(|| openrust::fail("features.table 须为表名"))?,
            };
            let database = app.make::<openrust::database::DatabaseManager>().await?;
            let mut driver =
                DatabaseDriver::new(database.connection(connection)?).with_table(table)?;
            if let Some(timezone) = config
                .get("app.timezone")
                .and_then(|value| value.as_str().map(str::to_owned))
            {
                driver = driver.with_timezone(&timezone)?;
            }
            (
                TypedStore::Configured(Arc::new(driver)),
                connection.is_none() && table == "features",
            )
        }
        _ => return Err(openrust::fail(format!("特性存储驱动 `{name}` 未注册"))),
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
