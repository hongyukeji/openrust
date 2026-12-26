use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, RwLock},
};

use crate::config::search::{CustomEngine, EngineConfig, Search as SearchConfig};
use crate::container::DriverCell;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{
    Result, container::Container, contracts::container::Container as _, database::query::Vector,
    http::HttpFuture,
};

use super::{Document, Index, semantic::Embedder};
#[cfg(feature = "search")]
use super::{Field, meilisearch::Meilisearch, turbopuffer::Turbopuffer, typesense::Typesense};

/// 存储模型文档并返回搜索命中主键的驱动。
pub trait Engine: Send + Sync + 'static {
    fn upsert(
        &self,
        index: &Index,
        documents: &[Document],
    ) -> impl Future<Output = Result<()>> + Send;
    fn delete(&self, index: &Index, keys: &[Value]) -> impl Future<Output = Result<()>> + Send;
    fn search(&self, index: &Index, search: &Search) -> impl Future<Output = Result<Hits>> + Send;
    fn flush(&self, index: &Index) -> impl Future<Output = Result<()>> + Send;
    fn sync_index(&self, index: &Index) -> impl Future<Output = Result<()>> + Send;
    fn delete_index(&self, name: &str) -> impl Future<Output = Result<bool>> + Send;
}

/// 搜索引擎收到的筛选。
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Filter {
    pub field: String,
    pub operator: Operator,
    pub value: Value,
}

impl Filter {
    pub fn new(field: impl Into<String>, operator: Operator, value: Value) -> Self {
        Self {
            field: field.into(),
            operator,
            value,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Operator {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    NotIn,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sort {
    pub field: String,
    pub descending: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Ranking {
    Text,
    Semantic {
        vector: Option<Vector>,
        min_similarity: Option<f64>,
    },
    Hybrid {
        vector: Option<Vector>,
        min_similarity: Option<f64>,
        text_weight: f64,
        semantic_weight: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Search {
    pub terms: String,
    pub ranking: Ranking,
    pub filters: Vec<Filter>,
    pub sort: Vec<Sort>,
    pub offset: u64,
    pub limit: Option<u64>,
    pub count: bool,
    pub options: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Hits {
    pub keys: Vec<Value>,
    pub total: u64,
    pub raw: Value,
}

impl Hits {
    pub const fn new(keys: Vec<Value>, total: u64) -> Self {
        Self {
            keys,
            total,
            raw: Value::Null,
        }
    }

    pub fn raw(mut self, raw: Value) -> Self {
        self.raw = raw;
        self
    }
}

pub(crate) trait ErasedEngine: Send + Sync {
    fn upsert<'a>(
        &'a self,
        index: &'a Index,
        documents: &'a [Document],
    ) -> HttpFuture<'a, Result<()>>;
    fn delete<'a>(&'a self, index: &'a Index, keys: &'a [Value]) -> HttpFuture<'a, Result<()>>;
    fn search<'a>(&'a self, index: &'a Index, request: &'a Search) -> HttpFuture<'a, Result<Hits>>;
    fn flush<'a>(&'a self, index: &'a Index) -> HttpFuture<'a, Result<()>>;
    fn sync_index<'a>(&'a self, index: &'a Index) -> HttpFuture<'a, Result<()>>;
    fn delete_index<'a>(&'a self, name: &'a str) -> HttpFuture<'a, Result<bool>>;
}

impl<E: Engine> ErasedEngine for E {
    fn upsert<'a>(
        &'a self,
        index: &'a Index,
        documents: &'a [Document],
    ) -> HttpFuture<'a, Result<()>> {
        Box::pin(Engine::upsert(self, index, documents))
    }

    fn delete<'a>(&'a self, index: &'a Index, keys: &'a [Value]) -> HttpFuture<'a, Result<()>> {
        Box::pin(Engine::delete(self, index, keys))
    }

    fn search<'a>(&'a self, index: &'a Index, request: &'a Search) -> HttpFuture<'a, Result<Hits>> {
        Box::pin(Engine::search(self, index, request))
    }

    fn flush<'a>(&'a self, index: &'a Index) -> HttpFuture<'a, Result<()>> {
        Box::pin(Engine::flush(self, index))
    }

    fn sync_index<'a>(&'a self, index: &'a Index) -> HttpFuture<'a, Result<()>> {
        Box::pin(Engine::sync_index(self, index))
    }

    fn delete_index<'a>(&'a self, name: &'a str) -> HttpFuture<'a, Result<bool>> {
        Box::pin(Engine::delete_index(self, name))
    }
}

