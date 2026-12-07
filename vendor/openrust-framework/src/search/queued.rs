use std::{
    fmt::Write as _,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::{
    Result,
    cache::{Cache, Ttl, Value},
    contracts::{config::Repository, queue::JobHandler},
    database::{Connection, DatabaseFuture, Db, Value as DbValue},
    queue::{
        DispatchOptions, JobContext, JobOptions, Payload, QueueError, QueueFacade, QueueFuture,
        QueueResult,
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
    latest: String,
    since: Option<u64>,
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
    let inline = config
        .get("queue.default")
        .and_then(|value| value.as_str().map(str::to_owned))
        .is_none_or(|name| {
            config
                .get(&format!("queue.connections.{name}.driver"))
                .as_ref()
                .and_then(Json::as_str)
                .unwrap_or(&name)
                == "sync"
        });
    let debounce = if automatic
        && !inline
        && let [key] = keys.as_slice()
    {
        let identity = serde_json::to_vec(&(&index.name, connection.get_name(), key))?;
        let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &identity);
        let mut name = String::from("search:debounce:");
        for byte in digest.as_ref() {
            write!(name, "{byte:02x}").expect("写入字符串不会失败");
        }
        Some(name)
    } else {
        None
    };
    let mut rows = SyncRows {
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
    let Some(name) = debounce.as_deref() else {
        let payload = Payload::new(NAME, &rows)?.with_options(options);
        QueueFacade::dispatch(payload, DispatchOptions::default().after_commit(), None).await?;
        return Ok(());
    };
    let debounce_for = seconds(config, "search.debounce_for", 5);
    let max_wait = seconds(config, "search.max_wait", 60);
    let ttl = Ttl::Seconds(
        i64::try_from(300_u64.max(debounce_for.saturating_add(max_wait))).unwrap_or(i64::MAX),
    );
    let lock = Cache::lock(&format!("{name}:claim"), Some(CLAIM_LEASE))?;
    lock.block_with(CLAIM_WAIT, || async move {
        let previous = read_claim(name).await?;
        let now = unix_seconds();
        let since = previous.as_ref().and_then(|claim| claim.since);
        let deadline_reached = since.is_some_and(|since| now.saturating_sub(since) >= max_wait);
        let elapsed = since.map_or(0, |since| now.saturating_sub(since));
        let delay = debounce_for.min(max_wait.saturating_sub(elapsed));
        if !deadline_reached {
            rows.debounce = Some(name.to_owned());
        }
        // 到达最长等待时间的任务立即可用，后续写入不能替代它。
        let payload = match Payload::new(NAME, &rows) {
            Ok(payload) => payload.with_options(options),
            Err(error) => return Ok(Err(error)),
        };
        set_claim(
            name,
            &Claim {
                latest: payload.uuid().into(),
                since: (!deadline_reached).then_some(since.unwrap_or(now)),
            },
            ttl,
        )
        .await?;
        // 自动同步已在模型事务提交后运行。持锁取得派发结果后，Worker 才能核对任务身份。
        let result = QueueFacade::dispatch(
            payload,
            DispatchOptions {
                delay: Some(Duration::from_secs(delay).into()),
                after_commit: Some(false),
                ..Default::default()
            },
            None,
        )
        .await;
        if result.is_err() {
            if let Some(previous) = previous {
                set_claim(name, &previous, ttl).await?;
            } else {
                Cache::forget(name).await?;
            }
        }
        Ok(result.map(drop))
    })
    .await??;
    Ok(())
}

fn seconds(config: &dyn Repository, key: &str, default: u64) -> u64 {
    config
        .get(key)
        .and_then(|value| value.as_u64())
        .unwrap_or(default)
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn read_claim(name: &str) -> crate::cache::CacheResult<Option<Claim>> {
    Ok(match Cache::get(name).await? {
        Some(Value::Json(value)) => serde_json::from_value(value).ok(),
        _ => None,
    })
}

async fn set_claim(name: &str, claim: &Claim, ttl: Ttl) -> crate::cache::CacheResult<()> {
    let value = serde_json::json!({"latest":claim.latest,"since":claim.since});
    Cache::put(name, &Value::Json(value), Some(ttl)).await?;
    Ok(())
}

async fn may_start(name: &str, uuid: &str) -> Result<bool> {
    let lock = Cache::lock(&format!("{name}:claim"), Some(CLAIM_LEASE))?;
    Ok(lock
        .block_with(CLAIM_WAIT, || async {
            let Some(mut claim) = read_claim(name).await? else {
                return Ok(true);
            };
            if claim.latest != uuid {
                return Ok(false);
            }
            claim.since = None;
            set_claim(name, &claim, Ttl::Seconds(300)).await?;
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
