//! 允许突发请求，随后按时间逐次恢复额度。不同于固定窗口计数器。
use std::time::{Duration, UNIX_EPOCH};

use serde::Deserialize as _;

use crate::{
    cache::{Cache, CacheError, CacheResult, Value, engine::system_now},
    contracts::cache::Repository,
    http::{HeaderMap, HttpError},
    time::{ExactDuration, ZonedDateTimeArithmetic},
};

use super::counters;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limit {
    max: u32,
    millis: u64,
}

impl Limit {
    #[track_caller]
    const fn new(max: u32, millis: u64) -> Self {
        assert!(max > 0, "限流次数必须大于零");
        assert!(millis > 0, "限流周期至少为一毫秒");
        Self { max, millis }
    }

    pub const fn per_second(max: u32) -> Self {
        Self::new(max, 1_000)
    }
    pub const fn per_minute(max: u32) -> Self {
        Self::new(max, 60_000)
    }
    pub const fn per_hour(max: u32) -> Self {
        Self::new(max, 3_600_000)
    }
    pub const fn per_day(max: u32) -> Self {
        Self::new(max, 86_400_000)
    }

    #[track_caller]
    pub fn per(max: u32, span: impl Into<ZonedDateTimeArithmetic>) -> Self {
        let span: ZonedDateTimeArithmetic = span.into();
        let millis = ExactDuration::from(span).as_millis();
        Self::new(max, u64::try_from(millis).unwrap_or(u64::MAX))
    }

