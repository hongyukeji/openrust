use std::{
    cell::RefCell,
    collections::HashSet,
    num::NonZeroU64,
    sync::{Arc, Mutex, Weak},
    time::{Duration, SystemTime},
};

use crate::{
    container::Container,
    contracts::{
        cache::{CanFlushLocks, Lock, LockProvider, Repository as _, Store},
        container::Container as _,
        events::Dispatcher as _,
    },
    events::{Dispatcher, EventContext},
};

use super::{
    CacheError, CacheFuture, CacheManager, CacheResult, Repository, TaggedCache, Value,
    cache_manager::CacheManagerState, events::CacheFailedOver,
};

tokio::task_local! {
    static ACTIVE_FAILOVERS: RefCell<HashSet<usize>>;
}

/// Tries configured stores in order until one completes the operation.
pub struct FailoverStore {
    manager: Weak<CacheManagerState>,
    owner: Weak<Container>,
    stores: Vec<Member>,
    prefix: String,
}

const COOLDOWN: Duration = Duration::from_secs(10);

struct Member {
    name: String,
    repository: Option<Arc<Repository>>,
    retry_at: Mutex<Option<SystemTime>>,
}

impl Member {
    fn skip(&self) -> bool {
        let now = super::engine::system_now();
        let mut retry = self
            .retry_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match *retry {
            None => false,
            Some(at) if now < at => true,
            Some(_) => {
                // 冷却结束后只允许第一个请求探测恢复情况。
                *retry = Some(now.checked_add(COOLDOWN).unwrap_or(now));
                false
            }
        }
    }

    fn failed(&self) -> bool {
        let now = super::engine::system_now();
        self.retry_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(now.checked_add(COOLDOWN).unwrap_or(now))
            .is_none()
    }

    fn recovered(&self) {
        *self
            .retry_at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

fn value_error(error: &CacheError) -> bool {
    // 字符串驱动和扩展可以通过框架错误包装计数器错误。
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(error) = cause {
        if matches!(
            error.downcast_ref::<CacheError>(),
            Some(
                CacheError::MissingCounter
                    | CacheError::InvalidType { .. }
                    | CacheError::InvalidValue
            )
        ) {
            return true;
        }
        cause = error.source();
    }
    false
}

impl FailoverStore {
    pub(super) fn new(
        resolver: &CacheManager,
        manager: Weak<CacheManagerState>,
        owner: Weak<Container>,
        stores: Vec<String>,
        prefix: String,
    ) -> CacheResult<Self> {
        if stores.is_empty() || stores.iter().any(|name| name.is_empty()) {
            return Err(CacheError::InvalidConfiguration);
        }
        Ok(Self {
            manager,
            owner,
            stores: stores
                .into_iter()
                .map(|name| Member {
                    // 和直接取得的仓储一样，已解析成员不跟随同名存储的运行期替换。
                    repository: resolver.driver(Some(&name)).ok(),
                    name,
                    retry_at: Mutex::default(),
                })
                .collect(),
            prefix,
        })
    }

    fn repository(&self, member: &Member) -> CacheResult<Arc<Repository>> {
        if let Some(repository) = &member.repository {
            return Ok(repository.clone());
        }
        // 独立管理器允许部分成员暂时无法解析。重试不缓存强引用，避免循环配置互相持有。
        let state = self
            .manager
            .upgrade()
            .ok_or(CacheError::InvalidConfiguration)?;
        CacheManager::from_state(state).driver(Some(&member.name))
    }

    fn identity(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    fn enter(&self) -> CacheResult<RefCell<HashSet<usize>>> {
        let mut active = ACTIVE_FAILOVERS
            .try_with(|active| active.borrow().clone())
            .unwrap_or_default();
        if !active.insert(self.identity()) {
            return Err(CacheError::FailoverCycle);
        }
        Ok(RefCell::new(active))
    }

    fn attempt<'a, T: Send + 'a>(
        &'a self,
        operation: impl Fn(Arc<Repository>) -> CacheFuture<'a, CacheResult<T>> + Send + 'a,
    ) -> CacheFuture<'a, CacheResult<T>> {
        Box::pin(async move {
            // Each nested attempt receives the path taken by its caller, including across awaits.
            ACTIVE_FAILOVERS
                .scope(self.enter()?, async move {
                    let mut failed = Vec::new();
                    let mut outcome = Err(CacheError::InvalidConfiguration);
                    for (index, member) in self.stores.iter().enumerate() {
                        if index + 1 < self.stores.len() && member.skip() {
                            continue;
                        }
                        outcome = match self.repository(member) {
                            Ok(store) => operation(store).await,
                            Err(error) => Err(error),
                        };
                        if outcome.as_ref().err().is_none_or(value_error) {
                            member.recovered();
                            break;
                        }
                        if let Err(error) = &outcome
                            && member.failed()
                        {
                            tracing::warn!(failed_store = %member.name, %error, "缓存存储发生故障");
                            failed.push(CacheFailedOver {
                                store_name: member.name.clone(),
                                exception: error.to_string(),
                            });
                        }
                    }
                    self.notify(failed).await;
                    outcome
                })
                .await
        })
    }

    async fn notify(&self, events: Vec<CacheFailedOver>) {
        if events.is_empty() {
            return;
        }
        if let Some(dispatcher) = self
            .owner
            .upgrade()
            .and_then(|owner| owner.make::<Dispatcher>().ok())
        {
            for event in events {
                let _ = dispatcher
                    .dispatch(Arc::new(event), &mut EventContext::new())
                    .await;
            }
        }
    }

    fn lock_from(
        &self,
        operation: impl Fn(&dyn LockProvider) -> CacheResult<Box<dyn Lock>>,
    ) -> CacheResult<Box<dyn Lock>> {
        ACTIVE_FAILOVERS.sync_scope(self.enter()?, || {
            // 锁不能切换后端，否则主存储恢复时可能同时出现两个持有者。
            let store = self.repository(&self.stores[0])?;
            let backend = store.get_store();
            operation(
                backend
                    .lock_provider()
                    .ok_or(CacheError::LocksUnsupported)?,
            )
        })
    }
}

macro_rules! forward_operation {
    ($name:ident($($argument:ident: $ty:ty),*) -> $output:ty, $store:ident => $action:expr) => {
        fn $name<'a>(&'a self, $($argument: $ty),*) -> CacheFuture<'a, CacheResult<$output>> {
            self.attempt(move |$store| Box::pin(async move { $action.await }))
        }
    };
}

