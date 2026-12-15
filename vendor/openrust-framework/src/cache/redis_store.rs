use std::{error::Error as _, num::NonZeroU64, sync::Arc, time::Duration};

use crate::{
    contracts::cache::{CanFlushLocks, Lock, LockProvider, Store},
    redis::connections::Connection,
};

use super::{
    CacheError, CacheFuture, CacheResult, RedisLock, TaggedCache, Value, backend,
    redis_tag_set::RedisTagSet,
};

const NUMERIC_COUNTER: &str = concat!(
    include_str!("scripts/redis_counter.lua"),
    "\nreturn integer_counter(KEYS[1], ARGV[1], ARGV[2])\n",
);

/// Cache storage for the Redis driver.
pub struct RedisStore {
    pub(super) data: Arc<Connection>,
    locks: Arc<Connection>,
    prefix: String,
}

impl RedisStore {
    pub fn new(data: Arc<Connection>, locks: Arc<Connection>, prefix: String) -> Self {
        Self {
            data,
            locks,
            prefix,
        }
    }

    pub(super) fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    async fn read(&self, key: &str, command: &str) -> CacheResult<Option<Value>> {
        let bytes: Option<Vec<u8>> = self
            .data
            .query(::redis::cmd(command).arg(self.data.key(&self.key(key))))
            .await
            .map_err(backend)?;
        bytes.as_deref().map(decode).transpose()
    }

    async fn write(
        &self,
        key: &str,
        value: &Value,
        ttl: Option<NonZeroU64>,
        condition: Option<&str>,
    ) -> CacheResult<bool> {
        self.write_unit(key, value, ttl, condition, "EX").await
    }

    fn batch<'a>(
        &'a self,
        values: &'a [(String, Value)],
        amount: NonZeroU64,
        unit: &'static str,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            if values.is_empty() {
                return Ok(true);
            }
            if self.data.is_cluster() {
                for (key, value) in values {
                    if !self
                        .write_unit(key, value, Some(amount), None, unit)
                        .await?
                    {
                        return Ok(false);
                    }
                }
                return Ok(true);
            }
            let mut pipeline = ::redis::pipe();
            pipeline.atomic();
            for (key, value) in values {
                pipeline
                    .cmd("SET")
                    .arg(self.data.key(&self.key(key)))
                    .arg(encode(value)?)
                    .arg(unit)
                    .arg(amount.get())
                    .ignore();
            }
            self.data.pipeline(&pipeline).await.map_err(backend)?;
            Ok(true)
        })
    }

    async fn write_unit(
        &self,
        key: &str,
        value: &Value,
        ttl: Option<NonZeroU64>,
        condition: Option<&str>,
        unit: &str,
    ) -> CacheResult<bool> {
        let mut command = ::redis::cmd("SET");
        command
            .arg(self.data.key(&self.key(key)))
            .arg(encode(value)?);
        if let Some(ttl) = ttl {
            command.arg(unit).arg(ttl.get());
        }
        if let Some(condition) = condition {
            command.arg(condition);
        }
        let result: Option<String> = self.data.query(&command).await.map_err(backend)?;
        Ok(result.is_some())
    }

    async fn counter(&self, key: &str, command: &str, amount: i64) -> CacheResult<i64> {
        let key = self.data.key(&self.key(key));
        let result = self
            .data
            .query(::redis::cmd(command).arg(&key).arg(amount))
            .await;
        match result {
            Err(error)
                if error
                    .source()
                    .and_then(|cause| cause.downcast_ref::<::redis::RedisError>())
                    .and_then(::redis::RedisError::detail)
                    == Some("value is not an integer or out of range") =>
            {
                let value: String = self
                    .data
                    .query(
                        ::redis::cmd("EVAL")
                            .arg(NUMERIC_COUNTER)
                            .arg(1)
                            .arg(key)
                            .arg(command)
                            .arg(amount),
                    )
                    .await
                    .map_err(backend)?;
                value.parse().map_err(|_| CacheError::InvalidValue)
            }
            result => result.map_err(backend),
        }
    }
}

impl Store for RedisStore {
    fn tags(self: Arc<Self>, names: &[&str]) -> CacheResult<TaggedCache> {
        Ok(TaggedCache::redis(self, names))
    }

