//! 基于 Laravel Rust 7837d40d8，许可证见 ../workflow/LICENSE-UPSTREAM.md。
use super::DiscardStore;
use crate::Result;
use futures_util::future::BoxFuture;
use std::{sync::Arc, time::Duration};

fn locks_unsupported() -> crate::Error {
    crate::fail("该缓存驱动不支持锁")
}

pub trait Store: Send + Sync + 'static {
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>>> + Send;

    fn put(
        &self,
        key: &str,
        value: String,
        ttl: Duration,
    ) -> impl Future<Output = Result<()>> + Send;

    fn add(
        &self,
        key: &str,
        value: String,
        ttl: Duration,
    ) -> impl Future<Output = Result<bool>> + Send;

    fn increment(&self, key: &str, by: i64) -> impl Future<Output = Result<Option<i64>>> + Send;

    fn forget(&self, key: &str) -> impl Future<Output = Result<bool>> + Send;

    fn flush(&self) -> impl Future<Output = Result<()>> + Send;

    fn increment_or_add(
        &self,
        key: &str,
        by: i64,
        ttl: Duration,
    ) -> impl Future<Output = Result<i64>> + Send {
        async move {
            for _ in 0..3 {
                if let Some(value) = self.increment(key, by).await? {
                    return Ok(value);
                }
                if self.add(key, by.to_string(), ttl).await? {
                    return Ok(by);
                }
            }

            Err(crate::fail(format!("缓存键 `{key}` 在递增期间持续变化")))
        }
    }

    /// 原子比较并替换两项（键、预期值、新值）。零时长删除两项。
    /// None 表示不支持，Some(false) 表示预期值不匹配。
    fn replace_pair(
        &self,
        _entries: [(String, String, String); 2],
        _ttl: Duration,
    ) -> impl Future<Output = Result<Option<bool>>> + Send {
        std::future::ready(Ok(None))
    }

    fn compare_and_swap(
        &self,
        key: &str,
        current: Option<&str>,
        new: String,
        ttl: Duration,
    ) -> impl Future<Output = Result<bool>> + Send {
        let _ = (current, new, ttl);
        let key = key.to_owned();

        async move {
            Err(crate::fail(format!(
                "该缓存驱动不支持限流所需的比较交换操作：{key}"
            )))
        }
    }

    fn touch(&self, key: &str, ttl: Duration) -> impl Future<Output = Result<bool>> + Send {
        async move {
            let Some(value) = self.get(key).await? else {
                return Ok(false);
            };
            self.put(key, value, ttl).await?;

            Ok(true)
        }
    }

    fn many(&self, keys: &[String]) -> impl Future<Output = Result<Vec<Option<String>>>> + Send {
        async move {
            let mut values = Vec::with_capacity(keys.len());
            for key in keys {
                values.push(self.get(key).await?);
            }

            Ok(values)
        }
    }

    fn put_many(
        &self,
        values: Vec<(String, String)>,
        ttl: Duration,
    ) -> impl Future<Output = Result<()>> + Send {
        async move {
            for (key, value) in values {
                self.put(&key, value, ttl).await?;
            }

            Ok(())
        }
    }

    fn prune(&self) -> impl Future<Output = Result<bool>> + Send {
        async { Ok(false) }
    }

    fn acquire_lock(
        &self,
        name: &str,
        owner: &str,
        ttl: Duration,
    ) -> impl Future<Output = Result<bool>> + Send {
        let _ = (name, owner, ttl);
        async { Err(locks_unsupported()) }
    }

    fn release_lock(&self, name: &str, owner: &str) -> impl Future<Output = Result<bool>> + Send {
        let _ = (name, owner);
        async { Err(locks_unsupported()) }
    }

    fn force_release_lock(&self, name: &str) -> impl Future<Output = Result<()>> + Send {
        let _ = name;
        async { Err(locks_unsupported()) }
    }

    fn refresh_lock(
        &self,
        name: &str,
        owner: &str,
        ttl: Duration,
    ) -> impl Future<Output = Result<bool>> + Send {
        let _ = (name, owner, ttl);
        async { Err(locks_unsupported()) }
    }

    fn lock_owner(&self, name: &str) -> impl Future<Output = Result<Option<String>>> + Send {
        let _ = name;
        async { Err(locks_unsupported()) }
    }
}