impl Store for FailoverStore {
    fn tags(self: Arc<Self>, names: &[&str]) -> CacheResult<TaggedCache> {
        Ok(TaggedCache::new(self, names))
    }

    fn supports_tags(&self) -> bool {
        true
    }

    forward_operation!(get(key: &'a str) -> Option<Value>, store => store.get(key));
    forward_operation!(many(keys: &'a [&'a str]) -> Vec<Option<Value>>, store => store.many(keys));
    forward_operation!(write_millis(key: &'a str, value: &'a Value, millis: NonZeroU64, add: bool) -> bool, store => store.write_millis(key, value, millis, add));
    forward_operation!(put_many_millis(values: &'a [(String, Value)], millis: NonZeroU64) -> bool, store => store.put_many_millis(values, millis));
    forward_operation!(put(key: &'a str, value: &'a Value, seconds: NonZeroU64) -> bool, store => store.put_seconds(key, value, Some(seconds)));
    forward_operation!(put_many(values: &'a [(String, Value)], seconds: NonZeroU64) -> bool, store => store.put_many_seconds(values, seconds));
    forward_operation!(add(key: &'a str, value: &'a Value, seconds: Option<NonZeroU64>) -> bool, store => store.get_store().add(key, value, seconds));
    forward_operation!(compare_and_swap(key: &'a str, expected: Option<&'a Value>, value: &'a Value, ttl: std::time::Duration) -> bool, store => store.get_store().compare_and_swap(key, expected, value, ttl));
    forward_operation!(pull(key: &'a str) -> Option<Value>, store => store.pull(key));
    forward_operation!(forever(key: &'a str, value: &'a Value) -> bool, store => store.forever(key, value));
    forward_operation!(touch(key: &'a str, seconds: NonZeroU64) -> bool, store => store.get_store().touch(key, seconds));
    forward_operation!(forget(key: &'a str) -> bool, store => store.forget(key));
    forward_operation!(touch_millis(key: &'a str, millis: std::num::NonZeroU64) -> bool, store => store.get_store().touch_millis(key, millis));
    forward_operation!(adjust_counter(key: &'a str, amount: i64, create_ms: Option<std::num::NonZeroU64>) -> Option<i64>, store => store.get_store().adjust_counter(key, amount, create_ms));
    forward_operation!(increment(key: &'a str, amount: i64) -> i64, store => store.increment(key, amount));
    forward_operation!(decrement(key: &'a str, amount: i64) -> i64, store => store.decrement(key, amount));

    fn prune(&self) -> CacheFuture<'_, CacheResult<bool>> {
        self.attempt(|store| Box::pin(async move { store.prune().await }))
    }

    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>> {
        self.attempt(|store| Box::pin(async move { store.flush().await }))
    }

    fn get_prefix(&self) -> std::borrow::Cow<'_, str> {
        self.prefix.as_str().into()
    }

    fn lock_flusher(&self) -> Option<&dyn CanFlushLocks> {
        Some(self)
    }

    fn lock_provider(&self) -> Option<&dyn LockProvider> {
        Some(self)
    }
}

impl CanFlushLocks for FailoverStore {
    fn has_separate_lock_store(&self) -> bool {
        true
    }

    fn flush_locks(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            ACTIVE_FAILOVERS
                .scope(self.enter()?, async {
                    let store = self.repository(&self.stores[0])?;
                    let backend = store.get_store();
                    let flusher = backend
                        .lock_flusher()
                        .ok_or(CacheError::LockFlushUnsupported)?;
                    flusher.flush_locks().await
                })
                .await
        })
    }
}

impl LockProvider for FailoverStore {
    fn lock(
        &self,
        name: &str,
        lease: Option<Duration>,
        owner: Option<&str>,
    ) -> CacheResult<Box<dyn Lock>> {
        self.lock_from(|locks| locks.lock(name, lease, owner))
    }

    fn restore_lock(&self, name: &str, owner: &str) -> CacheResult<Box<dyn Lock>> {
        self.lock_from(|locks| locks.restore_lock(name, owner))
    }
}
