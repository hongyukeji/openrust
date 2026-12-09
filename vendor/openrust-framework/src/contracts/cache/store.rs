use std::{num::NonZeroU64, sync::Arc};

use crate::cache::{CacheError, CacheFuture, CacheResult, TaggedCache, Value};

use super::{CanFlushLocks, LockProvider};

/// Stores cache values using backend-level operations.
pub trait Store: Send + Sync {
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
    fn pull<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<Option<Value>>>;
    fn forever<'a>(&'a self, key: &'a str, value: &'a Value) -> CacheFuture<'a, CacheResult<bool>>;
    fn touch<'a>(&'a self, key: &'a str, seconds: NonZeroU64)
    -> CacheFuture<'a, CacheResult<bool>>;
    fn forget<'a>(&'a self, key: &'a str) -> CacheFuture<'a, CacheResult<bool>>;
    fn increment<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>>;
    fn decrement<'a>(&'a self, key: &'a str, amount: i64) -> CacheFuture<'a, CacheResult<i64>>;
    fn flush(&self) -> CacheFuture<'_, CacheResult<bool>>;
    fn get_prefix(&self) -> std::borrow::Cow<'_, str>;
    fn lock_flusher(&self) -> Option<&dyn CanFlushLocks> {
        None
    }
    fn lock_provider(&self) -> Option<&dyn LockProvider>;
}