type Factory = Arc<
    dyn Fn(Arc<Container>, EngineDefinition) -> HttpFuture<'static, Result<Arc<dyn ErasedEngine>>>
        + Send
        + Sync,
>;

/// 为应用注册可延迟创建的搜索引擎。
#[derive(Default)]
pub struct Drivers {
    factories: HashMap<String, Factory>,
    config: Option<SearchConfig>,
    definitions: HashMap<String, CustomEngine>,
    embedder: Option<Embedder>,
}

impl Drivers {
    /// 整体替换当前应用的搜索配置，保留自定义驱动参数的 Rust 类型。
    pub fn configure(&mut self, config: SearchConfig) -> &mut Self {
        self.config = Some(config);
        self
    }

    /// 为当前应用提供驱动参数，驱动仍由 search.engine 选择。
    pub fn define_engine(&mut self, engine: CustomEngine) -> &mut Self {
        self.definitions
            .insert(engine.driver.to_ascii_lowercase(), engine);
        self
    }

    pub fn extend<E, F, Work>(&mut self, name: &str, factory: F) -> &mut Self
    where
        E: Engine,
        F: Fn(Arc<Container>, EngineDefinition) -> Work + Send + Sync + 'static,
        Work: Future<Output = Result<E>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |container, definition| {
                let engine = factory(container, definition);
                Box::pin(async move { Ok(Arc::new(engine.await?) as Arc<dyn ErasedEngine>) })
            }),
        );
        self
    }

    /// 注册按输入顺序返回向量的应用嵌入函数。
    pub fn embed_with<F, Work>(&mut self, embedder: F) -> &mut Self
    where
        F: Fn(Vec<String>) -> Work + Send + Sync + 'static,
        Work: Future<Output = Result<Vec<Vector>>> + Send + 'static,
    {
        self.embedder = Some(Arc::new(move |texts| Box::pin(embedder(texts))));
        self
    }

    pub(crate) fn install(mut self, container: &Container) -> Result<()> {
        let runtime = container.make::<Runtime>()?;
        if let Some(mut config) = self.config {
            if runtime.engine.get().is_some() {
                return Err(crate::fail("搜索引擎已经初始化，不能再替换搜索配置"));
            }
            if let EngineConfig::Custom(custom) = &mut config.engine {
                // 只有可序列化的部分进入配置仓库；进程内参数随应用注册。
                self.definitions
                    .insert(custom.driver.to_ascii_lowercase(), custom.clone());
                custom.settings = None;
            }
            container
                .make::<dyn crate::contracts::config::Repository>()?
                .set("search", config.into_value()?)?;
        }
        runtime
            .drivers
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(self.factories);
        runtime
            .definitions
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(self.definitions);
        if let Some(embedder) = self.embedder {
            *runtime
                .embedder
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(embedder);
        }
        Ok(())
    }
}

/// 自定义驱动工厂收到的应用配置。
#[derive(Clone)]
pub struct EngineDefinition {
    config: EngineConfig,
    raw: EngineParameters,
}

#[derive(Clone)]
pub(super) struct EngineParameters {
    driver: String,
    settings: Value,
}

impl std::fmt::Debug for EngineDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineDefinition")
            .field("driver", &self.driver())
            .finish_non_exhaustive()
    }
}

impl EngineDefinition {
    pub const fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn driver(&self) -> &str {
        &self.raw.driver
    }

    pub fn settings<T: 'static>(&self) -> Result<&T> {
        let settings = match &self.config {
            EngineConfig::Custom(engine) => engine.settings.as_ref(),
            _ => None,
        };
        crate::config::DriverSettings::downcast(
            settings,
            format_args!("搜索引擎 `{}`", self.driver()),
        )
    }

    pub fn json_settings<T: DeserializeOwned>(&self) -> Result<T> {
        self.raw.json_settings()
    }
}

impl EngineParameters {
    pub(super) fn json_settings<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_value(self.settings.clone()).map_err(|error| {
            crate::Error::from(error).context(format!("无法读取搜索引擎 `{}` 的设置", self.driver))
        })
    }

    fn builtin(&self) -> Result<Option<Arc<dyn ErasedEngine>>> {
        match self.driver.as_str() {
            #[cfg(feature = "search")]
            "meilisearch" => Ok(Some(Arc::new(Meilisearch::configured(self)?))),
            #[cfg(feature = "search")]
            "typesense" => Ok(Some(Arc::new(Typesense::configured(self)?))),
            #[cfg(feature = "search")]
            "turbopuffer" => Ok(Some(Arc::new(Turbopuffer::configured(self)?))),
            _ => Ok(None),
        }
    }
}

