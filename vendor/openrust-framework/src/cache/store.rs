use std::{num::NonZeroU64, time::Duration};

use crate::contracts::cache::{CanFlushLocks, Lock as LockContract, LockProvider, Store};

use super::{
    CacheError, CacheFuture, CacheResult, Lock, Value,
    engine::{Change, Engine, FOREVER, Record, expires},
};

pub(super) struct StoreCore {
    pub(super) data: Engine,
    pub(super) locks: Option<Engine>,
    pub(super) pruner: Option<std::sync::Arc<super::database_store::Pruner>>,
    prefix: String,
    database: bool,
    separate_locks: bool,
}

impl StoreCore {
    pub(super) fn new(
        data: Engine,
        locks: Engine,
        prefix: String,
        database: bool,
        separate_locks: bool,
    ) -> Self {
        Self {
            data,
            locks: Some(locks),
            pruner: None,
            prefix,
            database,
            separate_locks,
        }
    }

    pub(super) fn without_locks(data: Engine) -> Self {
        Self {
            data,
            locks: None,
            pruner: None,
            prefix: String::new(),
            database: false,
            separate_locks: false,
        }
    }

    async fn write(
        &self,
        key: &str,
        value: &Value,
        ttl: Option<Duration>,
        add: bool,
    ) -> CacheResult<bool> {
        if let Some(pruner) = &self.pruner {
            pruner.schedule();
        }
        let value = value.clone();
        self.data
            .change(self.key(key), move |entry| {
                if add && entry.is_some_and(|entry| ttl.is_some() || !entry.value.is_null()) {
                    return Ok((Change::Keep, false));
                }
                let expires = expires(ttl)?;
                Ok((
                    Change::Write(Record {
                        value: value.clone(),
                        expires,
                    }),
                    true,
                ))
            })
            .await
    }

    pub(super) fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }
}

