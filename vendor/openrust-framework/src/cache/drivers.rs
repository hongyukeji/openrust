use std::{
    any::Any,
    collections::BTreeMap,
    num::NonZeroU64,
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};

use crate::container::DriverCell;
use serde::de::DeserializeOwned;

use super::{CacheError, CacheFuture, CacheManager, CacheResult, Value};
use crate::config::cache::StoreConfig;
use crate::contracts::cache::Store;
use crate::{
    container::Container,
    contracts::{
        cache::{CanFlushLocks, Lock, LockProvider},
        container::Container as _,
    },
};

#[derive(Clone)]
pub struct StoreDefinition {
    name: String,
    prefix: Arc<str>,
    settings: Option<serde_json::Value>,
    config: StoreConfig,
    decoded: Arc<OnceLock<Box<dyn Any + Send + Sync>>>,
}

impl StoreDefinition {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 返回该存储的配置，替换内置驱动时保留原配置类型。
    #[must_use]
    pub const fn config(&self) -> &StoreConfig {
        &self.config
    }

    pub fn settings<T: 'static>(&self) -> crate::Result<&T> {
        let settings = match &self.config {
            StoreConfig::Custom(custom) => custom.settings.as_ref(),
            _ => None,
        };
        crate::config::DriverSettings::downcast(settings, format_args!("缓存存储 `{}`", self.name))
    }

    pub fn json_settings<T: DeserializeOwned + Send + Sync + 'static>(&self) -> crate::Result<&T> {
        let invalid = || {
            crate::fail(format!(
                "缓存存储 `{}` 缺少有效的 {} 配置",
                self.name,
                std::any::type_name::<T>()
            ))
        };
        if self.decoded.get().is_none() {
            let raw = self.settings.as_ref().ok_or_else(invalid)?;
            let settings = T::deserialize(raw).map_err(|_| invalid())?;
            let _ = self.decoded.set(Box::new(settings));
        }
        self.decoded
            .get()
            .and_then(|value| value.downcast_ref())
            .ok_or_else(invalid)
    }
}

impl std::fmt::Debug for StoreDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoreDefinition")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

type Factory = Arc<
    dyn Fn(Arc<Container>, StoreDefinition) -> CacheFuture<'static, crate::Result<Arc<dyn Store>>>
        + Send
        + Sync,
>;

#[derive(Default)]
pub struct Drivers {
    factories: BTreeMap<String, Factory>,
    stores: BTreeMap<String, crate::config::cache::StoreConfig>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drivers")
            .field("drivers", &self.factories.keys())
            .finish()
    }
}

impl Drivers {
    pub fn add_store(
        &mut self,
        name: impl Into<String>,
        store: impl Into<crate::config::cache::StoreConfig>,
    ) -> &mut Self {
        self.stores.insert(name.into(), store.into());
        self
    }

    pub fn extend<S, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        S: super::Store,
        F: Fn(Arc<Container>, StoreDefinition) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<S>> + Send + 'static,
    {
        self.extend_value(name, move |app, definition| {
            let prefix = definition.prefix.clone();
            let future = factory(app, definition);
            async move {
                Ok(super::string_adapter::Adapter {
                    store: Arc::new(future.await?),
                    prefix,
                })
            }
        })
    }

    pub fn extend_value<S, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        S: Store + 'static,
        F: Fn(Arc<Container>, StoreDefinition) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<S>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |app, definition| {
                let pending = factory(app, definition);
                Box::pin(async move {
                    let store = pending.await?;
                    Ok(Arc::new(store) as Arc<dyn Store>)
                })
            }),
        );
        self
    }

    pub(crate) fn install(self, app: Arc<Container>) -> crate::support::ProviderResult {
        let manager = app.make::<CacheManager>()?;
        for (name, factory) in self.factories {
            let owner = Arc::downgrade(&app);
            manager.extend_configured(name, move |manager, config, definition| {
                let name = config["store"]
                    .as_str()
                    .ok_or(CacheError::InvalidConfiguration)?;
                let definition = match definition {
                    Some(registered) => registered.clone(),
                    None => {
                        let mut raw = config.clone();
                        raw.as_object_mut()
                            .ok_or(CacheError::InvalidConfiguration)?
                            .remove("store");
                        serde_json::from_value(raw).map_err(super::backend)?
                    }
                };
                let store = LazyStore(Arc::new(Backend {
                    owner: owner.clone(),
                    factory: factory.clone(),
                    definition: StoreDefinition {
                        name: name.to_owned(),
                        prefix: manager.prefix(config)?.into(),
                        settings: config.get("settings").cloned(),
                        config: definition,
                        decoded: Arc::default(),
                    },
                    store: DriverCell::default(),
                }));
                manager.repository(Arc::new(store), config)
            })?;
        }
        for (name, store) in self.stores {
            manager.define_store(name, store);
        }
        Ok(())
    }
}

