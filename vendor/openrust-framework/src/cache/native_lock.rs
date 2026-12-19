use std::{fmt, future::IntoFuture, pin::Pin, sync::Arc, time::Duration};

use crate::{
    Error, Result,
    contracts::cache::{Lock as LockContract, LockProvider as _},
    time::ExactDuration,
};

use super::{
    Cache, CacheError, Repository, TypedRepository,
    lock::{ScopedLock, acquire_guard},
};

pub fn owner_token() -> String {
    crate::support::Str::random(32)
}

pub fn lock(name: &str, ttl: impl Into<ExactDuration>) -> Result<TypedLock> {
    Ok(TypedLock::new(
        Cache::store(None)?,
        name,
        ttl.into().into(),
        owner_token(),
    ))
}

pub fn restore_lock(name: &str, owner: &str) -> Result<TypedLock> {
    Ok(TypedLock::new(
        Cache::store(None)?,
        name,
        Duration::ZERO,
        owner.into(),
    ))
}

impl TypedRepository {
    pub fn lock(&self, name: &str, ttl: impl Into<ExactDuration>) -> TypedLock {
        TypedLock::new(self.source.clone(), name, ttl.into().into(), owner_token())
    }

    pub fn restore_lock(&self, name: &str, owner: &str) -> TypedLock {
        TypedLock::new(self.source.clone(), name, Duration::ZERO, owner.into())
    }
}

#[derive(Clone)]
pub struct TypedLock {
    repository: Arc<Repository>,
    name: String,
    owner: String,
    ttl: Duration,
    interval: Duration,
}

impl fmt::Debug for TypedLock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedLock")
            .field("name", &self.name)
            .field("ttl", &self.ttl)
            .field("interval", &self.interval)
            .finish_non_exhaustive()
    }
}

impl TypedLock {
    fn new(repository: Arc<Repository>, name: &str, ttl: Duration, owner: String) -> Self {
        Self {
            repository,
            name: name.into(),
            owner,
            ttl,
            interval: Duration::from_millis(250),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    #[must_use]
    pub fn between_attempts(mut self, wait: impl Into<ExactDuration>) -> Self {
        self.interval = wait.into().into();
        self
    }

    fn candidate(&self) -> Result<Box<dyn LockContract>> {
        if self.ttl.is_zero() {
            return Err(CacheError::InvalidValue.into());
        }
        Ok(self
            .repository
            .lock(&self.name, Some(self.ttl), Some(&self.owner))?)
    }

    fn existing(&self) -> Result<Box<dyn LockContract>> {
        Ok(self.repository.restore_lock(&self.name, &self.owner)?)
    }

    pub async fn acquire(&self) -> Result<bool> {
        Ok(self.candidate()?.acquire_exclusive().await?)
    }

    pub async fn get<T, F, Fut>(&self, callback: F) -> Result<Option<T>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let Some(guard) = acquire_guard(self.candidate()?, None, true).await? else {
            return Ok(None);
        };
        run(guard, callback).await.map(Some)
    }

    /// 每隔三分之一租期续租。丢失所有权或续租超时会丢弃回调 Future。
    /// 已提交的写入无法撤销，关键写入仍须在事务内校验栅栏。
    pub async fn get_renewing<T, F, Fut>(&self, callback: F) -> Result<Option<T>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let interval = self.ttl / 3;
        if interval.is_zero() {
            return Err(CacheError::InvalidValue.into());
        }
        let mut lease = self.clone();
        lease.owner = owner_token();
        let start = tokio::time::Instant::now();
        let Some(guard) = acquire_guard(lease.candidate()?, None, true).await? else {
            return Ok(None);
        };
        run(guard, || async move {
            let mut last = start;
            let work = async move { callback().await };
            tokio::pin!(work);
            loop {
                let deadline = last.checked_add(lease.ttl).ok_or(CacheError::InvalidValue)?;
                tokio::select! {
                    biased;
                    _ = tokio::time::sleep_until(last + interval) => {
                        last = tokio::time::Instant::now();
                        if last >= deadline || !tokio::time::timeout_at(deadline, lease.refresh()).await.map_err(|_| CacheError::LockTimeout)?? {
                            return Err(CacheError::InvalidOwner.into());
                        }
                    }
                    value = &mut work => {
                        let result = value?;
                        if tokio::time::Instant::now() >= deadline || !tokio::time::timeout_at(deadline, lease.is_owned()).await.map_err(|_| CacheError::LockTimeout)?? {
                            return Err(CacheError::InvalidOwner.into());
                        }
                        return Ok(result);
                    }
                }
            }
        }).await.map(Some)
    }

    pub fn block(&self, wait: impl Into<ExactDuration>) -> Block<'_> {
        Block {
            lock: self,
            wait: wait.into().into(),
        }
    }

    pub async fn release(&self) -> Result<bool> {
        Ok(self.existing()?.release().await?)
    }

    pub async fn force_release(&self) -> Result<()> {
        Ok(self.existing()?.force_release().await?)
    }

    pub async fn is_owned(&self) -> Result<bool> {
        Ok(self.existing()?.is_owned_by_current_process().await?)
    }

    pub async fn is_locked(&self) -> Result<bool> {
        Ok(self.existing()?.is_locked().await?)
    }

    pub async fn refresh(&self) -> Result<bool> {
        self.refresh_for(self.ttl).await
    }

    pub async fn refresh_for(&self, ttl: impl Into<ExactDuration>) -> Result<bool> {
        Ok(self.existing()?.refresh_for(ttl).await?)
    }
}

async fn run<T, Fut: Future<Output = Result<T>>>(
    mut guard: ScopedLock,
    callback: impl FnOnce() -> Fut,
) -> Result<T> {
    let result = guard.track(async move { callback().await }).await;
    let released = guard.release().await;
    let value = result?;
    released?;
    Ok(value)
}

#[derive(Debug)]
#[must_use = "等待该句柄或调用 get 才会尝试获取锁"]
pub struct Block<'a> {
    lock: &'a TypedLock,
    wait: Duration,
}

impl Block<'_> {
    async fn retry(&self, started: tokio::time::Instant) -> Result<()> {
        if started.elapsed().saturating_add(self.lock.interval) > self.wait {
            return Err(Error::new(
                423,
                LockTimeout {
                    name: self.lock.name.clone(),
                    wait: self.wait,
                },
            ));
        }
        tokio::time::sleep(self.lock.interval).await;
        Ok(())
    }

    pub async fn get<T, F, Fut>(self, callback: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let started = tokio::time::Instant::now();
        loop {
            if let Some(guard) = acquire_guard(self.lock.candidate()?, None, true).await? {
                return run(guard, callback).await;
            }
            self.retry(started).await?;
        }
    }
}

impl<'a> IntoFuture for Block<'a> {
    type Output = Result<()>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let started = tokio::time::Instant::now();
            while !self.lock.acquire().await? {
                self.retry(started).await?;
            }
            Ok(())
        })
    }
}

#[derive(Debug)]
pub struct LockTimeout {
    name: String,
    wait: Duration,
}

impl LockTimeout {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn wait(&self) -> ExactDuration {
        self.wait.into()
    }
}

impl fmt::Display for LockTimeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("资源正忙，请稍后重试。")
    }
}

impl std::error::Error for LockTimeout {}