    fn flush_stale_tags(&self) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async move { RedisTagSet::new(self, &[]).prune().await })
    }

    fn supports_tags(&self) -> bool {
        true
    }

    fn get<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(self.read(key, "GET"))
    }

    fn many<'a>(&'a self, keys: &'a [&'a str]) -> CacheFuture<'a, CacheResult<Vec<Option<Value>>>> {
        Box::pin(async move {
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let mut command = ::redis::cmd("MGET");
            for key in keys {
                command.arg(self.data.key(&self.key(key)));
            }
            let result: Result<Vec<Option<Vec<u8>>>, _> = self.data.query(&command).await;
            let bytes = match result {
                Err(error) if self.data.is_cluster() && error.is_cluster_redirect() => {
                    let mut values = Vec::with_capacity(keys.len());
                    for key in keys {
                        values.push(self.read(key, "GET").await?);
                    }
                    return Ok(values);
                }
                result => result.map_err(backend)?,
            };
            bytes
                .iter()
                .map(|bytes| bytes.as_deref().map(decode).transpose())
                .collect()
        })
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, Some(seconds), None))
    }

    fn put_if_present<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, Some(seconds), Some("XX")))
    }

    fn put_many<'a>(
        &'a self,
        values: &'a [(String, Value)],
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        self.batch(values, seconds, "EX")
    }

    fn put_many_millis<'a>(
        &'a self,
        values: &'a [(String, Value)],
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        self.batch(values, millis, "PX")
    }

    fn write_millis<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        millis: NonZeroU64,
        add: bool,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write_unit(key, value, Some(millis), add.then_some("NX"), "PX"))
    }

    fn add<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, seconds, Some("NX")))
    }

    fn compare_and_set<'a>(
        &'a self,
        key: &'a str,
        expected: Option<&'a Value>,
        value: &'a Value,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            let Some(expected) = expected else {
                return self.write(key, value, None, Some("NX")).await;
            };
            const SCRIPT: &str = "
                if redis.call('GET', KEYS[1]) ~= ARGV[1] then return 0 end
                redis.call('SET', KEYS[1], ARGV[2])
                return 1";
            self.data
                .query(
                    ::redis::cmd("EVAL")
                        .arg(SCRIPT)
                        .arg(1)
                        .arg(self.data.key(&self.key(key)))
                        .arg(encode(expected)?)
                        .arg(encode(value)?),
                )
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
            if self.data.is_cluster() {
                return Ok(None);
            }
            const SCRIPT: &str = "
                if redis.call('GET', KEYS[1]) ~= ARGV[1] or
                   redis.call('GET', KEYS[2]) ~= ARGV[2] then return 0 end
                if ARGV[5] == '0' then
                    redis.call('DEL', KEYS[1], KEYS[2])
                else
                    redis.call('SET', KEYS[1], ARGV[3], 'PX', ARGV[5])
                    redis.call('SET', KEYS[2], ARGV[4], 'PX', ARGV[5])
                end
                return 1";
            let millis = i64::try_from(ttl.map_or(0, NonZeroU64::get))
                .map_err(|_| CacheError::InvalidValue)?;
            let replaced: bool = self
                .data
                .query(
                    ::redis::cmd("EVAL")
                        .arg(SCRIPT)
                        .arg(2)
                        .arg(self.data.key(&self.key(&entries[0].0)))
                        .arg(self.data.key(&self.key(&entries[1].0)))
                        .arg(encode(expected[0])?)
                        .arg(encode(expected[1])?)
                        .arg(encode(&entries[0].1)?)
                        .arg(encode(&entries[1].1)?)
                        .arg(millis),
                )
                .await
                .map_err(backend)?;
            Ok(Some(replaced))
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
            const SCRIPT: &str = "
                local current = redis.call('GET', KEYS[1])
                if ARGV[1] == '0' then
                    if current then return 0 end
                elseif current ~= ARGV[2] then return 0 end
                if ARGV[4] == '0' then
                    redis.call('DEL', KEYS[1])
                else
                    redis.call('SET', KEYS[1], ARGV[3], 'PX', ARGV[4])
                end
                return 1";
            let millis = i64::try_from(ttl.as_nanos().div_ceil(1_000_000))
                .map_err(|_| CacheError::InvalidValue)?;
            self.data
                .query(
                    ::redis::cmd("EVAL")
                        .arg(SCRIPT)
                        .arg(1)
                        .arg(self.data.key(&self.key(key)))
                        .arg(u8::from(expected.is_some()))
                        .arg(expected.map(encode).transpose()?.unwrap_or_default())
                        .arg(encode(value)?)
                        .arg(millis),
                )
                .await
                .map_err(backend)
        })
    }

    fn pull<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>> {
        Box::pin(self.read(key, "GETDEL"))
    }

    fn forever<'a>(&'a self, key: &'a str, value: &'a Value) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(self.write(key, value, None, None))
    }

    fn touch_millis<'a>(
        &'a self,
        key: &'a str,
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.data
                .query(
                    ::redis::cmd("PEXPIRE")
                        .arg(self.data.key(&self.key(key)))
                        .arg(millis.get()),
                )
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
            self.data
                .query(
                    ::redis::cmd("EXPIRE")
                        .arg(self.data.key(&self.key(key)))
                        .arg(seconds.get()),
                )
                .await
                .map_err(backend)
        })
    }

    fn forget<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            self.data
                .query(::redis::cmd("DEL").arg(self.data.key(&self.key(key))))
                .await
                .map_err(backend)
        })
    }

    fn adjust_counter<'a>(
        &'a self,
        key: &'a str,
        amount: i64,
        create_ms: Option<std::num::NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<i64>>> {
        Box::pin(async move {
            // 使用字符串返回结果，避免 Lua 数值丢失 64 位整数精度。
            let value: Option<String> = self
                .data
                .query(
                    ::redis::cmd("EVAL")
                        .arg(
                            "if redis.call('EXISTS',KEYS[1]) == 0 then
                            if ARGV[2] == '0' then return false end
                            redis.call('SET',KEYS[1],ARGV[1],'PX',ARGV[2])
                          else
                            redis.call('INCRBY',KEYS[1],ARGV[1])
                          end
                          return redis.call('GET',KEYS[1])",
                        )
                        .arg(1)
                        .arg(self.data.key(&self.key(key)))
                        .arg(amount)
                        .arg(create_ms.map_or(0, std::num::NonZeroU64::get)),
                )
                .await
                .map_err(backend)?;
            value
                .map(|n| n.parse().map_err(|_| CacheError::InvalidValue))
                .transpose()
        })
    }

    fn increment<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        Box::pin(self.counter(key, "INCRBY", amount))
    }

    fn decrement<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>> {
        Box::pin(self.counter(key, "DECRBY", amount))
    }

    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            self.data
                .query::<()>(&::redis::cmd("FLUSHDB"))
                .await
                .map_err(backend)?;
            Ok(true)
        })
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

