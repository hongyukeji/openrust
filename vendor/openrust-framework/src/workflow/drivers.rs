use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, RwLock, Weak},
};

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use tokio::sync::OnceCell;

use super::{
    ErasedStore,
    store::{DatabaseStore, MemoryStore, Store},
};
use crate::{
    Result,
    config::workflow::{StoreConfig, Workflow},
    container::Container,
    contracts::container::Container as _,
    fail,
    support::facades::{App, Facade},
};

type Factory = Arc<
    dyn Fn(Arc<Container>, StoreDefinition) -> BoxFuture<'static, Result<Arc<dyn ErasedStore>>>
        + Send
        + Sync,
>;
type StoreCell = Arc<OnceCell<Arc<dyn ErasedStore>>>;

/// 应用注册的工作流存储驱动。
#[derive(Default)]
pub struct Drivers {
    factories: HashMap<String, Factory>,
}

impl Drivers {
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

    pub(crate) fn install(self, container: &Container) -> Result<()> {
        let runtime = container.make::<StoreManager>()?;
        runtime
            .factories
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(self.factories);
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

    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    pub fn settings<T: DeserializeOwned>(&self) -> Result<T> {
        let StoreConfig::Custom(config) = &self.config else {
            return Err(fail(format!("工作流存储 {} 没有自定义配置", self.name)));
        };
        let settings = config
            .settings
            .clone()
            .ok_or_else(|| fail(format!("工作流存储 {} 没有自定义配置", self.name)))?;
        Ok(serde_json::from_value(settings)?)
    }
}

/// 按名称惰性解析应用级 Store。同一名称只初始化一次，初始化失败可以重试。
pub struct StoreManager {
    owner: Weak<Container>,
    factories: RwLock<HashMap<String, Factory>>,
    stores: Mutex<HashMap<String, StoreCell>>,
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
        config.validate()?;
        let factories = self
            .factories
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (name, store) in &config.stores {
            if let StoreConfig::Custom(custom) = store
                && !factories.contains_key(&custom.driver.to_ascii_lowercase())
            {
                return Err(fail(format!(
                    "工作流存储 {name} 的驱动 {} 未注册",
                    custom.driver
                )));
            }
        }
        Ok(())
    }

    pub async fn store(&self, name: Option<&str>) -> Result<Arc<dyn ErasedStore>> {
        let container = self
            .owner
            .upgrade()
            .ok_or_else(|| fail("工作流应用已释放"))?;
        let workflow = container.config()?.section::<Workflow>()?;
        let name = name.unwrap_or(&workflow.default);
        let config = workflow
            .stores
            .get(name)
            .cloned()
            .ok_or_else(|| fail(format!("工作流存储 {name} 未配置")))?;
        let cell = self
            .stores
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(name.to_owned())
            .or_default()
            .clone();
        let factory = self
            .factories
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&config.driver().to_ascii_lowercase())
            .cloned();
        let definition = StoreDefinition {
            name: name.into(),
            config,
        };
        let value = cell
            .get_or_try_init(|| async move {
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
            })
            .await?;
        Ok(value.clone())
    }
}

/// 解析当前应用的默认工作流存储。
pub async fn store() -> Result<Arc<dyn ErasedStore>> {
    let app = App::get_facade_application()?.ok_or_else(|| fail("缺少工作流应用上下文"))?;
    app.make::<StoreManager>().await?.store(None).await
}