    pub const fn max(self) -> u32 {
        self.max
    }
    pub const fn millis(self) -> u64 {
        self.millis
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quota {
    limit: u32,
    remaining: u32,
}

impl Quota {
    pub const fn limit(&self) -> u32 {
        self.limit
    }
    pub const fn remaining(&self) -> u32 {
        self.remaining
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooManyAttempts {
    limit: u32,
    wait: Duration,
}

impl std::fmt::Display for TooManyAttempts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Too Many Attempts.")
    }
}

impl std::error::Error for TooManyAttempts {}

impl TooManyAttempts {
    pub(crate) fn from_queue_response(limit: u32, wait: Duration) -> Self {
        Self { limit, wait }
    }

    pub const fn limit(&self) -> u32 {
        self.limit
    }
    pub fn retry_after(&self) -> ExactDuration {
        self.wait.into()
    }

    pub fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let seconds = u64::try_from(self.wait.as_millis().div_ceil(1_000))
            .unwrap_or(u64::MAX)
            .max(1);
        let now = system_now().duration_since(UNIX_EPOCH).unwrap_or_default();
        headers.insert("retry-after", seconds.into());
        headers.insert("x-ratelimit-limit", self.limit.into());
        headers.insert("x-ratelimit-remaining", 0u32.into());
        headers.insert(
            "x-ratelimit-reset",
            now.as_secs().saturating_add(seconds).into(),
        );
        headers
    }
}

impl From<TooManyAttempts> for HttpError {
    fn from(error: TooManyAttempts) -> Self {
        Self::Throttled {
            headers: error.headers(),
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Attempt,
    Check,
    Hit,
    Refund,
}

pub async fn attempt(key: &str, limit: Limit) -> crate::Result<Result<Quota, TooManyAttempts>> {
    Ok(apply(&[(key, limit)], Action::Attempt).await?)
}

pub async fn check(key: &str, limit: Limit) -> crate::Result<Result<Quota, TooManyAttempts>> {
    Ok(apply(&[(key, limit)], Action::Check).await?)
}

pub async fn hit(key: &str, limit: Limit) -> crate::Result<()> {
    let _ = apply(&[(key, limit)], Action::Hit).await?;
    Ok(())
}

pub async fn clear(key: &str) -> crate::Result<()> {
    let store = Cache::store(None)?;
    store.forget(&cache_key(key)).await?;
    Ok(())
}

fn cache_key(key: &str) -> String {
    counters::key("continuous", "quota", key)
}

pub(crate) async fn admit(limits: &[(&str, Limit)]) -> CacheResult<Result<Quota, TooManyAttempts>> {
    apply(limits, Action::Attempt).await
}

async fn apply(
    limits: &[(&str, Limit)],
    action: Action,
) -> CacheResult<Result<Quota, TooManyAttempts>> {
    let store = Cache::store(None)?;
    let mut charged = Vec::new();
    let mut fewest: Option<Quota> = None;
    for &(key, limit) in limits {
        let key = cache_key(key);
        match update(store.as_ref(), &key, limit, action).await {
            Ok(Ok(quota)) => {
                if matches!(action, Action::Attempt) {
                    charged.push((key, limit));
                }
                if fewest.is_none_or(|current| quota.remaining < current.remaining) {
                    fewest = Some(quota);
                }
            }
            failure => {
                // 后续周期拒绝或写入失败时，逐个归还本次已占用的额度。
                let mut error = None;
                for (previous, limit) in charged {
                    if let Err(cause) =
                        update(store.as_ref(), &previous, limit, Action::Refund).await
                    {
                        error.get_or_insert(cause);
                    }
                }
                return error.map_or(failure, Err);
            }
        }
    }
    Ok(Ok(fewest.ok_or(CacheError::InvalidConfiguration)?))
}

async fn update(
    store: &crate::cache::Repository,
    key: &str,
    limit: Limit,
    action: Action,
) -> CacheResult<Result<Quota, TooManyAttempts>> {
    let span = Duration::from_millis(limit.millis);
    let step = (span / limit.max).max(Duration::from_nanos(1));
    for lost in 0..100 {
        let current = store.get(key).await?;
        let now = system_now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let full = match &current {
            None => now,
            Some(Value::Json(value)) => match value.as_u64() {
                Some(nanos) => Duration::from_nanos(nanos),
                None => Duration::deserialize(value).map_err(|_| CacheError::InvalidValue)?,
            }
            .max(now),
            _ => return Err(CacheError::InvalidValue),
        };
        let next = full.saturating_add(step);
        let latest = now.saturating_add(span);
        if next > latest && matches!(action, Action::Check | Action::Attempt) {
            return Ok(Err(TooManyAttempts {
                limit: limit.max,
                wait: next - latest,
            }));
        }
        let until = match action {
            Action::Check => full,
            Action::Refund => full.saturating_sub(step).max(now),
            Action::Attempt | Action::Hit => next,
        };
        if until != full {
            let ttl = (until - now).max(Duration::from_millis(1));
            // 普通截止时间沿用纳秒整数，超出 u64 时分开存储秒和纳秒。
            let value = Value::Json(match u64::try_from(until.as_nanos()) {
                Ok(nanos) => nanos.into(),
                Err(_) => serde_json::json!(until),
            });
            let backend = store.get_store();
            let swap = backend.compare_and_swap(key, current.as_ref(), &value, ttl);
            if !store.trace_store("cache.put", swap).await? {
                back_off(lost).await;
                continue;
            }
        }
        // 先计算已占用的时间，避免绝对时间加上长周期后饱和而少算额度。
        let used = until.saturating_sub(now);
        let left = span.saturating_sub(used).as_nanos() / step.as_nanos();
        return Ok(Ok(Quota {
            limit: limit.max,
            remaining: left.min(u128::from(limit.max)) as u32,
        }));
    }
    Err(CacheError::LimiterTimeout)
}

async fn back_off(lost: u32) {
    // 同一批竞争者错开重试，等待窗口逐次翻倍，最多 64 毫秒。
    let mut bytes = [0; 8];
    let window = 1_u64 << lost.min(6);
    let delay = if aws_lc_rs::rand::fill(&mut bytes).is_ok() {
        u64::from_le_bytes(bytes) % window
    } else {
        window / 2
    };
    tokio::time::sleep(Duration::from_millis(delay)).await;
}
