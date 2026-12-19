//! 任务派发防抖及执行前的缓存检查。

use std::time::Duration;

use crate::{
    cache::{CacheError, CacheResult, Repository, Value},
    contracts::cache::Repository as _,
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
    repository: std::sync::Arc<Repository>,
    latest: String,
    owner: Value,
    previous: Option<Value>,
    ttl: Duration,
    window: Option<WindowChange>,
}

struct WindowChange {
    key: String,
    previous: Option<Value>,
    written: Option<Value>,
}

async fn latest_id(repository: &Repository, key: &str) -> Option<JobId> {
    match repository.get(key).await {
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
        if let Err(error) = self.restore().await {
            tracing::warn!(%error, "任务派发失败后清理防抖记录失败");
        }
    }

    async fn restore(&self) -> CacheResult<()> {
        let store = self.repository.get_store();
        if self.repository.get(&self.latest).await?.as_ref() != Some(&self.owner) {
            return Ok(());
        }
        // 先恢复等待窗口，避免暴露旧 UUID 后再覆盖其处理器的清理结果。
        let window_result = match &self.window {
            Some(WindowChange {
                key,
                previous: Some(old),
                written,
            }) => {
                store
                    .compare_and_swap(key, written.as_ref(), old, self.ttl)
                    .await
            }
            Some(WindowChange {
                key,
                written: Some(new),
                ..
            }) => self.repository.forget_if_unchanged(key, new).await,
            _ => Ok(false),
        };
        if let Some(old) = &self.previous {
            store
                .compare_and_swap(&self.latest, Some(&self.owner), old, self.ttl)
                .await?;
        } else {
            self.repository
                .forget_if_unchanged(&self.latest, &self.owner)
                .await?;
        }
        window_result.map(|_| ())
    }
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
    async fn elapsed_window(&mut self, key: &str, limit: Duration) -> CacheResult<bool> {
        let now = crate::time::clock_timestamp();
        for _ in 0..16 {
            let current = self.repository.get(key).await?;
            if self.repository.get(&self.latest).await?.as_ref() != Some(&self.owner) {
                return Ok(false);
            }
            let start = current.as_ref().and_then(window_start);
            if let (Some(window), Some(start)) = (&current, start)
                && Duration::try_from(now.duration_since(start))
                    .is_ok_and(|elapsed| elapsed >= limit)
            {
                // 只有成功关闭本窗口的派发者可绕过防抖。
                if self.repository.forget_if_unchanged(key, window).await? {
                    self.window = Some(WindowChange {
                        key: key.into(),
                        previous: current,
                        written: None,
                    });
                    return Ok(true);
                }
            } else {
                // 保留首次派发时间，每次换代都更新持有者，避免旧处理器删除同一窗口的新记录。
                let window = Value::Json(
                    serde_json::json!({"start":start.unwrap_or(now), "owner":self.owner.as_str()}),
                );
                if self
                    .repository
                    .get_store()
                    .compare_and_swap(key, current.as_ref(), &window, self.ttl)
                    .await?
                {
                    self.window = Some(WindowChange {
                        key: key.into(),
                        previous: current,
                        written: Some(window),
                    });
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
    let repository = QueueFacade::manager()?.debounce_store()?;
    let store = repository.get_store();
    let mut attempts = 0;
    let previous = loop {
        let previous = repository.get(&latest).await.map_err(backend)?;
        if store
            .compare_and_swap(&latest, previous.as_ref(), &owner, ttl)
            .await
            .map_err(backend)?
        {
            break previous;
        }
        attempts += 1;
        if attempts == 16 {
            return Err(backend(CacheError::LimiterTimeout));
        }
        tokio::task::yield_now().await;
    };
    let mut claim = Claim {
        repository,
        latest,
        owner,
        previous,
        ttl,
        window: None,
    };
    let waited = match max_wait {
        Some(limit) => claim.elapsed_window(&since, limit).await.map_err(backend),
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

pub(super) async fn superseded(payload: &Payload) -> QueueResult<bool> {
    let Some((latest, _)) = keys(payload) else {
        return Ok(false);
    };
    let manager = QueueFacade::manager()?;
    let repository = manager.debounce_store()?;
    let Some(current) = latest_id(&repository, &latest).await else {
        if manager.debounce_fail_closed()? {
            return Err(backend(std::io::Error::other("无法确认防抖任务的最新标识")));
        }
        return Ok(false);
    };
    Ok(current != payload.uuid().parse::<JobId>().map_err(backend)?)
}

pub(super) async fn running(name: &str, id: &str, job: JobId) {
    let suffix = format!("{}:{name}:{id}", name.len());
    if let Err(error) = reset_window(&suffix, job).await {
        tracing::warn!(%error, "任务防抖等待时间清理失败");
    }
}

async fn reset_window(suffix: &str, job: JobId) -> QueueResult<()> {
    let repository = QueueFacade::manager()?.debounce_store()?;
    let key = format!("queue:debounce-wait:{suffix}");
    let Some(window) = repository.get(&key).await.map_err(backend)? else {
        return Ok(());
    };
    let owner = match &window {
        Value::Json(serde_json::Value::Object(fields)) => fields
            .get("owner")
            .and_then(|v| v.as_str())
            .and_then(|id| id.parse().ok()),
        _ => latest_id(&repository, &format!("queue:debounce:{suffix}")).await,
    };
    if owner == Some(job) {
        repository
            .forget_if_unchanged(&key, &window)
            .await
            .map_err(backend)?;
    }
    Ok(())
}
