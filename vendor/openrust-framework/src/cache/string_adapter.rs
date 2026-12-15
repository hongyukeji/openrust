use std::{num::NonZeroU64, sync::Arc, time::Duration};

use super::{CacheError, CacheFuture, CacheResult, ErasedStore, Value, backend};
use crate::contracts::cache::{Lock, LockProvider, Store};

pub(super) struct Adapter {
    pub store: Arc<dyn ErasedStore>,
    pub prefix: Arc<str>,
}

fn encode(value: &Value) -> CacheResult<String> {
    match value {
        Value::Json(value) => serde_json::to_string(value).map_err(backend),
        Value::Bytes(_) => Err(CacheError::InvalidValue),
    }
}

fn decode(value: String) -> Value {
    // 存储读取已成功。保留无法解码的原文，由类型化仓储决定报错或重建，避免触发故障转移。
    match serde_json::from_str(&value) {
        Ok(json) => Value::Json(json),
        Err(_) => Value::Bytes(value.into_bytes()),
    }
}

impl Adapter {
    fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    async fn batch(&self, values: &[(String, Value)], ttl: Duration) -> CacheResult<bool> {
        let encoded = values
            .iter()
            .map(|(key, value)| Ok((self.key(key), encode(value)?)))
            .collect::<CacheResult<Vec<_>>>()?;
        self.store.put_many(encoded, ttl).await.map_err(backend)?;
        Ok(true)
    }
}

impl Store for Adapter {
    fn get<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(async move {
            Ok(self
                .store
                .get(&self.key(key))
                .await
                .map_err(backend)?
                .map(decode))
        })
    }

    fn many<'a>(&'a self, keys: &'a [&'a str]) -> CacheFuture<'a, CacheResult<Vec<Option<Value>>>> {
        Box::pin(async move {
            let names: Vec<_> = keys.iter().map(|key| self.key(key)).collect();
            let values = self.store.many(&names).await.map_err(backend)?;
            if values.len() != names.len() {
                return Err(CacheError::InvalidValue);
            }
            Ok(values.into_iter().map(|value| value.map(decode)).collect())
        })
    }

    fn write_millis<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        millis: NonZeroU64,
        add: bool,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            let ttl = Duration::from_millis(millis.get());
            if add {
                return self
                    .store
                    .add(&self.key(key), encode(value)?, ttl)
                    .await
                    .map_err(backend);
            }
            self.store
                .put(&self.key(key), encode(value)?, ttl)
                .await
                .map_err(backend)?;
            Ok(true)
        })
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .put(
                    &self.key(key),
                    encode(value)?,
                    Duration::from_secs(seconds.get()),
                )
                .await
                .map_err(backend)?;
            Ok(true)
        })
    }

    fn put_many<'a>(
        &'a self,
        values: &'a [(String, Value)],
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.batch(values, Duration::from_secs(seconds.get())))
    }

    fn put_many_millis<'a>(
        &'a self,
        values: &'a [(String, Value)],
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.batch(values, Duration::from_millis(millis.get())))
    }

    fn add<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            let ttl = seconds.map_or(Duration::MAX, |s| Duration::from_secs(s.get()));
            self.store
                .add(&self.key(key), encode(value)?, ttl)
                .await
                .map_err(backend)
        })
    }

    fn replace_pair<'a>(
        &'a self,
        entries: &'a [(String, Value); 2],
        expected: [&'a Value; 2],
        ttl: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<bool>>> {
        Box::pin(async move {
            let change = |index: usize| -> CacheResult<_> {
                let (key, value) = &entries[index];
                Ok((self.key(key), encode(expected[index])?, encode(value)?))
            };
            let ttl = Duration::from_millis(ttl.map_or(0, NonZeroU64::get));
            self.store
                .replace_pair([change(0)?, change(1)?], ttl)
                .await
                .map_err(backend)
        })
    }

    fn compare_and_swap<'a>(
        &'a self,
        key: &'a str,
        expected: Option<&'a Value>,
        value: &'a Value,
        ttl: Duration,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            let current = expected.map(encode).transpose()?;
            self.store
                .compare_and_swap(&self.key(key), current.as_deref(), encode(value)?, ttl)
                .await
                .map_err(backend)
        })
    }

    fn pull<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(async move {
            let value = self.get(key).await?;
            if value.is_some() {
                self.forget(key).await?;
            }
            Ok(value)
        })
    }

    fn forever<'a>(&'a self, key: &'a str, value: &'a Value) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .put(&self.key(key), encode(value)?, Duration::MAX)
                .await
                .map_err(backend)?;
            Ok(true)
        })
    }

    fn touch_millis<'a>(
        &'a self,
        key: &'a str,
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .touch(&self.key(key), Duration::from_millis(millis.get()))
                .await
                .map_err(backend)
        })
    }

    fn touch<'a>(
        &'a self,
        key: &'a str,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .touch(&self.key(key), Duration::from_secs(seconds.get()))
                .await
                .map_err(backend)
        })
    }

    fn forget<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move { self.store.forget(&self.key(key)).await.map_err(backend) })
    }

    fn adjust_counter<'a>(
        &'a self,
        key: &'a str,
        amount: i64,
        create_ms: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<i64>>> {
        Box::pin(async move {
            match create_ms {
                Some(ttl) => self
                    .store
                    .increment_or_add(&self.key(key), amount, Duration::from_millis(ttl.get()))
                    .await
                    .map(Some)
                    .map_err(backend),
                None => self
                    .store
                    .increment(&self.key(key), amount)
                    .await
                    .map_err(backend),
            }
        })
    }

    fn increment<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        Box::pin(async move {
            self.adjust_counter(key, amount, None)
                .await?
                .ok_or(CacheError::MissingCounter)
        })
    }

    fn decrement<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        Box::pin(async move {
            self.increment(key, amount.checked_neg().ok_or(CacheError::InvalidValue)?)
                .await
        })
    }

    fn prune(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move { self.store.prune().await.map_err(backend) })
    }

    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.store.flush().await.map_err(backend)?;
            Ok(true)
        })
    }

    fn get_prefix(&self) -> std::borrow::Cow<'_, str> {
        self.prefix.as_ref().into()
    }
    fn lock_provider(&self) -> Option<&dyn LockProvider> {
        Some(self)
    }
}