struct Backend {
    owner: Weak<Container>,
    factory: Factory,
    definition: StoreDefinition,
    store: DriverCell<Arc<dyn Store>>,
}

tokio::task_local! {
    static RESOLVING: Vec<(Weak<Container>, String)>;
}

impl Backend {
    async fn resolve(&self) -> CacheResult<&Arc<dyn Store>> {
        if let Some(store) = self.store.get() {
            return Ok(store);
        }
        // 保留直接递归时的缓存专用错误。
        let mut path = RESOLVING.try_with(Clone::clone).unwrap_or_default();
        if path
            .iter()
            .any(|(app, name)| app.ptr_eq(&self.owner) && name == self.definition.name())
        {
            return Err(CacheError::StoreResolutionCycle);
        }
        path.push((self.owner.clone(), self.definition.name.clone()));
        let container = self
            .owner
            .upgrade()
            .ok_or(CacheError::InvalidConfiguration)?;
        let app = container.clone();
        let factory = self.factory.clone();
        let definition = self.definition.clone();
        self.store
            .resolve(
                &container,
                || format!("缓存存储 {}", self.definition.name()),
                move || RESOLVING.scope(path, async move { factory(app, definition).await }),
            )
            .await
            .map_err(super::backend)
    }
}

struct LazyStore(Arc<Backend>);

macro_rules! forward {
    ($method:ident($($arg:ident: $ty:ty),* $(,)?) -> $result:ty) => {
        fn $method<'a>(&'a self, $($arg: $ty),*) -> CacheFuture<'a, CacheResult<$result>> {
            Box::pin(async move { self.0.resolve().await?.$method($($arg),*).await })
        }
    };
}

