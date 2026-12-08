//! 任务派发防抖及执行前的缓存检查。

use std::time::Duration;

use crate::cache::{Cache, Value};

use super::{DispatchOptions, DispatchResult, Payload, QueueFacade, QueueResult, backend};

const MINIMUM_TTL: Duration = Duration::from_secs(300);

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
    id: Value,
}

impl Claim {
    pub(super) async fn release(self) {
        if Cache::get(&self.latest).await.ok().flatten() == Some(self.id) {
            let _ = Cache::forget(&self.latest).await;
        }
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
    let ttl = delay
        .saturating_mul(10)
        .max(MINIMUM_TTL)
        .max(max_wait.unwrap_or_default().saturating_add(delay));
    let id = Value::from(payload.uuid());
    if !Cache::put(&latest, &id, ttl).await.map_err(backend)? {
        return Err(super::QueueError::InvalidConfiguration);
    }
    let claim = Claim { latest, id };
    let waited = async {
        let Some(max_wait) = max_wait else {
            return Ok(false);
        };
        let now = crate::time::clock_timestamp().as_second();
        if Cache::add(&since, &Value::from(now), ttl)
            .await
            .map_err(backend)?
        {
            return Ok(false);
        }
        let waited = Cache::get(&since)
            .await
            .map_err(backend)?
            .and_then(|value| value.as_i64())
            .is_some_and(|first| {
                now.saturating_sub(first) >= i64::try_from(max_wait.as_secs()).unwrap_or(i64::MAX)
            });
        if waited {
            Cache::forget(&since).await.map_err(backend)?;
        }
        Ok(waited)
    }
    .await;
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
    match Cache::get(&latest).await {
        Ok(Some(current)) => current != Value::from(payload.uuid()),
        Ok(None) => false,
        Err(error) => {
            tracing::warn!(%error, "任务防抖缓存读取失败");
            false
        }
    }
}

pub(super) async fn running(name: &str, id: &str) {
    let since = format!("queue:debounce-wait:{}:{name}:{id}", name.len());
    if let Err(error) = Cache::forget(&since).await {
        tracing::warn!(%error, "任务防抖等待时间清理失败");
    }
}
