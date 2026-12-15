use std::{future::Future, time::Duration};

use uuid::Uuid;

use crate::{
    concurrency::enqueue_named,
    contracts::cache::{LockProvider as _, Repository as _},
};

use super::{CacheError, CacheResult, Repository, Ttl, Value, engine, repository::seconds};

const CREATED_KEY: &str = "illuminate:cache:flexible:created:";
const REFRESH_LOCK: &str = "illuminate:cache:flexible:lock:";

/// Options for the lock and deferred refresh used by `flexible_with`.
#[derive(Debug, Default)]
pub struct FlexibleOptions {
    pub lock_for: Duration,
    pub owner: Option<String>,
    pub always_defer: bool,
}

impl Repository {
    /// Returns fresh or stale cache data. Durations are relative to the last write.
    pub async fn flexible<F>(
        &self,
        key: &str,
        ttl: [impl Into<Ttl>; 2],
        resolve: impl FnOnce() -> F + Send + 'static,
    ) -> CacheResult<Value>
    where
        F: Future<Output = CacheResult<Value>> + Send + 'static,
    {
        self.flexible_with(
            key,
            ttl.map(Into::into),
            resolve,
            FlexibleOptions::default(),
        )
        .await
    }

    /// Schedules a stale refresh during application termination, optionally after failure.
    pub async fn flexible_with<F>(
        &self,
        key: &str,
        [fresh_until, expires_at]: [Ttl; 2],
        resolve: impl FnOnce() -> F + Send + 'static,
        options: FlexibleOptions,
    ) -> CacheResult<Value>
    where
        F: Future<Output = CacheResult<Value>> + Send + 'static,
    {
        let created_key = format!("{CREATED_KEY}{key}");
        let mut entries = self.many(&[key, &created_key]).await?.into_iter();
        let value = entries.next().flatten().filter(|value| !value.is_null());
        let revision = entries.next().flatten();
        let Some((value, (revision, created))) = value.zip(revision.and_then(revision_time)) else {
            let value = resolve().await?;
            self.put_flexible(key.to_owned(), created_key, value.clone(), expires_at)
                .await?;
            return Ok(value);
        };
        let now = engine::now()?;
        if seconds(fresh_until).is_some_and(|ttl| {
            (now.saturating_sub(created).max(0) as u64) < ttl.get().saturating_mul(1000)
        }) {
            return Ok(value);
        }

        let repository = self.clone();
        let name = format!("illuminate:cache:flexible:{key}");
        let key = key.to_owned();
        let FlexibleOptions {
            lock_for,
            owner,
            always_defer,
        } = options;
        let queued = enqueue_named(
            name,
            Box::pin(async move {
                let lock = repository.lock(
                    &format!("{REFRESH_LOCK}{key}"),
                    Some(lock_for),
                    owner.as_deref(),
                )?;
                lock.get_with(|| async {
                    if repository.get(&created_key).await?.as_ref() == Some(&revision) {
                        let value = resolve().await?;
                        repository
                            .put_flexible(key, created_key, value, expires_at)
                            .await?;
                    }
                    Ok::<_, CacheError>(())
                })
                .await?;
                Ok::<_, CacheError>(())
            }),
        );
        // Repository calls outside a framework lifecycle still return stale data.
        if let Ok(callback) = queued
            && always_defer
        {
            let _ = callback.always();
        }
        Ok(value)
    }

    async fn put_flexible(
        &self,
        key: String,
        created_key: String,
        value: Value,
        ttl: Ttl,
    ) -> CacheResult<()> {
        let entries = flexible_entries(key, created_key, value)?;
        self.put_many(&entries, Some(ttl)).await?;
        Ok(())
    }

    async fn put_flexible_millis(
        &self,
        key: String,
        created_key: String,
        value: Value,
        ttl: Option<std::num::NonZeroU64>,
    ) -> CacheResult<()> {
        let entries = flexible_entries(key, created_key, value)?;
        match ttl {
            Some(ms) => self.put_many_millis(&entries, ms).await?,
            None => self.put_many(&entries, Some(Ttl::Seconds(0))).await?,
        };
        Ok(())
    }
}