impl<S: Store> Store for Arc<S> {
    async fn get(&self, key: &str) -> Result<Option<String>> {
        self.as_ref().get(key).await
    }

    async fn put(&self, key: &str, value: String, ttl: Duration) -> Result<()> {
        self.as_ref().put(key, value, ttl).await
    }

    async fn add(&self, key: &str, value: String, ttl: Duration) -> Result<bool> {
        self.as_ref().add(key, value, ttl).await
    }

    async fn increment(&self, key: &str, by: i64) -> Result<Option<i64>> {
        self.as_ref().increment(key, by).await
    }

    async fn forget(&self, key: &str) -> Result<bool> {
        self.as_ref().forget(key).await
    }

    async fn flush(&self) -> Result<()> {
        self.as_ref().flush().await
    }

    async fn increment_or_add(&self, key: &str, by: i64, ttl: Duration) -> Result<i64> {
        self.as_ref().increment_or_add(key, by, ttl).await
    }

    async fn replace_pair(
        &self,
        entries: [(String, String, String); 2],
        ttl: Duration,
    ) -> Result<Option<bool>> {
        self.as_ref().replace_pair(entries, ttl).await
    }

    async fn compare_and_swap(
        &self,
        key: &str,
        current: Option<&str>,
        new: String,
        ttl: Duration,
    ) -> Result<bool> {
        self.as_ref().compare_and_swap(key, current, new, ttl).await
    }

    async fn touch(&self, key: &str, ttl: Duration) -> Result<bool> {
        self.as_ref().touch(key, ttl).await
    }

    async fn many(&self, keys: &[String]) -> Result<Vec<Option<String>>> {
        self.as_ref().many(keys).await
    }

    async fn put_many(&self, values: Vec<(String, String)>, ttl: Duration) -> Result<()> {
        self.as_ref().put_many(values, ttl).await
    }

    async fn prune(&self) -> Result<bool> {
        self.as_ref().prune().await
    }

    async fn acquire_lock(&self, name: &str, owner: &str, ttl: Duration) -> Result<bool> {
        self.as_ref().acquire_lock(name, owner, ttl).await
    }

    async fn release_lock(&self, name: &str, owner: &str) -> Result<bool> {
        self.as_ref().release_lock(name, owner).await
    }

    async fn force_release_lock(&self, name: &str) -> Result<()> {
        self.as_ref().force_release_lock(name).await
    }

    async fn refresh_lock(&self, name: &str, owner: &str, ttl: Duration) -> Result<bool> {
        self.as_ref().refresh_lock(name, owner, ttl).await
    }

    async fn lock_owner(&self, name: &str) -> Result<Option<String>> {
        self.as_ref().lock_owner(name).await
    }
}

impl Store for DiscardStore {
    async fn get(&self, _key: &str) -> Result<Option<String>> {
        Ok(None)
    }

    async fn put(&self, _key: &str, _value: String, _ttl: Duration) -> Result<()> {
        Ok(())
    }

    async fn add(&self, _key: &str, _value: String, _ttl: Duration) -> Result<bool> {
        Ok(false)
    }

    async fn increment(&self, _key: &str, _by: i64) -> Result<Option<i64>> {
        Ok(None)
    }

    async fn forget(&self, _key: &str) -> Result<bool> {
        Ok(false)
    }

    async fn flush(&self) -> Result<()> {
        Ok(())
    }

    async fn increment_or_add(&self, _key: &str, by: i64, _ttl: Duration) -> Result<i64> {
        Ok(by)
    }

    async fn compare_and_swap(
        &self,
        _key: &str,
        current: Option<&str>,
        _new: String,
        _ttl: Duration,
    ) -> Result<bool> {
        Ok(current.is_none())
    }

    async fn acquire_lock(&self, _name: &str, _owner: &str, _ttl: Duration) -> Result<bool> {
        Ok(true)
    }

    async fn release_lock(&self, _name: &str, _owner: &str) -> Result<bool> {
        Ok(true)
    }

    async fn force_release_lock(&self, _name: &str) -> Result<()> {
        Ok(())
    }

    async fn refresh_lock(&self, _name: &str, _owner: &str, _ttl: Duration) -> Result<bool> {
        Ok(true)
    }