impl CanFlushLocks for RedisStore {
    fn has_separate_lock_store(&self) -> bool {
        if Arc::ptr_eq(&self.data, &self.locks) {
            return false;
        }
        match (
            self.data.standalone_location(),
            self.locks.standalone_location(),
        ) {
            (Some(data), Some(locks)) => data != locks,
            _ => true,
        }
    }

    fn flush_locks(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async move {
            if !self.has_separate_lock_store() {
                return Err(CacheError::LockStoreNotSeparate);
            }
            if self.data.is_cluster() || self.locks.is_cluster() {
                // Node IDs identify the same physical cluster across seed aliases and promotions.
                let (data, locks) =
                    tokio::try_join!(self.data.cluster_members(), self.locks.cluster_members())
                        .map_err(backend)?;
                if !data.is_disjoint(&locks) {
                    return Err(CacheError::LockStoreNotSeparate);
                }
            } else if self.data.standalone_location().map(|(index, _)| index)
                == self.locks.standalone_location().map(|(index, _)| index)
            {
                // Different connection addresses can lead to the same Redis database.
                let (data, locks) = tokio::try_join!(self.data.server_id(), self.locks.server_id())
                    .map_err(backend)?;
                if data == locks {
                    return Err(CacheError::LockStoreNotSeparate);
                }
            }
            self.locks
                .query::<()>(&::redis::cmd("FLUSHDB"))
                .await
                .map_err(backend)?;
            Ok(true)
        })
    }
}

impl LockProvider for RedisStore {
    fn lock(
        &self,
        name: &str,
        lease: Option<Duration>,
        owner: Option<&str>,
    ) -> CacheResult<Box<dyn Lock>> {
        Ok(Box::new(RedisLock::new(
            self.locks.clone(),
            self.locks.key(&self.key(name)),
            lease,
            owner,
        )?))
    }

    fn restore_lock(&self, name: &str, owner: &str) -> CacheResult<Box<dyn Lock>> {
        self.lock(name, None, Some(owner))
    }
}

pub(super) fn encode(value: &Value) -> CacheResult<Vec<u8>> {
    if let Some(integer) = value.as_i64() {
        return Ok(match value.as_str() {
            Some(text) => format!("n{integer}:{text}").into_bytes(),
            None => integer.to_string().into_bytes(),
        });
    }
    let mut bytes = vec![b'j'];
    serde_json::to_writer(&mut bytes, value).map_err(backend)?;
    Ok(bytes)
}

pub(super) fn decode(bytes: &[u8]) -> CacheResult<Value> {
    if let Some(payload) = bytes.strip_prefix(b"n") {
        let (integer, text) = std::str::from_utf8(payload)
            .ok()
            .and_then(|entry| entry.split_once(':'))
            .ok_or(CacheError::InvalidValue)?;
        let integer = integer
            .parse::<i64>()
            .map_err(|_| CacheError::InvalidValue)?;
        let result = Value::from(text);
        return (result.as_i64() == Some(integer))
            .then_some(result)
            .ok_or(CacheError::InvalidValue);
    }
    if let Some(payload) = bytes.strip_prefix(b"j") {
        return serde_json::from_slice(payload).map_err(backend);
    }
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .map(Value::from)
        .ok_or(CacheError::InvalidValue)
}
