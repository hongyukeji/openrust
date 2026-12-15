use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, RwLock, Weak},
};

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;

use super::{
    ErasedStore,
    store::{DatabaseStore, MemoryStore, Store},
};
use crate::{
    Result,
    config::workflow::{StoreConfig, Workflow},
    container::{Container, DriverCell},
    contracts::container::Container as _,
    fail,
    support::facades::{App, Facade},
};

type Factory = Arc<
    dyn Fn(Arc<Container>, StoreDefinition) -> BoxFuture<'static, Result<Arc<dyn ErasedStore>>>
        + Send
        + Sync,
>;
mod lazy;
use lazy::LazyStore;
type RuntimeSettings = HashMap<String, (String, crate::config::DriverSettings)>;

fn take_settings(config: &mut Workflow) -> RuntimeSettings {
    let mut settings = HashMap::new();
    for (name, store) in &mut config.stores {
        if let StoreConfig::Custom(custom) = store
            && let Some(value) = custom.settings.take()
        {
            settings.insert(name.clone(), (custom.driver.clone(), value));
        }
    }
    settings
}

#[derive(Default)]
pub struct Factories {
    drivers: HashMap<String, Factory>,
    settings: RuntimeSettings,
    configured: Option<Workflow>,
}

impl std::fmt::Debug for Factories {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Factories").finish_non_exhaustive()
    }
}

impl Factories {
    fn validate(&self, config: &Workflow) -> Result<()> {
        config.validate()?;
        for (name, store) in &config.stores {
            if let StoreConfig::Custom(custom) = store
                && !self
                    .drivers
                    .contains_key(&custom.driver.to_ascii_lowercase())
            {
                return Err(fail(format!(
                    "工作流存储 {name} 的驱动 {} 未注册",
                    custom.driver
                )));
            }
        }
        super::__Registration::validate()
    }
}

/// 应用注册的工作流存储驱动。
#[derive(Default)]
pub struct Drivers {
    factories: HashMap<String, Factory>,
    config: Option<Workflow>,
}

impl Drivers {
    /// 通过应用注册具名存储，保留进程内参数。
    pub fn configure(&mut self, config: Workflow) -> &mut Self {
        self.config = Some(config);
        self
    }

    pub fn extend<S, F, Work>(&mut self, name: &str, factory: F) -> &mut Self
    where
        S: Store,
        F: Fn(Arc<Container>, StoreDefinition) -> Work + Send + Sync + 'static,
        Work: Future<Output = Result<S>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |container, definition| {
                let work = factory(container, definition);
                Box::pin(async move { Ok(Arc::new(work.await?) as Arc<dyn ErasedStore>) })
            }),
        );
        self
    }

    #[doc(hidden)]
    pub fn register(self, config: &Workflow) -> std::result::Result<Factories, String> {
        let overridden = self.config.is_some();
        let mut config = self.config.unwrap_or_else(|| config.clone());
        let factories = Factories {
            drivers: self.factories,
            settings: take_settings(&mut config),
            configured: None,
        };
        factories
            .validate(&config)
            .map_err(|error| error.to_string())?;
        Ok(Factories {
            configured: overridden.then_some(config),
            ..factories
        })
    }

    pub(crate) fn install(self, container: &Container) -> Result<()> {
        let runtime = container.make::<StoreManager>()?;
        let mut registered = runtime
            .factories
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !runtime
            .stores
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
        {
            return Err(fail("工作流存储已经开始解析，不能再替换配置或工厂"));
        }
        if let Some(mut config) = self.config {
            config.validate()?;
            let settings = take_settings(&mut config);
            container
                .make::<dyn crate::contracts::config::Repository>()?
                .set("workflow", serde_json::to_value(config)?)?;
            registered.settings = settings;
        }
        registered.drivers.extend(self.factories);
        Ok(())
    }
}

/// 具名存储工厂收到的配置。
#[derive(Debug, Clone)]
pub struct StoreDefinition {
    name: String,
    config: StoreConfig,
}

impl StoreDefinition {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn config(&self) -> &StoreConfig {
        &self.config
    }

    pub fn settings<T: 'static>(&self) -> Result<&T> {
        let settings = match &self.config {
            StoreConfig::Custom(store) => store.settings.as_ref(),
            _ => None,
        };
        crate::config::DriverSettings::downcast(settings, format_args!("工作流存储 {}", self.name))
    }

    pub fn json_settings<T: DeserializeOwned>(&self) -> Result<T> {
        let StoreConfig::Custom(config) = &self.config else {
            return Err(fail(format!("工作流存储 {} 没有自定义配置", self.name)));
        };
        let settings = config
            .json
            .clone()
            .ok_or_else(|| fail(format!("工作流存储 {} 没有自定义配置", self.name)))?;
        Ok(serde_json::from_value(settings)?)
    }
}