impl Store for LazyStore {
    forward!(get(key: &'a str) -> Option<Value>);
    forward!(many(keys: &'a [&'a str]) -> Vec<Option<Value>>);
    forward!(write_millis(key: &'a str, value: &'a Value, millis: NonZeroU64, add: bool) -> bool);
    forward!(put_many_millis(values: &'a [(String, Value)], millis: NonZeroU64) -> bool);
    forward!(put(key: &'a str, value: &'a Value, seconds: NonZeroU64) -> bool);
    forward!(put_if_present(key: &'a str, value: &'a Value, seconds: NonZeroU64) -> bool);
    forward!(put_many(values: &'a [(String, Value)], seconds: NonZeroU64) -> bool);
    forward!(add(key: &'a str, value: &'a Value, seconds: Option<NonZeroU64>) -> bool);
    forward!(compare_and_set(key: &'a str, expected: Option<&'a Value>, value: &'a Value) -> bool);
    forward!(
        replace_pair(
            entries: &'a [(String, Value); 2],
            expected: [&'a Value; 2],
            ttl: Option<NonZeroU64>,
        ) -> Option<bool>
    );
    forward!(
        compare_and_swap(
            key: &'a str,
            expected: Option<&'a Value>,
            value: &'a Value,
            ttl: Duration,
        ) -> bool
    );
    forward!(pull(key: &'a str) -> Option<Value>);
    forward!(forever(key: &'a str, value: &'a Value) -> bool);
    forward!(touch_millis(key: &'a str, millis: NonZeroU64) -> bool);
    forward!(touch(key: &'a str, seconds: NonZeroU64) -> bool);
    forward!(forget(key: &'a str) -> bool);
    forward!(
        adjust_counter(key: &'a str, amount: i64, create_ms: Option<NonZeroU64>) -> Option<i64>
    );
    forward!(increment(key: &'a str, amount: i64) -> i64);
    forward!(decrement(key: &'a str, amount: i64) -> i64);
    forward!(prune() -> bool);
    forward!(flush() -> bool);
    forward!(flush_stale_tags() -> ());

    fn get_prefix(&self) -> std::borrow::Cow<'_, str> {
        self.0.definition.prefix.as_ref().into()
    }

    fn lock_provider(&self) -> Option<&dyn LockProvider> {
        Some(self)
    }

    fn lock_flusher(&self) -> Option<&dyn CanFlushLocks> {
        Some(self)
    }

    fn prepare_tags(&self) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async move { self.0.resolve().await?.prepare_tags().await })
    }

    fn supports_tags(&self) -> bool {
        self.0
            .store
            .get()
            .is_some_and(|store| store.supports_tags())
    }

    fn tags(self: Arc<Self>, names: &[&str]) -> CacheResult<super::TaggedCache> {
        self.0
            .store
            .get()
            .ok_or(CacheError::TagsUnsupported)?
            .clone()
            .tags(names)
    }
}

impl CanFlushLocks for LazyStore {
    fn has_separate_lock_store(&self) -> bool {
        self.0
            .store
            .get()
            .and_then(|store| store.lock_flusher())
            .is_some_and(CanFlushLocks::has_separate_lock_store)
    }

    fn flush_locks(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.0
                .resolve()
                .await?
                .lock_flusher()
                .ok_or(CacheError::LockFlushUnsupported)?
                .flush_locks()
                .await
        })
    }
}

impl LockProvider for LazyStore {
    fn lock(
        &self,
        name: &str,
        lease: Option<Duration>,
        owner: Option<&str>,
    ) -> CacheResult<Box<dyn Lock>> {
        Ok(Box::new(LazyLock {
            backend: self.0.clone(),
            name: name.to_owned(),
            owner: owner.map(str::to_owned).unwrap_or_else(super::owner_token),
            lease,
            restoring: false,
            retry_interval: None,
            inner: None,
        }))
    }

    fn restore_lock(&self, name: &str, owner: &str) -> CacheResult<Box<dyn Lock>> {
        Ok(Box::new(LazyLock {
            backend: self.0.clone(),
            name: name.to_owned(),
            owner: owner.to_owned(),
            lease: None,
            restoring: true,
            retry_interval: None,
            inner: None,
        }))
    }
}

struct LazyLock {
    backend: Arc<Backend>,
    name: String,
    owner: String,
    lease: Option<Duration>,
    restoring: bool,
    retry_interval: Option<Duration>,
    inner: Option<Box<dyn Lock>>,
}

impl LazyLock {
    async fn resolve(&mut self) -> CacheResult<&mut Box<dyn Lock>> {
        if self.inner.is_none() {
            let provider = self
                .backend
                .resolve()
                .await?
                .lock_provider()
                .ok_or(CacheError::LocksUnsupported)?;
            self.inner = Some(if self.restoring {
                provider.restore_lock(&self.name, &self.owner)?
            } else {
                provider.lock(&self.name, self.lease, Some(&self.owner))?
            });
        }
        Ok(self.inner.as_mut().expect("已创建缓存锁"))
    }
}

macro_rules! lock_operation {
    ($method:ident($($arg:ident: $ty:ty),* $(,)?) -> $result:ty) => {
        fn $method(&mut self, $($arg: $ty),*) -> CacheFuture<'_, CacheResult<$result>> {
            Box::pin(async move { self.resolve().await?.$method($($arg),*).await })
        }
    };
}

impl Lock for LazyLock {
    lock_operation!(get() -> bool);
    lock_operation!(acquire_exclusive() -> bool);
    fn block(&mut self, wait: Duration) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async move {
            let interval = self.retry_interval;
            let lock = self.resolve().await?;
            if let Some(interval) = interval {
                if let Some(delay) = lock.retry_interval_mut() {
                    *delay = interval;
                } else {
                    return super::lock::block_lock(lock.as_mut(), wait, interval).await;
                }
            }
            lock.block(wait).await
        })
    }
    lock_operation!(release() -> bool);
    lock_operation!(refresh(lease: Option<Duration>) -> bool);
    lock_operation!(force_release() -> ());
    lock_operation!(current_owner() -> Option<String>);
    lock_operation!(is_locked() -> bool);

    fn owner(&self) -> &str {
        &self.owner
    }

    fn retry_interval_mut(&mut self) -> Option<&mut Duration> {
        Some(
            self.retry_interval
                .get_or_insert(super::lock::DEFAULT_RETRY_INTERVAL),
        )
    }
}
