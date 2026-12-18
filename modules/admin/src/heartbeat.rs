//! 只记录实际轮询和调度完成事件。缓存故障不能阻断任务执行。
use openrust::{
    cache::{Cache, Ttl, Value as Cached},
    console::events::CommandFinished,
    contracts::events::{Dispatcher as _, Event, Listener},
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::Application,
    queue::events::Looping,
    support::ProviderResult,
    time::Timestamp,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const SCHEDULE: &str = "admin:heartbeat:schedule";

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
            if let Some(poll) = event.downcast_ref::<Looping>() {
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
    for name in [Looping::NAME, CommandFinished::NAME] {
        dispatcher.listen(name, observer.clone(), Delivery::Sync)?;
    }
    Ok(())
}