#[derive(Default)]
pub(crate) struct Runtime {
    drivers: RwLock<HashMap<String, Factory>>,
    definitions: RwLock<HashMap<String, CustomEngine>>,
    embedder: RwLock<Option<Embedder>>,
    engine: DriverCell<Arc<dyn ErasedEngine>>,
}

impl Runtime {
    pub(super) fn embedder(&self) -> Option<Embedder> {
        self.embedder
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn factory(&self, name: &str) -> Result<Factory> {
        self.drivers
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .cloned()
            .ok_or_else(|| crate::fail(format!("搜索引擎 `{name}` 未注册")))
    }

    pub(crate) fn validate(&self, config: &dyn crate::contracts::config::Repository) -> Result<()> {
        if config.get("search").is_some_and(|value| !value.is_object()) {
            return Err(crate::fail("search 必须是配置对象"));
        }
        if config
            .get("search.engine")
            .is_some_and(|value| value.as_str().is_none_or(|name| name.trim().is_empty()))
        {
            return Err(crate::fail("search.engine 必须为非空驱动名"));
        }
        if config
            .get("search.queue")
            .is_some_and(|value| !value.is_boolean())
        {
            return Err(crate::fail("search.queue 必须为布尔值"));
        }
        if config
            .get("search.prefix")
            .is_some_and(|value| !value.is_string())
        {
            return Err(crate::fail("search.prefix 必须为字符串"));
        }
        super::queued::debounce_window(config)?;
        let (driver, settings) = configured(config);
        let definition = EngineParameters { driver, settings };
        if !matches!(definition.driver.as_str(), "database" | "discard")
            && definition.builtin()?.is_none()
        {
            self.factory(&definition.driver)?;
        }
        Ok(())
    }

    pub(super) async fn current(
        self: &Arc<Self>,
        container: Arc<Container>,
        mut definition: EngineParameters,
    ) -> Result<Arc<dyn ErasedEngine>> {
        let runtime = self.clone();
        let owner = container.clone();
        let engine = self
            .engine
            .resolve(
                &container,
                || "搜索引擎".into(),
                move || async move {
                    if let Some(engine) = definition.builtin()? {
                        return Ok(engine);
                    }
                    let factory = runtime.factory(&definition.driver)?;
                    let mut custom = runtime
                        .definitions
                        .read()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .get(&definition.driver)
                        .cloned()
                        .unwrap_or_else(|| EngineConfig::custom(&definition.driver));
                    if let Some(json) = &custom.json {
                        definition.settings = json.clone();
                    } else if !definition.settings.is_null() {
                        custom.json = Some(definition.settings.clone());
                    }
                    factory(
                        owner,
                        EngineDefinition {
                            config: custom.into(),
                            raw: definition,
                        },
                    )
                    .await
                },
            )
            .await?;
        Ok(engine.clone())
    }
}

#[cfg(feature = "search")]
pub(super) fn weighted_text_fields(index: &Index) -> Vec<&Field> {
    let mut fields = index
        .fields
        .iter()
        .filter(|field| field.text.is_some())
        .collect::<Vec<_>>();
    fields.sort_by_key(|field| std::cmp::Reverse(field.weight));
    fields
}

#[cfg(feature = "search")]
pub(super) fn http_success(
    response: crate::http::client::Response,
) -> Result<crate::http::client::Response> {
    if response.successful() {
        Ok(response)
    } else {
        Err(crate::http::client::Error::Status(Box::new(response)).into())
    }
}

#[cfg(feature = "search")]
pub(super) fn http_found(
    response: crate::http::client::Response,
) -> Result<Option<crate::http::client::Response>> {
    if response.status() == http::StatusCode::NOT_FOUND {
        Ok(None)
    } else {
        http_success(response).map(Some)
    }
}

pub(crate) fn configured(config: &dyn crate::contracts::config::Repository) -> (String, Value) {
    let driver = config
        .get("search.engine")
        .and_then(|name| name.as_str().map(str::to_ascii_lowercase))
        .unwrap_or_else(|| "database".into());
    let settings = config
        .get(&format!("search.engines.{driver}"))
        .unwrap_or(Value::Null);
    (driver, settings)
}

pub(crate) async fn current(container: Arc<Container>) -> Result<Option<Arc<dyn ErasedEngine>>> {
    let config = container.make::<dyn crate::contracts::config::Repository>()?;
    let (driver, settings) = configured(config.as_ref());
    if matches!(driver.as_str(), "database" | "discard") {
        return Ok(None);
    }
    container
        .make::<Runtime>()?
        .current(container, EngineParameters { driver, settings })
        .await
        .map(Some)
}