struct DriverLock {
    store: Arc<dyn ErasedStore>,
    name: String,
    owner: String,
    lease: Duration,
    interval: Duration,
}

impl LockProvider for Adapter {
    fn lock(
        &self,
        name: &str,
        lease: Option<Duration>,
        owner: Option<&str>,
    ) -> CacheResult<Box<dyn Lock>> {
        Ok(Box::new(DriverLock {
            store: self.store.clone(),
            name: self.key(name),
            owner: owner.map(str::to_owned).unwrap_or_else(super::owner_token),
            lease: lease.unwrap_or(Duration::MAX),
            interval: Duration::from_millis(250),
        }))
    }

    fn restore_lock(&self, name: &str, owner: &str) -> CacheResult<Box<dyn Lock>> {
        self.lock(name, None, Some(owner))
    }
}

impl Lock for DriverLock {
    fn get(&mut self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .acquire_lock(&self.name, &self.owner, self.lease)
                .await
                .map_err(backend)
        })
    }
    fn block(&mut self, wait: Duration) -> CacheFuture<'_, CacheResult<()>> {
        let interval = self.interval;
        Box::pin(super::lock::block_lock(self, wait, interval))
    }
    fn release(&mut self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .release_lock(&self.name, &self.owner)
                .await
                .map_err(backend)
        })
    }
    fn refresh(&mut self, lease: Option<Duration>) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.store
                .refresh_lock(&self.name, &self.owner, lease.unwrap_or(self.lease))
                .await
                .map_err(backend)
        })
    }
    fn force_release(&mut self) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async move {
            self.store
                .force_release_lock(&self.name)
                .await
                .map_err(backend)
        })
    }
    fn current_owner(&mut self) -> CacheFuture<'_, CacheResult<Option<String>>> {
        Box::pin(async move { self.store.lock_owner(&self.name).await.map_err(backend) })
    }
    fn owner(&self) -> &str {
        &self.owner
    }
    fn retry_interval_mut(&mut self) -> Option<&mut Duration> {
        Some(&mut self.interval)
    }
}