    async fn lock_owner(&self, _name: &str) -> Result<Option<String>> {
        Ok(None)
    }
}
pub trait ErasedStore: Send + Sync {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<String>>>;
    fn put<'a>(&'a self, key: &'a str, value: String, ttl: Duration) -> BoxFuture<'a, Result<()>>;
    fn add<'a>(&'a self, key: &'a str, value: String, ttl: Duration)
    -> BoxFuture<'a, Result<bool>>;
    fn increment<'a>(&'a self, key: &'a str, by: i64) -> BoxFuture<'a, Result<Option<i64>>>;
    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<bool>>;
    fn flush(&self) -> BoxFuture<'_, Result<()>>;
    fn increment_or_add<'a>(
        &'a self,
        key: &'a str,
        by: i64,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<i64>>;
    fn replace_pair(
        &self,
        entries: [(String, String, String); 2],
        ttl: Duration,
    ) -> BoxFuture<'_, Result<Option<bool>>>;
    fn compare_and_swap<'a>(
        &'a self,
        key: &'a str,
        current: Option<&'a str>,
        new: String,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>>;
    fn touch<'a>(&'a self, key: &'a str, ttl: Duration) -> BoxFuture<'a, Result<bool>>;
    fn many<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Result<Vec<Option<String>>>>;
    fn put_many(&self, values: Vec<(String, String)>, ttl: Duration) -> BoxFuture<'_, Result<()>>;
    fn prune(&self) -> BoxFuture<'_, Result<bool>>;
    fn acquire_lock<'a>(
        &'a self,
        name: &'a str,
        owner: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>>;
    fn release_lock<'a>(&'a self, name: &'a str, owner: &'a str) -> BoxFuture<'a, Result<bool>>;
    fn force_release_lock<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<()>>;
    fn refresh_lock<'a>(
        &'a self,
        name: &'a str,
        owner: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>>;
    fn lock_owner<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<String>>>;
}

impl<S: Store> ErasedStore for S {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(Store::get(self, key))
    }

    fn put<'a>(&'a self, key: &'a str, value: String, ttl: Duration) -> BoxFuture<'a, Result<()>> {
        Box::pin(Store::put(self, key, value, ttl))
    }

    fn add<'a>(
        &'a self,
        key: &'a str,
        value: String,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::add(self, key, value, ttl))
    }

    fn increment<'a>(&'a self, key: &'a str, by: i64) -> BoxFuture<'a, Result<Option<i64>>> {
        Box::pin(Store::increment(self, key, by))
    }

    fn forget<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::forget(self, key))
    }

    fn flush(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(Store::flush(self))
    }

    fn increment_or_add<'a>(
        &'a self,
        key: &'a str,
        by: i64,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<i64>> {
        Box::pin(Store::increment_or_add(self, key, by, ttl))
    }

    fn replace_pair(
        &self,
        entries: [(String, String, String); 2],
        ttl: Duration,
    ) -> BoxFuture<'_, Result<Option<bool>>> {
        Box::pin(Store::replace_pair(self, entries, ttl))
    }

    fn compare_and_swap<'a>(
        &'a self,
        key: &'a str,
        current: Option<&'a str>,
        new: String,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::compare_and_swap(self, key, current, new, ttl))
    }

    fn touch<'a>(&'a self, key: &'a str, ttl: Duration) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::touch(self, key, ttl))
    }

    fn many<'a>(&'a self, keys: &'a [String]) -> BoxFuture<'a, Result<Vec<Option<String>>>> {
        Box::pin(Store::many(self, keys))
    }

    fn put_many(&self, values: Vec<(String, String)>, ttl: Duration) -> BoxFuture<'_, Result<()>> {
        Box::pin(Store::put_many(self, values, ttl))
    }

    fn prune(&self) -> BoxFuture<'_, Result<bool>> {
        Box::pin(Store::prune(self))
    }

    fn acquire_lock<'a>(
        &'a self,
        name: &'a str,
        owner: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::acquire_lock(self, name, owner, ttl))
    }

    fn release_lock<'a>(&'a self, name: &'a str, owner: &'a str) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::release_lock(self, name, owner))
    }

    fn force_release_lock<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(Store::force_release_lock(self, name))
    }

    fn refresh_lock<'a>(
        &'a self,
        name: &'a str,
        owner: &'a str,
        ttl: Duration,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::refresh_lock(self, name, owner, ttl))
    }

    fn lock_owner<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(Store::lock_owner(self, name))
    }
}
