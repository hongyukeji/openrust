use std::{future::Future, sync::Arc};

use serde::{Serialize, de::DeserializeOwned};

use super::{Cache, CacheError, CacheManager, Repository, Value};
use crate::{Result, contracts::cache::Repository as _, support::facades::Facade};

/// 与 Facade 共用存储、事件及作用域，按调用方指定的类型解码。
#[derive(Clone)]
pub struct TypedRepository {
    pub(super) memoized: bool,
    pub(super) source: Arc<Repository>,
    pub(super) owner: std::sync::Weak<crate::container::Container>,
}

pub fn manager() -> Result<Arc<CacheManager>> {
    Ok(Cache::get_facade_root()?)
}

pub fn store(name: &str) -> Result<TypedRepository> {
    Ok(manager()?.store(name)?)
}

pub fn memo() -> Result<TypedRepository> {
    Ok(default_store()?.memo())
}

fn default_store() -> Result<TypedRepository> {
    Ok(manager()?.default_store()?)
}

pub(super) fn decode<T: DeserializeOwned>(key: &str, value: Value) -> Result<T> {
    match value {
        Value::Json(value) => serde_json::from_value(value),
        Value::Bytes(bytes) => serde_json::from_slice(&bytes),
    }
    .map_err(|_| {
        CacheError::InvalidType {
            key: key.into(),
            expected: std::any::type_name::<T>(),
        }
        .into()
    })
}

pub(super) fn millis(ttl: crate::time::ExactDuration) -> Result<Option<std::num::NonZeroU64>> {
    let duration = std::time::Duration::from(ttl);
    let value = u64::try_from(duration.as_nanos().div_ceil(1_000_000))
        .map_err(|_| CacheError::InvalidValue)?;
    Ok(std::num::NonZeroU64::new(value))
}

impl TypedRepository {
    pub fn name(&self) -> &str {
        self.source.get_name().unwrap_or_default()
    }

    /// 每次操作时解析当前作用域，句柄本身不持有请求或任务的记忆值。
    #[must_use]
    pub fn memo(&self) -> Self {
        Self {
            memoized: true,
            ..self.clone()
        }
    }

    pub(super) fn read_view(&self) -> Result<Arc<Repository>> {
        if !self.memoized {
            return Ok(self.source.clone());
        }
        self.scoped_view()
    }

    // 普通读不使用记忆值，但写入必须与当前作用域的记忆仓储共享失效保护。
    pub(super) fn write_view(&self) -> Result<Arc<Repository>> {
        self.scoped_view()
    }