/// 按名称惰性解析应用级 Store。同一名称只初始化一次，初始化失败可以重试。
pub struct StoreManager {
    owner: Weak<Container>,
    factories: RwLock<Factories>,
    stores: Mutex<HashMap<String, Arc<LazyStore>>>,
}

impl StoreManager {
    pub(crate) fn new(owner: Weak<Container>) -> Self {
        Self {
            owner,
            factories: RwLock::default(),
            stores: Mutex::default(),
        }
    }

    pub(crate) fn validate(&self, config: &Workflow) -> Result<()> {
        self.factories
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .validate(config)
    }

    pub async fn store(&self, name: Option<&str>) -> Result<Arc<dyn ErasedStore>> {
        self.prepare(name, None)?.get().await
    }

    fn prepare(&self, name: Option<&str>, fixed: Option<&Workflow>) -> Result<Arc<LazyStore>> {
        let container = self
            .owner
            .upgrade()
            .ok_or_else(|| fail("工作流应用已释放"))?;
        let registered = self
            .factories
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let current;
        let workflow = if let Some(config) = fixed {
            config
        } else {
            current = container.config()?.section::<Workflow>()?;
            &current
        };
        let name = name.unwrap_or(&workflow.default);
        let mut config = workflow
            .stores
            .get(name)
            .cloned()
            .ok_or_else(|| fail(format!("工作流存储 {name} 未配置")))?;
        if let StoreConfig::Custom(custom) = &mut config
            && let Some((driver, value)) = registered.settings.get(name)
            && driver.eq_ignore_ascii_case(&custom.driver)
        {
            custom.settings = Some(value.clone());
        }
        let factory = registered
            .drivers
            .get(&config.driver().to_ascii_lowercase())
            .cloned();
        let mut stores = self
            .stores
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(stores
            .entry(name.to_owned())
            .or_insert_with(|| {
                Arc::new(LazyStore {
                    owner: self.owner.clone(),
                    standalone: fixed.map(|_| container),
                    definition: StoreDefinition {
                        name: name.into(),
                        config,
                    },
                    factory,
                    cell: DriverCell::default(),
                })
            })
            .clone())
    }
}

/// 应用默认工作流存储，与具名解析共享驱动实例。
pub struct Manager {
    runtime: Arc<StoreManager>,
    fixed: Option<(Workflow, Arc<Container>)>,
}

impl Manager {
    pub fn new(config: &Workflow, mut drivers: Factories, services: Arc<Container>) -> Self {
        let config = drivers.configured.take().unwrap_or_else(|| config.clone());
        let mut runtime = StoreManager::new(Arc::downgrade(&services));
        runtime.factories = RwLock::new(drivers);
        Self {
            runtime: Arc::new(runtime),
            fixed: Some((config, services)),
        }
    }

    pub(super) fn registered(runtime: Arc<StoreManager>) -> Self {
        Self {
            runtime,
            fixed: None,
        }
    }

    pub fn of(services: &Container) -> Arc<Self> {
        services.make::<Self>().expect("应用尚未注册工作流管理器")
    }

    pub fn store(&self) -> Result<Arc<dyn ErasedStore>> {
        Ok(self
            .runtime
            .prepare(None, self.fixed.as_ref().map(|(config, _)| config))?)
    }
}

impl LazyStore {
    async fn get(&self) -> Result<Arc<dyn ErasedStore>> {
        if let Some(store) = self.cell.get() {
            return Ok(store.clone());
        }
        let container = self
            .standalone
            .clone()
            .or_else(|| self.owner.upgrade())
            .ok_or_else(|| fail("工作流应用已释放"))?;
        let owner = container.clone();
        let definition = self.definition.clone();
        let factory = self.factory.clone();
        let value = self
            .cell
            .resolve(
                &owner,
                || format!("工作流存储 {}", self.definition.name),
                move || async move {
                    if let Some(factory) = factory {
                        return factory(container, definition).await;
                    }
                    match definition.config {
                        StoreConfig::Memory => {
                            Ok(Arc::new(MemoryStore::default()) as Arc<dyn ErasedStore>)
                        }
                        StoreConfig::Database(settings) => {
                            let database = container.make::<crate::database::DatabaseManager>()?;
                            let connection = database.connection(settings.connection.as_deref())?;
                            Ok(Arc::new(DatabaseStore::new(connection, settings)?)
                                as Arc<dyn ErasedStore>)
                        }
                        _ => Err(fail(format!(
                            "工作流存储 {} 的驱动尚不可用",
                            definition.name
                        ))),
                    }
                },
            )
            .await?;
        Ok(value.clone())
    }
}

/// 解析当前应用的默认工作流存储。
pub async fn store() -> Result<Arc<dyn ErasedStore>> {
    let app = App::get_facade_application()?.ok_or_else(|| fail("缺少工作流应用上下文"))?;
    app.make::<StoreManager>().await?.store(None).await
}