fn flexible_entries(
    key: String,
    created_key: String,
    value: Value,
) -> CacheResult<[(String, Value); 2]> {
    let time = engine::system_now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| CacheError::InvalidValue)?;
    let timestamp =
        uuid::Timestamp::from_unix(uuid::NoContext, time.as_secs(), time.subsec_nanos());
    let revision = Value::from(Uuid::new_v7(timestamp).to_string().as_str());
    Ok([(key, value), (created_key, revision)])
}

impl super::TypedRepository {
    pub async fn flexible<T, F, Fut>(
        &self,
        key: &str,
        fresh: impl Into<crate::time::ExactDuration>,
        stale: impl Into<crate::time::ExactDuration>,
        callback: F,
    ) -> crate::Result<T>
    where
        T: serde::Serialize + serde::de::DeserializeOwned + Send + 'static,
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = crate::Result<T>> + Send + 'static,
    {
        let fresh = u64::try_from(Duration::from(fresh.into()).as_millis()).unwrap_or(u64::MAX);
        let stale = super::native::millis(stale.into())?;
        let created_key = format!("{CREATED_KEY}{key}");
        let mut entries = self
            .read_view()?
            .many(&[key, &created_key])
            .await?
            .into_iter();
        let value = entries.next().flatten();
        let revision = entries.next().flatten();
        if let (Some(original), Some(revision)) = (value, revision)
            && let Ok(value) = match &original {
                Value::Json(json) => T::deserialize(json),
                Value::Bytes(bytes) => serde_json::from_slice::<T>(bytes),
            }
        {
            let (revision, created) = revision_time(revision).ok_or(CacheError::InvalidValue)?;
            if (engine::now()?.saturating_sub(created).max(0) as u64) < fresh {
                return Ok(value);
            }

            // 后台复查必须绕过请求内的 memo 快照。
            let repository = self.source.clone();
            let writer = self.write_view()?;
            let key = key.to_owned();
            let lease = Duration::from_millis(stale.map_or(0, |ttl| ttl.get()).max(1000));
            let _ = crate::task::background(async move {
                let lock = repository.lock(&format!("{REFRESH_LOCK}{key}"), Some(lease), None)?;
                let Some(mut guard) = super::lock::acquire_scoped(lock, None).await? else {
                    return Ok(());
                };
                let result: crate::Result<()> = guard
                    .track(async {
                        if !unchanged(&repository, &key, &created_key, &original, &revision).await?
                        {
                            return Ok(());
                        }
                        let value = Value::Json(serde_json::to_value(callback().await?)?);
                        let entries = flexible_entries(key, created_key, value)?;
                        let store = writer.get_store();
                        let replace = store.replace_pair(&entries, [&original, &revision], stale);
                        if writer.trace_store("cache.put", replace).await?.is_some() {
                            // 比较失败也是最终结果，不能再走无条件写入。
                            return Ok(());
                        }
                        // 回调可能耗时较长；普通 put 和 forget 不一定改动版本键。
                        if unchanged(
                            &repository,
                            &entries[0].0,
                            &entries[1].0,
                            &original,
                            &revision,
                        )
                        .await?
                        {
                            match stale {
                                Some(ms) => writer.put_many_millis(&entries, ms).await?,
                                None => writer.put_many(&entries, Some(Ttl::Seconds(0))).await?,
                            };
                        }
                        Ok(())
                    })
                    .await;
                let released = guard.release().await;
                result?;
                released?;
                Ok(())
            });
            return Ok(value);
        }

        let value = callback().await?;
        let encoded = Value::Json(serde_json::to_value(&value)?);
        self.write_view()?
            .put_flexible_millis(key.to_owned(), created_key, encoded, stale)
            .await?;
        Ok(value)
    }
}

async fn unchanged(
    repository: &Repository,
    key: &str,
    created_key: &str,
    original: &Value,
    revision: &Value,
) -> CacheResult<bool> {
    let keys = [key, created_key];
    let store = repository.get_store();
    let entries = repository
        .trace_store("cache.get", store.many(&keys))
        .await?;
    Ok(matches!(entries.as_slice(), [Some(value), Some(version)]
        if value == original && version == revision))
}

fn revision_time(revision: Value) -> Option<(Value, i64)> {
    let timestamp = Uuid::parse_str(revision.as_str()?).ok()?.get_timestamp()?;
    let (seconds, nanos) = timestamp.to_unix();
    let millis = seconds
        .checked_mul(1000)?
        .checked_add(u64::from(nanos / 1_000_000))?;
    Some((revision, millis.try_into().ok()?))
}