impl Store for StoreCore {
    fn get<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(async move {
            Ok(self
                .data
                .read(self.key(key))
                .await?
                .map(|entry| entry.value))
        })
    }

    fn many<'a>(&'a self, keys: &'a [&'a str]) -> CacheFuture<'a, CacheResult<Vec<Option<Value>>>> {
        Box::pin(async move {
            let mut values = Vec::with_capacity(keys.len());
            for key in keys {
                values.push(self.get(key).await?);
            }
            Ok(values)
        })
    }

    fn write_millis<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        millis: NonZeroU64,
        add: bool,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, Some(Duration::from_millis(millis.get())), add))
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, Some(Duration::from_secs(seconds.get())), false))
    }

    fn put_many<'a>(
        &'a self,
        values: &'a [(String, Value)],
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            for (key, value) in values {
                self.put(key, value, seconds).await?;
            }
            Ok(true)
        })
    }

    fn add<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(
            key,
            value,
            seconds.map(|s| Duration::from_secs(s.get())),
            true,
        ))
    }

    fn forever<'a>(&'a self, key: &'a str, value: &'a Value) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, None, false))
    }

    fn touch_millis<'a>(
        &'a self,
        key: &'a str,
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        let session = matches!(self.data, Engine::Session(_));
        Box::pin(self.data.change(self.key(key), move |entry| {
            let Some(mut entry) = entry.filter(|entry| !session || !entry.value.is_null()) else {
                return Ok((Change::Keep, false));
            };
            entry.expires = expires(Some(Duration::from_millis(millis.get())))?;
            Ok((Change::Write(entry), true))
        }))
    }

    fn touch<'a>(
        &'a self,
        key: &'a str,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        let session = matches!(self.data, Engine::Session(_));
        Box::pin(self.data.change(self.key(key), move |entry| {
            let Some(mut entry) = entry.filter(|entry| !session || !entry.value.is_null()) else {
                return Ok((Change::Keep, false));
            };
            entry.expires = expires(Some(Duration::from_secs(seconds.get())))?;
            Ok((Change::Write(entry), true))
        }))
    }

    fn compare_and_set<'a>(
        &'a self,
        key: &'a str,
        expected: Option<&'a Value>,
        value: &'a Value,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        let key = self.key(key);
        let expected = expected.cloned();
        let value = value.clone();
        let update = move |entry: Option<Record>| {
            if entry.as_ref().map(|entry| &entry.value) != expected.as_ref() {
                return Ok((Change::Keep, false));
            }
            Ok((
                Change::Write(Record {
                    value: value.clone(),
                    expires: FOREVER,
                }),
                true,
            ))
        };
        Box::pin(async move {
            match &self.data {
                Engine::File(store) => {
                    let store = std::sync::Arc::clone(store);
                    tokio::task::spawn_blocking(super::engine::with_file_clock(move || {
                        store.change_with_sync(&key, true, update)
                    }))
                    .await
                    .map_err(super::backend)?
                }
                Engine::Database(_) => self.data.change(key, update).await,
                Engine::Array(_) | Engine::Session(_) => Err(CacheError::AtomicUpdateUnsupported),
            }
        })
    }

    fn compare_and_swap<'a>(
        &'a self,
        key: &'a str,
        expected: Option<&'a Value>,
        value: &'a Value,
        ttl: Duration,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        let expected = expected.cloned();
        let value = value.clone();
        Box::pin(self.data.change(self.key(key), move |entry| {
            if entry.as_ref().map(|entry| &entry.value) != expected.as_ref() {
                return Ok((Change::Keep, false));
            }
            if ttl.is_zero() {
                return Ok((Change::Remove, true));
            }
            let millis = u64::try_from(ttl.as_nanos().div_ceil(1_000_000))
                .map_err(|_| CacheError::InvalidValue)?;
            Ok((
                Change::Write(Record {
                    value: value.clone(),
                    expires: expires(Some(Duration::from_millis(millis)))?,
                }),
                true,
            ))
        }))
    }

    fn pull<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(self.data.change(self.key(key), |entry| {
            Ok((Change::Remove, entry.map(|entry| entry.value)))
        }))
    }

    fn forget<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            if let Engine::Session(store) = &self.data {
                return store.forget(key);
            }
            Ok(self.pull(key).await?.is_some())
        })
    }

    fn adjust_counter<'a>(
        &'a self,
        key: &'a str,
        amount: i64,
        create_ms: Option<std::num::NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<i64>>> {
        Box::pin(self.data.change(self.key(key), move |entry| {
            let (value, expires) = match entry {
                Some(entry) => {
                    let Value::Json(number) = entry.value else {
                        return Err(CacheError::InvalidValue);
                    };
                    let value = number
                        .as_i64()
                        .and_then(|n| n.checked_add(amount))
                        .ok_or(CacheError::InvalidValue)?;
                    (value, entry.expires)
                }
                None => {
                    let Some(ttl) = create_ms else {
                        return Ok((Change::Keep, None));
                    };
                    (amount, expires(Some(Duration::from_millis(ttl.get())))?)
                }
            };
            Ok((
                Change::Write(Record {
                    value: value.into(),
                    expires,
                }),
                Some(value),
            ))
        }))
    }

    fn increment<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        let database = self.database;
        Box::pin(self.data.change(self.key(key), move |entry| {
            let (current, expires) = match entry {
                Some(entry) if !entry.value.is_null() => (
                    entry.value.as_i64().ok_or(CacheError::InvalidValue)?,
                    entry.expires,
                ),
                _ if database => return Err(CacheError::MissingCounter),
                _ => (0, FOREVER),
            };
            let value = current
                .checked_add(amount)
                .ok_or(CacheError::InvalidValue)?;
            Ok((
                Change::Write(Record {
                    value: value.into(),
                    expires,
                }),
                value,
            ))
        }))
    }

    fn decrement<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        Box::pin(async move {
            self.increment(key, amount.checked_neg().ok_or(CacheError::InvalidValue)?)
                .await
        })
    }

    fn prune(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            let cutoff = super::engine::now()?;
            let mut supported = self.data.prune(cutoff).await?;
            if let Some(locks) = &self.locks {
                supported |= locks.prune(cutoff).await?;
            }
            Ok(supported)
        })
    }

    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move { self.data.flush().await.map(|()| true) })
    }

    fn get_prefix(&self) -> std::borrow::Cow<'_, str> {
        self.prefix.as_str().into()
    }

    fn lock_flusher(&self) -> Option<&dyn CanFlushLocks> {
        self.locks.as_ref().map(|_| self as &dyn CanFlushLocks)
    }

    fn lock_provider(&self) -> Option<&dyn LockProvider> {
        self.locks.as_ref().map(|_| self as &dyn LockProvider)
    }
}

impl CanFlushLocks for StoreCore {
    fn has_separate_lock_store(&self) -> bool {
        self.separate_locks
    }

    fn flush_locks(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            if !self.has_separate_lock_store() {
                return Err(CacheError::LockStoreNotSeparate);
            }
            self.locks
                .as_ref()
                .ok_or(CacheError::LockFlushUnsupported)?
                .flush_locks(&self.data)
                .await?;
            Ok(true)
        })
    }
}

impl LockProvider for StoreCore {
    fn lock(
        &self,
        name: &str,
        lease: Option<Duration>,
        owner: Option<&str>,
    ) -> CacheResult<Box<dyn LockContract>> {
        let mut lock = Lock::new(
            self.locks.clone().ok_or(CacheError::LocksUnsupported)?,
            self.key(name),
            lease,
            owner,
            self.database,
        )?;
        lock.pruner = self.pruner.clone();
        Ok(Box::new(lock))
    }

