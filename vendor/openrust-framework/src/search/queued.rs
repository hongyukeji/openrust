use std::{
    fmt::Write as _,
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::{
    Result,
    cache::{Cache, Ttl, Value},
    contracts::{config::Repository, queue::JobHandler},
    database::{Connection, DatabaseFuture, Db, Value as DbValue},
    queue::{
        DispatchOptions, JobContext, JobId, JobOptions, Payload, QueueError, QueueFacade,
        QueueFuture, QueueResult,
    },
};

use super::{__Declared, __Registration, Index};

pub(super) const NAME: &str = "search.sync";
pub(super) type Run = fn(Connection, Vec<Json>) -> DatabaseFuture<'static, Result<bool>>;
const CLAIM_LEASE: Duration = Duration::from_secs(30);
const CLAIM_WAIT: Duration = Duration::from_secs(10);

#[derive(Deserialize, Serialize)]
struct SyncRows {
    index: String,
    connection: String,
    keys: Vec<Json>,
    debounce: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Claim {
    latest: JobId,
    since: Option<Duration>,
    retention_seconds: i64,
}

pub(super) fn enabled(config: &dyn Repository) -> bool {
    config
        .get("search.queue")
        .and_then(|value| value.as_bool())
        .unwrap_or_default()
}

pub(super) async fn dispatch<M: __Declared>(
    config: &dyn Repository,
    index: &Index,
    connection: &Connection,
    keys: &[DbValue],
    automatic: bool,
) -> Result<()> {
    let keys = keys
        .iter()
        .cloned()
        .map(M::__key_json)
        .collect::<crate::database::DatabaseResult<Vec<_>>>()?;
    let manager = QueueFacade::manager()?;
    let (queue_connection, queue) = manager.route_chain_step(&DispatchOptions::default())?;
    let mut route = DispatchOptions {
        connection: Some(queue_connection),
        queue: Some(queue),
        after_commit: Some(false),
        ..Default::default()
    };
    let inline = manager.connection_is_synchronous(route.connection.as_deref())?;
    let debounce = if !inline {
        let identity = serde_json::to_vec(&(&index.name, connection.get_name(), &keys))?;
        let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &identity);
        let mut name = String::from("search:debounce:");
        for byte in digest.as_ref() {
            write!(name, "{byte:02x}").expect("写入字符串不会失败");
        }
        Some(name)
    } else {
        None
    };
    let rows = SyncRows {
        index: M::__INDEX.into(),
        connection: connection.get_name().into(),
        keys,
        debounce: None,
    };
    let options = JobOptions {
        max_tries: Some(10),
        backoff: [1, 5, 30].map(Duration::from_secs).to_vec(),
        ..Default::default()
    };
    let (debounce_for, max_wait) = debounce_window(config)?;
    // 事务提交前不记录替身，也不替换已派发任务的防抖记录。
    crate::queue::after_commit(move || async move {
        let delay = if automatic && !inline {
            debounce_for.min(max_wait)
        } else {
            Duration::ZERO
        };
        route.delay = Some(delay.into());
        let payload = Payload::new(NAME, &rows)?.with_options(options.clone());
        if manager.record_fake(&payload, &route)? {
            return Ok(());
        }
        if let Some(name) = debounce {
            Box::pin(dispatch_claimed(
                &name,
                rows,
                options,
                automatic,
                (debounce_for, max_wait),
                route,
            ))
            .await
        } else {
            Box::pin(manager.dispatch(payload, route, None)).await?;
            Ok(())
        }
    })
    .await
}

async fn dispatch_claimed(
    name: &str,
    mut rows: SyncRows,
    options: JobOptions,
    automatic: bool,
    window: (Duration, Duration),
    mut route: DispatchOptions,
) -> Result<()> {
    // 手动派发失败时需要恢复旧任务，保留自动同步的完整等待窗口。
    let (debounce_for, max_wait) = window;
    let lifetime = crate::queue::debounce_retention(debounce_for, Some(max_wait));
    let seconds = lifetime
        .as_secs()
        .saturating_add(u64::from(lifetime.subsec_nanos() != 0));
    let retention_seconds = i64::try_from(seconds).unwrap_or(i64::MAX);
    let lock = Cache::lock(&format!("{name}:claim"), Some(CLAIM_LEASE))?;
    lock.block_with(CLAIM_WAIT, || async move {
        let previous = read_claim(name).await?;
        // 配置缩短时，已入队的旧任务仍按原延迟投递。
        let retention_seconds = previous.as_ref().map_or(retention_seconds, |claim| {
            retention_seconds.max(claim.retention_seconds)
        });
        let now = crate::time::as_system_time(crate::time::clock_timestamp())
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let since = previous.as_ref().and_then(|claim| claim.since);
        let elapsed = now.saturating_sub(since.unwrap_or(now));
        // 首次派发只开启窗口，即使最长等待为零也要允许下一次写入替代它。
        let deadline_reached = automatic && since.is_some() && elapsed >= max_wait;
        let delay = if automatic {
            debounce_for.min(max_wait.saturating_sub(elapsed))
        } else {
            Duration::ZERO
        };
        if !deadline_reached {
            rows.debounce = Some(name.to_owned());
        }
        // 到达最长等待时间的任务立即可用，后续写入不能替代它。
        let payload = match Payload::new(NAME, &rows) {
            Ok(payload) => payload.with_options(options),
            Err(error) => return Ok(Err(error)),
        };
        let latest = match payload.uuid().parse() {
            Ok(id) => id,
            Err(error) => return Ok(Err(QueueError::backend(error))),
        };
        set_claim(
            name,
            &Claim {
                latest,
                since: (automatic && !deadline_reached).then_some(since.unwrap_or(now)),
                retention_seconds,
            },
        )
        .await?;
        // 持锁取得派发结果后，Worker 才能核对任务身份。
        route.delay = Some(delay.into());
        let result = QueueFacade::dispatch(payload, route, None).await;
        if result.is_err() {
            if let Some(previous) = previous {
                set_claim(name, &previous).await?;
            } else {
                Cache::forget(name).await?;
            }
        }
        Ok(result.map(drop))
    })
    .await??;
    Ok(())
}

pub(super) fn debounce_window(config: &dyn Repository) -> Result<(Duration, Duration)> {
    let defaults = crate::config::search::Search::default();
    Ok((
        duration(config, "search.debounce_for", *defaults.debounce_for)?,
        duration(config, "search.max_wait", *defaults.max_wait)?,
    ))
}

fn duration(config: &dyn Repository, key: &str, default: Duration) -> Result<Duration> {
    let Some(value) = config.get(key) else {
        return Ok(default);
    };
    if let Some(seconds) = value.as_u64() {
        return Ok(Duration::from_secs(seconds));
    }
    serde_json::from_value(value)
        .map_err(|_| crate::fail(format!("配置 `{key}` 必须是非负整数秒或精确时长")))
}

async fn read_claim(name: &str) -> crate::cache::CacheResult<Option<Claim>> {
    match Cache::get(name).await? {
        None => return Ok(None),
        Some(Value::Json(value)) => {
            if let Ok(claim) = serde_json::from_value::<Claim>(value)
                && claim.retention_seconds > 0
            {
                return Ok(Some(claim));
            }
        }
        Some(Value::Bytes(_)) => {}
    }
    tracing::warn!("搜索同步防抖记录无效，忽略该记录");
    Ok(None)
}

async fn set_claim(name: &str, claim: &Claim) -> crate::cache::CacheResult<()> {
    let value = serde_json::json!(claim);
    let ttl = Ttl::Seconds(claim.retention_seconds);
    if !Cache::put(name, &Value::Json(value), Some(ttl)).await? {
        return Err(crate::cache::CacheError::InvalidValue);
    }
    Ok(())
}

async fn may_start(name: &str, uuid: &str) -> Result<bool> {
    let uuid = uuid.parse::<JobId>()?;
    let lock = Cache::lock(&format!("{name}:claim"), Some(CLAIM_LEASE))?;
    Ok(lock
        .block_with(CLAIM_WAIT, || async {
            let Some(mut claim) = read_claim(name).await? else {
                return Ok(true);
            };
            if claim.latest != uuid {
                return Ok(false);
            }
            // 只结束本轮等待，保留最新任务身份，防止长延迟的旧任务再次执行。
            if claim.since.take().is_some() {
                set_claim(name, &claim).await?;
            }
            Ok(true)
        })
        .await?)
}

pub(super) struct Worker;

impl JobHandler for Worker {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let run = async {
                let rows: SyncRows = serde_json::from_value(payload.data().clone())?;
                if let Some(debounce) = &rows.debounce
                    && !may_start(debounce, payload.uuid()).await?
                {
                    return Ok(());
                }
                let registration = inventory::iter::<__Registration>
                    .into_iter()
                    .find(|registration| registration.index == rows.index)
                    .ok_or_else(|| {
                        crate::fail(format!("搜索队列任务的索引 `{}` 未注册", rows.index))
                    })?;
                let database = Db::connection(Some(&rows.connection))?;
                let examples = rows
                    .keys
                    .iter()
                    .take(3)
                    .map(Json::to_string)
                    .collect::<Vec<_>>();
                let count = rows.keys.len();
                let finished = (registration.sync_queued)(database, rows.keys)
                    .await
                    .map_err(|error| {
                        error.context(format!(
                            "同步模型 `{}` 的搜索索引 `{}` 时失败，共 {count} 个主键，包含 {}",
                            registration.model,
                            rows.index,
                            examples.join("、"),
                        ))
                    })?;
                if !finished {
                    context.release(Duration::from_secs(1));
                }
                Ok::<(), crate::Error>(())
            };
            run.await.map_err(|error| QueueError::Execution {
                source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(error)),
            })
        })
    }
}
