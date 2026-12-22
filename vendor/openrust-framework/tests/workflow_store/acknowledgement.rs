use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};

use openrust::{
    config::{ConfigError, Environment},
    container::Registrar,
    contracts::{
        container::Container as _,
        queue::{Job, Queue},
    },
    database::{Connection, Db},
    queue::{Delay, Payload, QueueError, QueueFuture, QueueManager, QueueResult},
    testing::TestApp,
    time::Timestamp,
    workflow::{self, Status, store::EntryStatus},
};
use serde_json::{Value, json};

use super::{
    DelayedWorkflow, WORKFLOW_QUEUE_MIGRATIONS, only_queued_advance, recovery_preview, run_worker,
    worker_process, workflow_worker_config,
};

pub(super) const CONNECTION: &str = "transport";
const DRIVER: &str = "workflow-transport";

pub(super) fn config(
    root: &Path,
    environment: &Environment,
) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut config = workflow_worker_config(root, environment)?;
    config.get_mut("queue").unwrap()["connections"][CONNECTION] = json!({"driver": DRIVER});
    Ok(config)
}

pub(super) fn register(services: &mut Registrar<'_>, lose_acknowledgement: bool) {
    services
        .queue()
        .extend(DRIVER, move |container, definition| async move {
            let queue = container
                .make::<QueueManager>()?
                .connection(Some("database"))?;
            Ok(Transport {
                name: definition.name().to_owned(),
                queue,
                lose_acknowledgement,
            })
        });
}

struct Transport {
    name: String,
    queue: Arc<dyn Queue>,
    lose_acknowledgement: bool,
}

impl Queue for Transport {
    fn get_connection_name(&self) -> String {
        self.name.clone()
    }

    fn size<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>> {
        self.queue.size(queue)
    }

    fn push<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        self.queue.push(payload, queue)
    }

    fn later<'a>(
        &'a self,
        delay: Delay,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(async move {
            let saved = self.queue.later(delay, payload, queue).await?;
            if self.lose_acknowledgement {
                return Err(QueueError::backend(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "唤醒通知已写入，调用方未收到确认",
                )));
            }
            Ok(saved)
        })
    }

    fn pop<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        self.queue.pop(queue)
    }
}

async fn messages(db: &Connection) -> Vec<Payload> {
    db.table("jobs")
        .order_by("id")
        .pluck::<String>("payload")
        .await
        .unwrap()
        .into_iter()
        .map(|payload| serde_json::from_str(&payload).unwrap())
        .collect()
}

#[tokio::test]
async fn recovery_after_a_lost_wakeup_acknowledgement_consumes_duplicate_notifications() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(config)
            .with_services(|services| register(services, true))
            .with_migrations(WORKFLOW_QUEUE_MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.freeze_time().await.unwrap();
    let (id, db, store) = app
        .app()
        .scope(async {
            (
                DelayedWorkflow
                    .start()
                    .on_connection(CONNECTION)
                    .await
                    .unwrap(),
                Db::connection(None).unwrap(),
                workflow::store().await.unwrap(),
            )
        })
        .await;
    let original = only_queued_advance(&db).await;
    let first = app
        .artisan([
            "queue:work",
            CONNECTION,
            "--queue=workflow",
            "--once",
            "--force",
            "--json",
        ])
        .await;
    first.assert_successful();
    assert!(
        first.stdout.contains("released_after_exception"),
        "{}",
        first.stdout
    );

    let waiting = store.find(id).await.unwrap().unwrap();
    assert_eq!(waiting.status, Status::Waiting);
    let due = waiting.wake_at.unwrap();
    let journal = store.entries(id).await.unwrap();
    assert_eq!(journal.len(), 1);
    let stored = messages(&db).await;
    assert_eq!(stored.len(), 2);
    let retry = stored
        .iter()
        .find(|job| job.uuid() == original.uuid())
        .unwrap();
    assert_eq!(retry.data(), original.data());
    let wakeup = stored
        .iter()
        .find(|job| job.uuid() != original.uuid())
        .unwrap();
    assert_eq!(wakeup.data(), &json!({"run_id": id, "wake_at": due}));
    assert!(recovery_preview(&mut app).await.is_empty());

    app.travel(2).second().await.unwrap();
    assert_eq!(recovery_preview(&mut app).await, [id]);
    assert_eq!(messages(&db).await.len(), 2);
    let recovery = app.artisan(["workflow:recover", "--json"]).await;
    recovery.assert_successful();
    let report: Value = serde_json::from_str(&recovery.stdout).unwrap();
    assert_eq!(report["scheduled"], 1);
    assert_eq!(report["failed_ids"], json!([]));
    let recovered = messages(&db).await;
    assert_eq!(recovered.len(), 3);
    let duplicate = recovered.last().unwrap();
    assert_eq!(duplicate.data(), wakeup.data());
    assert_ne!(duplicate.uuid(), wakeup.uuid());

    // 数据库队列把含小数的到期时间向上取整，独立 Worker 依据持久化时间领取。
    let available_at = db
        .table("jobs")
        .order_by_desc("available_at")
        .value::<i64>("available_at")
        .await
        .unwrap()
        .unwrap();
    let ready_at = due.max(Timestamp::from_second(available_at).unwrap());
    if let Ok(remaining) = Duration::try_from(ready_at.duration_since(Timestamp::now())) {
        tokio::time::sleep(remaining + Duration::from_millis(100)).await;
    }
    let mut completion = None;
    let mut terminal_observations = 0;
    for pending in (0..3).rev() {
        let mut child = worker_process(app.root());
        child.env("WORKFLOW_WAKEUP_ACKNOWLEDGEMENT_FIXTURE", "1");
        run_worker(&mut child).await;
        assert_eq!(db.table("jobs").count().await.unwrap(), pending);
        let run = store.find(id).await.unwrap().unwrap();
        let entries = store.entries(id).await.unwrap();
        // 旧通知先被领取时，运行应保留到期的排期和仍待完成的休眠条目。
        if run.status == Status::Waiting {
            assert!(completion.is_none());
            assert_eq!(run.wake_at, Some(due));
            assert_eq!(entries, journal);
            continue;
        }

        assert_eq!(run.status, Status::Completed);
        assert_eq!(run.output.as_deref(), Some("42"));
        let [entry] = entries.as_slice() else {
            panic!("完成后应保留唯一的休眠条目，实际为 {entries:?}");
        };
        let timestamps = (run.finished_at.unwrap(), entry.finished_at.unwrap());
        assert_eq!(timestamps, *completion.get_or_insert(timestamps));
        let mut expected = journal[0].clone();
        assert_eq!(expected.status, EntryStatus::Pending);
        expected.status = EntryStatus::Completed;
        expected.finished_at = Some(timestamps.1);
        assert_eq!(*entry, expected);
        terminal_observations += 1;
    }
    assert!(terminal_observations >= 2);
    assert!(recovery_preview(&mut app).await.is_empty());
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}