    fn restore_lock(&self, name: &str, owner: &str) -> CacheResult<Box<dyn LockContract>> {
        self.lock(name, None, Some(owner))
    }
}

macro_rules! impl_store {
    ($store:ty $(, $method:item)*) => {
        impl $crate::contracts::cache::Store for $store {
            $($method)*

            fn get<'a>(
                &'a self,
                key: &'a str,
            ) -> $crate::cache::CacheFuture<
                'a,
                $crate::cache::CacheResult<Option<$crate::cache::Value>>,
            > {
                $crate::contracts::cache::Store::get(&self.0, key)
            }

            fn many<'a>(
                &'a self,
                keys: &'a [&'a str],
            ) -> $crate::cache::CacheFuture<
                'a,
                $crate::cache::CacheResult<Vec<Option<$crate::cache::Value>>>,
            > {
                $crate::contracts::cache::Store::many(&self.0, keys)
            }

            fn write_millis<'a>(
                &'a self, key: &'a str, value: &'a $crate::cache::Value,
                millis: std::num::NonZeroU64, add: bool,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::write_millis(&self.0, key, value, millis, add)
            }

            fn put<'a>(
                &'a self,
                key: &'a str,
                value: &'a $crate::cache::Value,
                seconds: std::num::NonZeroU64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::put(&self.0, key, value, seconds)
            }

            fn put_many<'a>(
                &'a self,
                values: &'a [(String, $crate::cache::Value)],
                seconds: std::num::NonZeroU64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::put_many(&self.0, values, seconds)
            }

            fn add<'a>(
                &'a self,
                key: &'a str,
                value: &'a $crate::cache::Value,
                seconds: Option<std::num::NonZeroU64>,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::add(&self.0, key, value, seconds)
            }

            fn compare_and_set<'a>(
                &'a self,
                key: &'a str,
                expected: Option<&'a $crate::cache::Value>,
                value: &'a $crate::cache::Value,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::compare_and_set(&self.0, key, expected, value)
            }

            fn compare_and_swap<'a>(
                &'a self,
                key: &'a str,
                expected: Option<&'a $crate::cache::Value>,
                value: &'a $crate::cache::Value,
                ttl: std::time::Duration,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::compare_and_swap(&self.0, key, expected, value, ttl)
            }

            fn pull<'a>(
                &'a self,
                key: &'a str,
            ) -> $crate::cache::CacheFuture<
                'a,
                $crate::cache::CacheResult<Option<$crate::cache::Value>>,
            > {
                $crate::contracts::cache::Store::pull(&self.0, key)
            }

            fn forever<'a>(
                &'a self,
                key: &'a str,
                value: &'a $crate::cache::Value,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::forever(&self.0, key, value)
            }

            fn touch_millis<'a>(
                &'a self,
                key: &'a str,
                millis: std::num::NonZeroU64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::touch_millis(&self.0, key, millis)
            }

            fn touch<'a>(
                &'a self,
                key: &'a str,
                seconds: std::num::NonZeroU64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::touch(&self.0, key, seconds)
            }

            fn forget<'a>(
                &'a self,
                key: &'a str,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::forget(&self.0, key)
            }

            fn adjust_counter<'a>(
                &'a self,
                key: &'a str,
                amount: i64,
                create_ms: Option<std::num::NonZeroU64>,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<Option<i64>>> {
                $crate::contracts::cache::Store::adjust_counter(&self.0, key, amount, create_ms)
            }

            fn increment<'a>(
                &'a self,
                key: &'a str,
                amount: i64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<i64>> {
                $crate::contracts::cache::Store::increment(&self.0, key, amount)
            }

            fn decrement<'a>(
                &'a self,
                key: &'a str,
                amount: i64,
            ) -> $crate::cache::CacheFuture<'a, $crate::cache::CacheResult<i64>> {
                $crate::contracts::cache::Store::decrement(&self.0, key, amount)
            }

            fn prune(&self) -> $crate::cache::CacheFuture<'_, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::prune(&self.0)
            }

            fn flush(&self) -> $crate::cache::CacheFuture<'_, $crate::cache::CacheResult<bool>> {
                $crate::contracts::cache::Store::flush(&self.0)
            }

            fn get_prefix(&self) -> std::borrow::Cow<'_, str> {
        $crate::contracts::cache::Store::get_prefix(&self.0)
    }

            fn lock_flusher(&self) -> Option<&dyn $crate::contracts::cache::CanFlushLocks> {
                $crate::contracts::cache::Store::lock_flusher(&self.0)
            }

            fn lock_provider(&self) -> Option<&dyn $crate::contracts::cache::LockProvider> {
                $crate::contracts::cache::Store::lock_provider(&self.0)
            }
        }
    };
}

pub(super) use impl_store;