    fn scoped_view(&self) -> Result<Arc<Repository>> {
        if let Some(owner) = self
            .owner
            .upgrade()
            .filter(|owner| owner.has_active_scope())
        {
            return Ok(CacheManager::memo_repository(
                self.source.clone(),
                Some(owner),
            )?);
        }
        Ok(self.source.clone())
    }

    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        self.read_view()?
            .get(key)
            .await?
            .map(|value| decode(key, value))
            .transpose()
    }

    pub async fn has(&self, key: &str) -> Result<bool> {
        Ok(self.read_view()?.get(key).await?.is_some())
    }

    pub async fn many<T: DeserializeOwned>(
        &self,
        keys: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Vec<Option<T>>> {
        let keys: Vec<_> = keys
            .into_iter()
            .map(|key| key.as_ref().to_owned())
            .collect();
        let names: Vec<_> = keys.iter().map(String::as_str).collect();
        self.read_view()?
            .many(&names)
            .await?
            .into_iter()
            .zip(names)
            .map(|(value, key)| value.map(|value| decode(key, value)).transpose())
            .collect()
    }

    pub async fn pull<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let value = self.get(key).await?;
        self.forget(key).await?;
        Ok(value)
    }

    pub async fn put(
        &self,
        key: &str,
        value: impl Serialize,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> Result<()> {
        let Some(ttl) = millis(ttl.into())? else {
            self.forget(key).await?;
            return Ok(());
        };
        let value = Value::Json(serde_json::to_value(value)?);
        self.write_view()?
            .write_millis(key, &value, ttl, false)
            .await?;
        Ok(())
    }

    pub async fn put_many<K: AsRef<str>, V: Serialize>(
        &self,
        values: impl IntoIterator<Item = (K, V)>,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> Result<()> {
        let values = values
            .into_iter()
            .map(|(key, value)| {
                Ok((
                    key.as_ref().to_owned(),
                    Value::Json(serde_json::to_value(value)?),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let view = self.write_view()?;
        match millis(ttl.into())? {
            Some(ms) => view.put_many_millis(&values, ms).await?,
            None => view.put_many(&values, Some(super::Ttl::Seconds(0))).await?,
        };
        Ok(())
    }

    pub async fn add(
        &self,
        key: &str,
        value: impl Serialize,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> Result<bool> {
        let Some(ttl) = millis(ttl.into())? else {
            return Ok(false);
        };
        let value = Value::Json(serde_json::to_value(value)?);
        Ok(self
            .write_view()?
            .write_millis(key, &value, ttl, true)
            .await?)
    }

    pub async fn touch(
        &self,
        key: &str,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> Result<bool> {
        let Some(ttl) = millis(ttl.into())? else {
            return self.forget(key).await;
        };
        let view = self.write_view()?;
        let backend = view.get_store();
        Ok(view
            .trace_store("cache.put", backend.touch_millis(key, ttl))
            .await?)
    }

    async fn adjust(
        &self,
        key: &str,
        by: i64,
        create_ms: Option<std::num::NonZeroU64>,
    ) -> Result<Option<i64>> {
        let view = self.write_view()?;
        let backend = view.get_store();
        Ok(view
            .trace_store(
                "cache.increment",
                backend.adjust_counter(key, by, create_ms),
            )
            .await?)
    }

    pub async fn increment(&self, key: &str, by: i64) -> Result<Option<i64>> {
        self.adjust(key, by, None).await
    }

    pub async fn decrement(&self, key: &str, by: i64) -> Result<Option<i64>> {
        self.increment(key, by.checked_neg().ok_or(CacheError::InvalidValue)?)
            .await
    }

    pub async fn increment_or_add(
        &self,
        key: &str,
        by: i64,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> Result<i64> {
        Ok(self
            .adjust(key, by, millis(ttl.into())?)
            .await?
            .unwrap_or(by))
    }

    pub async fn forget(&self, key: &str) -> Result<bool> {
        Ok(self.write_view()?.forget(key).await?)
    }

    pub async fn prune(&self) -> Result<bool> {
        Ok(self.source.prune().await?)
    }

    pub async fn flush(&self) -> Result<()> {
        self.write_view()?.flush().await?;
        Ok(())
    }

    pub async fn remember<T, F, Fut>(
        &self,
        key: &str,
        ttl: impl Into<crate::time::ExactDuration>,
        callback: F,
    ) -> Result<T>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        if let Some(value) = self.read_view()?.get(key).await?
            && let Ok(hit) = decode(key, value)
        {
            return Ok(hit);
        }
        let value = callback().await?;
        self.put(key, &value, ttl).await?;
        Ok(value)
    }
}

pub async fn get<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    default_store()?.get(key).await
}

pub async fn has(key: &str) -> Result<bool> {
    default_store()?.has(key).await
}

pub async fn many<T: DeserializeOwned>(
    keys: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<Vec<Option<T>>> {
    default_store()?.many(keys).await
}

pub async fn pull<T: DeserializeOwned>(key: &str) -> Result<Option<T>> {
    default_store()?.pull(key).await
}

pub async fn put(
    key: &str,
    value: impl Serialize,
    ttl: impl Into<crate::time::ExactDuration>,
) -> Result<()> {
    default_store()?.put(key, value, ttl).await
}

pub async fn put_many<K: AsRef<str>, V: Serialize>(
    values: impl IntoIterator<Item = (K, V)>,
    ttl: impl Into<crate::time::ExactDuration>,
) -> Result<()> {
    default_store()?.put_many(values, ttl).await
}

pub async fn add(
    key: &str,
    value: impl Serialize,
    ttl: impl Into<crate::time::ExactDuration>,
) -> Result<bool> {
    default_store()?.add(key, value, ttl).await
}

pub async fn touch(key: &str, ttl: impl Into<crate::time::ExactDuration>) -> Result<bool> {
    default_store()?.touch(key, ttl).await
}

pub async fn increment(key: &str, by: i64) -> Result<Option<i64>> {
    default_store()?.increment(key, by).await
}

pub async fn decrement(key: &str, by: i64) -> Result<Option<i64>> {
    default_store()?.decrement(key, by).await
}

pub async fn increment_or_add(
    key: &str,
    by: i64,
    ttl: impl Into<crate::time::ExactDuration>,
) -> Result<i64> {
    default_store()?.increment_or_add(key, by, ttl).await
}

pub async fn forget(key: &str) -> Result<bool> {
    default_store()?.forget(key).await
}

pub async fn flush() -> Result<()> {
    default_store()?.flush().await
}

pub async fn flexible<T, F, Fut>(
    key: &str,
    fresh: impl Into<crate::time::ExactDuration>,
    stale: impl Into<crate::time::ExactDuration>,
    callback: F,
) -> Result<T>
where
    T: Serialize + DeserializeOwned + Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<T>> + Send + 'static,
{
    default_store()?.flexible(key, fresh, stale, callback).await
}

pub async fn remember<T, F, Fut>(
    key: &str,
    ttl: impl Into<crate::time::ExactDuration>,
    callback: F,
) -> Result<T>
where
    T: Serialize + DeserializeOwned,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    default_store()?.remember(key, ttl, callback).await
}
