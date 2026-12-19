//! 只记录实际轮询和调度完成事件。缓存故障不能阻断任务执行。
use openrust::{
    cache::{Cache, Ttl, Value as Cached},
    console::events::{CommandFinished, ScheduleReport},
    contracts::events::{Dispatcher as _, Event, Listener},
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::Application,
    queue::events::{JobFailed, JobProcessed, Looping},
    support::ProviderResult,
    time::Timestamp,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const SCHEDULE: &str = "admin:heartbeat:schedule";
const ROSTER: &str = "admin:workers:v1";

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Worker {
    id: String,
    pub connection: String,
    pub queues: Vec<String>,
    at: i64,
}

pub(super) async fn workers() -> Option<Vec<Worker>> {
    let mut rows: Vec<Worker> = match Cache::get(ROSTER).await.ok()? {
        Some(Cached::Json(v)) => serde_json::from_value(v).ok()?,
        None => Vec::new(),
        _ => return None,
    };
    rows.retain(|r| Timestamp::now().as_second().saturating_sub(r.at) < 86400);
    Some(rows)
}

async fn observe(poll: &Looping) {
    static INSTANCE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        format!(
            "{}-{}",
            std::process::id(),
            Timestamp::now().as_nanosecond()
        )
    });
    let Ok(mut lock) = Cache::lock("admin:workers:update", Some(Duration::from_secs(5))) else {
        return;
    };
    if !matches!(lock.get().await, Ok(true)) {
        return;
    }
    if let Some(mut rows) = workers().await {
        let queues: Vec<_> = poll.queue.split(',').map(String::from).collect();
        rows.retain(|r| {
            r.id != *INSTANCE || r.connection != poll.connection_name || r.queues != queues
        });
        rows.truncate(255);
        rows.insert(
            0,
            Worker {
                id: INSTANCE.clone(),
                connection: poll.connection_name.clone(),
                queues,
                at: Timestamp::now().as_second(),
            },
        );
        let _ = Cache::put(
            ROSTER,
            &Cached::Json(json!(rows)),
            Some(Ttl::Seconds(86400)),
        )
        .await;
    }
    let _ = lock.release().await;
}

pub(super) fn worker(connection: &str, queue: &str) -> String {
    format!(
        "admin:heartbeat:worker:{}:{connection}:{queue}",
        connection.len()
    )
}

pub(super) async fn read(key: &str, window: i64) -> Value {
    let mut data = json!({"status":"unknown","window_seconds":window});
    match Cache::get(key).await {
        Ok(Some(Cached::Json(record))) if record["at"].is_i64() => {
            let age = Timestamp::now()
                .as_second()
                .saturating_sub(record["at"].as_i64().unwrap());
            data["status"] = json!(if age < 0 {
                "clock_skew"
            } else if age <= window {
                "recent"
            } else {
                "stale"
            });
            data["at"] = record["at"].clone();
            if key == SCHEDULE {
                data["exit_code"] = json!(record["exit_code"].as_i64());
                data["duration_ms"] = json!(record["duration_ms"].as_u64());
            }
        }
        Ok(None) => {}
        _ => data["status"] = json!("unavailable"),
    }
    data
}

#[derive(Default)]
struct Observer(Mutex<Option<(String, String, Instant)>>);

impl Listener for Observer {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(run) = event.downcast_ref::<ScheduleReport>() {
                if let Err(error) = crate::history::record(run).await {
                    openrust::report(error);
                }
            } else if let Some(done) = event.downcast_ref::<JobProcessed>() {
                count(&done.connection_name, &done.job.queue, "done").await;
            } else if let Some(failed) = event.downcast_ref::<JobFailed>() {
                count(&failed.connection_name, &failed.job.queue, "failed").await;
                let _ = Cache::put(
                    &format!("admin:attempts:{}", failed.job.payload.uuid()),
                    &Cached::Json(json!(failed.job.attempts)),
                    Some(Ttl::Seconds(30 * 86400)),
                )
                .await;
            } else if let Some(poll) = event.downcast_ref::<Looping>() {
                // 常驻进程可能每秒轮询多次，不为每次空轮询写缓存。
                {
                    let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
                    if last.as_ref().is_some_and(|(connection, queue, at)| {
                        connection == &poll.connection_name
                            && queue == &poll.queue
                            && at.elapsed() < Duration::from_secs(10)
                    }) {
                        return Ok(None);
                    }
                    *last = Some((
                        poll.connection_name.clone(),
                        poll.queue.clone(),
                        Instant::now(),
                    ));
                }
                observe(poll).await;
                let record = Cached::Json(json!({"at":Timestamp::now().as_second()}));
                for queue in poll.queue.split(',') {
                    let _ = Cache::put(
                        &worker(&poll.connection_name, queue),
                        &record,
                        Some(Ttl::Seconds(86400)),
                    )
                    .await;
                }
            } else if let Some(run) = event.downcast_ref::<CommandFinished>()
                && run.command == "schedule:run"
                && !run.input.try_contains_id("manual-id").unwrap_or(false)
            {
                let record = Cached::Json(
                    json!({"at":Timestamp::now().as_second(),"exit_code":run.exit_code,"duration_ms":run.duration.as_millis()}),
                );
                let _ = Cache::put(SCHEDULE, &record, Some(Ttl::Seconds(86400))).await;
            }
            Ok(None)
        })
    }
}

pub(super) async fn register(app: &Application) -> ProviderResult {
    let dispatcher = app.make::<Dispatcher>().await?;
    let observer = Arc::new(Observer::default());
    for name in [
        Looping::NAME,
        CommandFinished::NAME,
        JobProcessed::NAME,
        JobFailed::NAME,
        "console.schedule_report",
    ] {
        dispatcher.listen(name, observer.clone(), Delivery::Sync)?;
    }
    Ok(())
}

async fn count(connection: &str, queue: &str, kind: &str) {
    let minute = Timestamp::now().as_second() / 60;
    let key = format!("{}:{kind}:{minute}", worker(connection, queue));
    if let Ok(false) = Cache::add(&key, &Cached::Json(json!(1)), Some(Ttl::Seconds(7200))).await {
        let _ = Cache::increment(&key, 1).await;
    }
}

pub(super) async fn trend(connection: &str, queue: &str, minutes: i64) -> Value {
    let now = Timestamp::now().as_second() / 60;
    let prefix = worker(connection, queue);
    let keys: Vec<_> = (now - minutes + 1..=now)
        .flat_map(|minute| {
            [
                format!("{prefix}:done:{minute}"),
                format!("{prefix}:failed:{minute}"),
            ]
        })
        .collect();
    let refs: Vec<_> = keys.iter().map(String::as_str).collect();
    let Ok(values) = Cache::many(&refs).await else {
        return Value::Null;
    };
    let value = |v: &Option<Cached>| match v {
        Some(Cached::Json(n)) => n.as_u64(),
        Some(Cached::Bytes(b)) => std::str::from_utf8(b).ok()?.parse().ok(),
        None => None,
    };
    Value::Array(values.as_chunks::<2>().0.iter().enumerate().map(|(i,pair)|json!({"at":(now-minutes+1+i as i64)*60,"done":value(&pair[0]),"failed":value(&pair[1])})).collect())
}
