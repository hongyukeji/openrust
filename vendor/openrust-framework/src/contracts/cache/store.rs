use std::{num::NonZeroU64, sync::Arc};

use crate::cache::{CacheError, CacheFuture, CacheResult, TaggedCache, Value};

use super::{CanFlushLocks, LockProvider};

/// Stores cache values using backend-level operations.
pub trait Store: Send + Sync {
    /// 异步驱动在首次创建标签视图前解析后端。普通驱动无需预热。
    fn prepare_tags(&self) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async { Ok(()) })
    }

    fn tags(self: Arc<Self>, _names: &[&str]) -> CacheResult<TaggedCache> {
        Err(CacheError::TagsUnsupported)
    }

    fn flush_stale_tags(&self) -> CacheFuture<'_, CacheResult<()>> {
        Box::pin(async { Ok(()) })
    }

    fn supports_tags(&self) -> bool {
        false
    }

    fn get<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>>;
    fn many<'a>(&'a self, keys: &'a [&'a str]) -> CacheFuture<'a, CacheResult<Vec<Option<Value>>>>;
    fn write_millis<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        millis: NonZeroU64,
        add: bool,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        let seconds = NonZeroU64::new(millis.get().div_ceil(1000)).unwrap();
        if add {
            self.add(key, value, Some(seconds))
        } else {
            self.put(key, value, seconds)
        }
    }

    fn put_many_millis<'a>(
        &'a self,
        values: &'a [(String, Value)],
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async move {
            let mut result = true;
            for (key, value) in values {
                result &= self.write_millis(key, value, millis, false).await?;
            }
            Ok(result)
        })
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>>;
    /// 仅在缓存项仍存在时原子更新值及有效期。
    fn put_if_present<'a>(
        &'a self,
        _key: &'a str,
        _value: &'a Value,
        _seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async { Err(CacheError::AtomicUpdateUnsupported) })
    }
    fn put_many<'a>(
        &'a self,
        values: &'a [(String, Value)],
        seconds: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>>;
    fn add<'a>(
        &'a self,
        key: &'a str,
        value: &'a Value,
        seconds: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<bool>>;
    /// 原子比较和替换。预期值为 None 时只创建缺失的记录。
    fn compare_and_set<'a>(
        &'a self,
        _key: &'a str,
        _expected: Option<&'a Value>,
        _value: &'a Value,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async { Err(CacheError::AtomicUpdateUnsupported) })
    }
    /// 原子比较并替换值与版本，TTL 单位为毫秒，缺省表示删除。
    /// 返回 None 表示不支持，Some(false) 表示值或版本已改变。
    fn replace_pair<'a>(
        &'a self,
        _entries: &'a [(String, Value); 2],
        _expected: [&'a Value; 2],
        _ttl: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<bool>>> {
        Box::pin(async { Ok(None) })
    }

    /// 比较未过期的值，在同一次原子操作中替换值与有效期。
    fn compare_and_swap<'a>(
        &'a self,
        _key: &'a str,
        _expected: Option<&'a Value>,
        _value: &'a Value,
        _ttl: std::time::Duration,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        Box::pin(async { Err(CacheError::AtomicUpdateUnsupported) })
    }

    fn pull<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>>;
    fn forever<'a>(&'a self, key: &'a str, value: &'a Value) -> CacheFuture<'a, CacheResult<bool>>;
    /// 仅支持整秒的扩展驱动向上取整。
    fn touch_millis<'a>(
        &'a self,
        key: &'a str,
        millis: NonZeroU64,
    ) -> CacheFuture<'a, CacheResult<bool>> {
        self.touch(key, NonZeroU64::new(millis.get().div_ceil(1000)).unwrap())
    }

    fn touch<'a>(&'a self, key: &'a str, seconds: NonZeroU64)
    -> CacheFuture<'a, CacheResult<bool>>;
    fn forget<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<bool>>;
    /// 原子调整整数，只有提供创建时长时才写入缺失键。
    fn adjust_counter<'a>(
        &'a self,
        _key: &'a str,
        _amount: i64,
        _create_ms: Option<std::num::NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<i64>>> {
        Box::pin(async { Err(CacheError::AtomicUpdateUnsupported) })
    }

    fn increment<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>>;
    fn decrement<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>>;
    /// 返回是否支持主动清除过期记录，与本次删除数量无关。
    fn prune(&self) -> CacheFuture<'_, CacheResult<bool>> {
        Box::pin(async { Ok(false) })
    }

    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>>;
    fn get_prefix(&self) -> std::borrow::Cow<'_, str>;
    fn lock_flusher(&self) -> Option<&dyn CanFlushLocks> {
        None
    }
    fn lock_provider(&self) -> Option<&dyn LockProvider>;
}
