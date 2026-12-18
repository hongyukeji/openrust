//! 任务派发防抖及执行前的缓存检查。

use std::time::Duration;

use crate::{
    cache::{Cache, CacheError, CacheResult, Value},
    time::Timestamp,
};

use super::{DispatchOptions, DispatchResult, JobId, Payload, QueueFacade, QueueResult, backend};

const MINIMUM_TTL: Duration = Duration::from_secs(300);

pub(crate) fn retention(delay: Duration, max_wait: Option<Duration>) -> Duration {
    delay
        .saturating_mul(10)
        .max(MINIMUM_TTL)
        .max(max_wait.unwrap_or_default().saturating_add(delay))
}

fn keys(payload: &Payload) -> Option<(String, String)> {
    let id = payload.debounce_id.as_ref()?;
    let key = format!("{}:{}:{}", payload.name().len(), payload.name(), id);
    Some((
        format!("queue:debounce:{key}"),
        format!("queue:debounce-wait:{key}"),
    ))
}

pub(super) async fn dispatch(
    mut payload: Payload,
    mut options: DispatchOptions,
) -> QueueResult<DispatchResult> {
    let manager = QueueFacade::manager()?;
    if manager.record_fake(&payload, &options)? {
        return Ok(DispatchResult::Queued(payload.uuid().to_owned()));
    }
    if manager.connection_is_synchronous(options.connection.as_deref())? {
        payload.debounce_id = None;
        return QueueFacade::dispatch(payload, options, None).await;
    }
    let claim = claim(&mut payload, &mut options).await?;
    let result = QueueFacade::dispatch(payload, options, None).await;
    if result.is_err()
        && let Some(claim) = claim
    {
        claim.release().await;
    }
    result
}

pub(super) struct Claim {
    latest: String,
    owner: Value,
}

async fn latest_id(key: &str) -> Option<JobId> {
    match Cache::get(key).await {
        Ok(Some(value)) => match value.as_str().and_then(|id| id.parse().ok()) {
            Some(id) => Some(id),
            None => {
                tracing::warn!("任务防抖缓存中的任务标识无效");
                None
            }
        },
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(%error, "任务防抖缓存读取失败");
            None
        }
    }
}

impl Claim {
    pub(super) async fn release(self) {
        if let Err(error) = remove(&self.latest, &self.owner).await {
            tracing::warn!(%error, "任务派发失败后清理防抖记录失败");
        }
    }
}

async fn remove(key: &str, expected: &Value) -> CacheResult<bool> {
    Cache::store(None)?.forget_if_unchanged(key, expected).await
}

fn window_start(value: &Value) -> Option<Timestamp> {
    match value {
        Value::Json(serde_json::Value::Object(fields)) => {
            fields.get("start")?.as_str()?.parse().ok()
        }
        // 兼容升级前缓存的整秒时间戳。
        _ => Timestamp::from_second(value.as_i64()?).ok(),
    }
}

impl Claim {
    async fn elapsed_window(&self, key: &str, limit: Duration, ttl: Duration) -> CacheResult<bool> {
        let now = crate::time::clock_timestamp();
        for _ in 0..16 {
            let current = Cache::get(key).await?;
            if Cache::get(&self.latest).await?.as_ref() != Some(&self.owner) {
                return Ok(false);
            }
            let start = current.as_ref().and_then(window_start);
            if let (Some(window), Some(start)) = (&current, start)
                && Duration::try_from(now.duration_since(start))
                    .is_ok_and(|elapsed| elapsed >= limit)
            {
                // 只有成功关闭本窗口的派发者可绕过防抖。
                if remove(key, window).await? {
                    return Ok(true);
                }
            } else {
                // 保留首次派发时间，每次换代都更新持有者，避免旧处理器删除同一窗口的新记录。
                let window = Value::Json(
                    serde_json::json!({"start":start.unwrap_or(now), "owner":self.owner.as_str()}),
                );
                if Cache::get_store()?
                    .compare_and_swap(key, current.as_ref(), &window, ttl)
                    .await?
                {
                    return Ok(false);
                }
            }
            tokio::task::yield_now().await;
        }
        Err(CacheError::LimiterTimeout)
    }
}

pub(super) async fn claim(
    payload: &mut Payload,
    options: &mut DispatchOptions,
) -> QueueResult<Option<Claim>> {
    let (Some((latest, since)), Some(delay)) = (keys(payload), payload.options().debounce_for)
    else {
        return Ok(None);
    };
    let max_wait = payload.options().max_wait;
    let ttl = retention(delay, max_wait);
    payload.uuid().parse::<JobId>().map_err(backend)?;
    let owner = Value::from(payload.uuid());
    if !Cache::put(&latest, &owner, ttl).await.map_err(backend)? {
        return Err(super::QueueError::InvalidConfiguration);
    }
    let claim = Claim { latest, owner };
    let waited = match max_wait {
        Some(limit) => claim
            .elapsed_window(&since, limit, ttl)
            .await
            .map_err(backend),
        None => Ok(false),
    };
    let waited = match waited {
        Ok(waited) => waited,
        Err(error) => {
            claim.release().await;
            return Err(error);
        }
    };
    if waited {
        payload.debounce_id = None;
    }
    if options.delay.is_none() {
        options.delay = Some(if waited { Duration::ZERO } else { delay }.into());
    }
    Ok(Some(claim))
}

pub(super) async fn superseded(payload: &Payload) -> bool {
    let Some((latest, _)) = keys(payload) else {
        return false;
    };
    latest_id(&latest).await.is_some_and(|current| {
        payload
            .uuid()
            .parse::<JobId>()
            .is_ok_and(|id| current != id)
    })
}

pub(super) async fn running(name: &str, id: &str, job: JobId) {
    let suffix = format!("{}:{name}:{id}", name.len());
    if let Err(error) = reset_window(&suffix, job).await {
        tracing::warn!(%error, "任务防抖等待时间清理失败");
    }
}

async fn reset_window(suffix: &str, job: JobId) -> CacheResult<()> {
    let key = format!("queue:debounce-wait:{suffix}");
    let Some(window) = Cache::get(&key).await? else {
        return Ok(());
    };
    let owner = match &window {
        Value::Json(serde_json::Value::Object(fields)) => fields
            .get("owner")
            .and_then(|v| v.as_str())
            .and_then(|id| id.parse().ok()),
        _ => latest_id(&format!("queue:debounce:{suffix}")).await,
    };
    if owner == Some(job) {
        remove(&key, &window).await?;
    }
    Ok(())
}
