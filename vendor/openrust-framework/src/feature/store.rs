use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, PoisonError, RwLock},
};

use serde_json::Value;

use super::{__Store, __StoreFuture, __StoredValues, ScopeKey};
use crate::{
    Result, container::Container, contracts::container::Container as _, foundation::Application,
};

/// 以特性名和作用域为键的 JSON 文本。
pub type StoredValues = HashMap<(String, ScopeKey), String>;

/// 应用通过 [`Drivers`] 注册的特性存储。
pub trait FeatureStore: Send + Sync + 'static {
    /// 批量读取特性与作用域的组合。特性名称按字典序排列且唯一。省略没有存储值的组合。
    fn get_many(
        &self,
        features: &[&str],
        scopes: &[ScopeKey],
    ) -> impl Future<Output = Result<StoredValues>> + Send;

    /// 原子地填入缺失的值。插入成功时返回 `None`，已有值时返回其原始 JSON 文本。
    fn add(
        &self,
        feature: &str,
        scope: &ScopeKey,
        value: &str,
    ) -> impl Future<Output = Result<Option<String>>> + Send;

    fn set(
        &self,
        feature: &str,
        scope: &ScopeKey,
        value: &str,
    ) -> impl Future<Output = Result<()>> + Send;

    /// 更新已有的值，跳过缺少此特性记录的作用域。
    fn update_all(&self, feature: &str, value: &str) -> impl Future<Output = Result<()>> + Send;

    fn forget(&self, feature: &str, scope: &ScopeKey) -> impl Future<Output = Result<()>> + Send;

    /// 删除至少一个指定特性在所有作用域中的值。
    fn purge(&self, features: &[&str]) -> impl Future<Output = Result<()>> + Send;

    fn stored_names(&self) -> impl Future<Output = Result<Vec<String>>> + Send;

    /// 列出存储自行定义的特性。缺少存储值的外部特性保持不启用。
    fn defined_for(&self, _scope: &ScopeKey) -> impl Future<Output = Result<Vec<String>>> + Send {
        std::future::ready(Ok(Vec::new()))
    }
}

type Factory =
    Arc<dyn Fn(Arc<Container>) -> __StoreFuture<'static, Arc<dyn __Store>> + Send + Sync>;

/// 应用的特性存储驱动注册表。启动时仅运行选中的工厂。
#[derive(Default)]
pub struct Drivers {
    factories: HashMap<String, Factory>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<_> = self.factories.keys().collect();
        names.sort_unstable();
        formatter
            .debug_struct("Drivers")
            .field("drivers", &names)
            .finish()
    }
}

#[derive(Default)]
struct Registry(RwLock<HashMap<String, Factory>>);

impl Drivers {
    /// 注册驱动工厂。同名（忽略大小写）的注册以后一次为准。
    pub fn extend<S, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        S: FeatureStore,
        F: Fn(Arc<Container>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<S>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |container| {
                let output = factory(container);
                Box::pin(async move { Ok(Arc::new(RegisteredStore(output.await?)) as _) })
            }),
        );
        self
    }

    pub(crate) fn install(self, container: &Container) -> Result<()> {
        container.singleton_if::<Registry, _>(|_| Ok(Arc::default()))?;
        container
            .make::<Registry>()?
            .0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(self.factories);
        Ok(())
    }
}

#[doc(hidden)]
pub async fn __registered_store(app: &Application, name: &str) -> Result<Option<Arc<dyn __Store>>> {
    let container = app.container_handle();
    if !container.bound::<Registry>() {
        return Ok(None);
    }
    let factory = container
        .make::<Registry>()?
        .0
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&name.to_ascii_lowercase())
        .cloned();
    match factory {
        Some(factory) => factory(container).await.map(Some),
        None => Ok(None),
    }
}

struct RegisteredStore<S>(S);

impl<S: FeatureStore> __Store for RegisteredStore<S> {
    fn get_many<'a>(
        &'a self,
        names: &'a [&'a str],
        scopes: &'a [ScopeKey],
    ) -> __StoreFuture<'a, __StoredValues> {
        Box::pin(async move {
            let values = self.0.get_many(names, scopes).await?;
            Ok(values
                .into_iter()
                .map(|((name, scope), value)| ((name, scope.0), value))
                .collect())
        })
    }

    fn save_resolved<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        valid: fn(&Value) -> bool,
        value: Value,
        replace: bool,
    ) -> __StoreFuture<'a, Value> {
        Box::pin(async move {
            let raw = value.to_string();
            if !replace {
                match self.0.add(name, scope, &raw).await? {
                    None => return Ok(value),
                    Some(previous) => {
                        if let Ok(previous) = serde_json::from_str(&previous)
                            && valid(&previous)
                        {
                            return Ok(previous);
                        }
                    }
                }
            }
            tracing::warn!(feature = name, "特性存储值无法解码，已重新解析");
            self.0.set(name, scope, &raw).await?;
            Ok(value)
        })
    }

    fn write<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        value: Option<Value>,
    ) -> __StoreFuture<'a, ()> {
        Box::pin(async move {
            match value {
                Some(value) => self.0.set(name, scope, &value.to_string()).await,
                None => self.0.forget(name, scope).await,
            }
        })
    }

    fn write_everyone<'a>(&'a self, name: &'a str, value: Option<Value>) -> __StoreFuture<'a, ()> {
        Box::pin(async move {
            match value {
                Some(value) => self.0.update_all(name, &value.to_string()).await,
                None => self.0.purge(&[name]).await,
            }
        })
    }

    fn defined_for<'a>(&'a self, scope: &'a ScopeKey) -> __StoreFuture<'a, Vec<String>> {
        Box::pin(self.0.defined_for(scope))
    }

    fn stored_names(&self) -> __StoreFuture<'_, Vec<String>> {
        Box::pin(self.0.stored_names())
    }

    fn purge<'a>(&'a self, names: &'a [&'a str]) -> __StoreFuture<'a, ()> {
        Box::pin(self.0.purge(names))
    }
}
