use std::{
    ffi::OsString,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

use axum::{extract::State, handler::Handler as _};
use openrust::database::eloquent::RelatedCollection;
use openrust::{
    cache::{Ttl, rate_limiting::Limit},
    contracts::{
        container::Container as _,
        database::LostConnectionDetector,
        events::{Event as PayloadEvent, Listener},
        foundation::Application as _,
        http::Kernel as _,
        queue::{Interruptible, JobHandler},
    },
    database::{
        Connection, DatabaseError, DatabaseManager, Db, Value,
        eloquent::{
            Collection, Model, ModelCollectionIdentifier, ModelIdentifier, ModelMetadata,
            ModelState, NamedRelations, QueueablePivot,
            relations::{BelongsToMany, HasMany, MorphToMany, Relation},
        },
    },
    events::{
        Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult, ListenerRegistry,
        ListenerResponse, QueuedListenerOptions,
    },
    foundation::{
        Application,
        configuration::{ReportDecision, Routing},
        events::DiscoverEvents,
        http::Kernel,
    },
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    model::{Created, Updated, model},
    queue::{
        DispatchOptions, JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueManager,
        QueueResult, UniqueJob, WorkerStopReason,
        events::{
            JobAttempted, JobExceptionOccurred, JobFailed, JobInterrupted, JobPopped, JobPopping,
            JobProcessed, JobProcessing, JobReleased, JobReleasedAfterException, JobTimedOut,
            Looping, QueuePaused, QueueResumed, QueuesPaused, QueuesResumed, WorkerIdle,
            WorkerInterrupted, WorkerPausing, WorkerQueuePaused, WorkerQueueResumed,
            WorkerResuming, WorkerStarting, WorkerStopping,
        },
        middleware::{
            ExceptionThrottleLimiter, JobMiddleware, JobNext, RateLimited, Release, Skip,
            ThrottlesExceptions, WithoutOverlapping,
        },
    },
    routing::{Router, RoutingError},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Bus, Context, Event, Queue, RateLimiter},
    },
};
use serde_json::{Value as Json, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
    process::Command,
    time::{sleep, timeout},
};

fn execution(source: impl std::error::Error + Send + Sync + 'static) -> QueueError {
    QueueError::Execution {
        source: std::sync::Arc::new(source),
    }
}

#[derive(Debug)]
struct RetryDenied;

impl std::fmt::Display for RetryDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("queue fixture retry denied")
    }
}

impl std::error::Error for RetryDenied {}

struct Tag;
impl JobMiddleware for Tag {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        next: JobNext<'a>,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            assert!(Context::get("middleware").map_err(execution)?.is_none());
            Context::add("middleware", json!("tagged")).map_err(execution)?;
            next.run(context, payload).await
        })
    }
}

struct QueuedModel(ModelState);

impl Model for QueuedModel {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn new_collection(models: Vec<Self>) -> Collection<Self> {
        Collection::from_entries(
            models
                .into_iter()
                .enumerate()
                .map(|(index, model)| (format!("queued-{index}"), model)),
        )
    }

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata =
            ModelMetadata::new("queued_models").soft_deletes("deleted_at");
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default()
            .nested("children", || HasMany::<Self, Self>::new("id", "parent_id"))
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ModelJob {
    single: ModelIdentifier<QueuedModel>,
    omitted: ModelIdentifier<QueuedModel>,
    missing: ModelIdentifier<QueuedModel>,
    collection: ModelCollectionIdentifier<QueuedModel>,
}

struct RestoreModels;

impl JobHandler for RestoreModels {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let job: ModelJob = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            let restored = job.single.restore().await.map_err(execution)?;
            assert_eq!(restored.get_connection_name(), Some("models"));
            assert_eq!(restored.get_attribute("label"), Some(&"updated".into()));
            assert_eq!(
                restored
                    .get_relation::<RelatedCollection<QueuedModel>>("children")
                    .unwrap()
                    .len(),
                2
            );
            let omitted = job.omitted.restore().await.map_err(execution)?;
            assert!(!omitted.relation_loaded("children"));
            assert!(matches!(
                job.missing.restore().await,
                Err(DatabaseError::ModelNotFound("queued_models"))
            ));
            let collection = job.collection.restore().await.map_err(execution)?;
            assert_eq!(collection.model_keys(), [2.into(), 1.into(), 2.into()]);
            assert_eq!(
                collection.get_by_key("queued-1").unwrap().get_key(),
                Some(&1.into())
            );
            assert_eq!(
                collection.get_by_key("queued-2").unwrap().get_key(),
                Some(&2.into())
            );
            assert!(
                collection
                    .iter()
                    .all(|model| model.relation_loaded("children"))
            );
            let connection = Db::connection(None).map_err(execution)?;
            connection
                .statement(
                    "INSERT INTO receipts (name, value) VALUES ('restored-models', 1)",
                    &[],
                )
                .await
                .map_err(execution)?;
            Ok(())
        })
    }
}

struct QueuedPivot(ModelState);

impl Model for QueuedPivot {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn new_collection(models: Vec<Self>) -> Collection<Self> {
        Collection::from_entries(
            models
                .into_iter()
                .enumerate()
                .map(|(index, model)| (format!("pivot-{index}"), model)),
        )
    }

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("unused_queue_pivot")
            .incrementing(false)
            .timestamps(None, None);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn queueable_pivots() -> Vec<QueueablePivot> {
        vec![
            QUEUE_LINK.queueable_pivot(),
            QUEUE_MORPH_LINK.queueable_pivot(),
        ]
    }
}

const QUEUE_LINK: BelongsToMany<QueuedModel, QueuedModel> =
    BelongsToMany::new("queued_links", "owner_id", "item_id", "id", "id");
const QUEUE_MORPH_LINK: MorphToMany<QueuedModel, QueuedModel> = MorphToMany::new(
    "queued_morph_links",
    "owner_id",
    "item_id",
    "id",
    "id",
    "kind",
    "owner",
);

#[derive(serde::Serialize, serde::Deserialize)]
struct PivotJob {
    single: ModelIdentifier<QueuedPivot>,
    missing: ModelIdentifier<QueuedPivot>,
    morph: ModelIdentifier<QueuedPivot>,
    keyed: ModelIdentifier<QueuedPivot>,
    collection: ModelCollectionIdentifier<QueuedPivot>,
}

struct RestorePivots;

impl JobHandler for RestorePivots {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let job: PivotJob = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            let mut model = job.single.restore_for_job().await?;
            assert_eq!(model.get_table(), "queued_links");
            assert_eq!(model.get_attribute("label"), Some(&"fresh".into()));
            model.set_attribute("label", "saved by worker");
            assert!(model.save().await.map_err(execution)?);
            assert!(
                matches!(job.missing.restore_for_job().await, Err(QueueError::MissingModel(table)) if table == "queued_links")
            );
            let mut morph = job.morph.restore_for_job().await?;
            assert_eq!(morph.get_attribute("kind"), Some(&"owner".into()));
            assert_eq!(morph.get_attribute("label"), Some(&"morph".into()));
            assert!(morph.delete().await.map_err(execution)?);
            let keyed = job.keyed.restore_for_job().await?;
            assert_eq!(keyed.get_key(), Some(&19.into()));
            assert_eq!(keyed.get_table(), "queued_links");
            let mut forged = payload.data()["single"].clone();
            forged["pivot"]["table"] = json!("queued_models");
            let forged: ModelIdentifier<QueuedPivot> =
                serde_json::from_value(forged).map_err(|_| QueueError::InvalidPayload)?;
            assert!(matches!(
                forged.restore().await,
                Err(DatabaseError::InvalidQuery("unregistered queued pivot"))
            ));
            let restored = job.collection.restore().await.map_err(execution)?;
            assert_eq!(restored.len(), 1);
            assert_eq!(
                restored
                    .get_by_key("pivot-0")
                    .unwrap()
                    .get_attribute("label"),
                Some(&"saved by worker".into())
            );
            Db::connection(None)
                .map_err(execution)?
                .statement(
                    "INSERT INTO receipts (name, value) VALUES ('restored-pivots', 1)",
                    &[],
                )
                .await
                .map_err(execution)?;
            Ok(())
        })
    }
}

struct RestoreRequiredModel;

impl JobHandler for RestoreRequiredModel {
    fn unique_job(&self, _: &Payload) -> Option<UniqueJob> {
        Some(UniqueJob {
            id: "required-model".into(),
            ..Default::default()
        })
    }

    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let id: ModelIdentifier<QueuedModel> = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            id.restore_for_job().await?;
            panic!("the required model should be missing")
        })
    }

    fn failed<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        _: &'a Payload,
        _: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        panic!("a job with an unrestorable argument has no failure callback")
    }
}

struct Handler;
impl JobHandler for Handler {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        vec![Arc::new(Tag)]
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            assert_eq!(
                Context::get("trace").map_err(execution)?,
                Some(json!(payload.name()))
            );
            assert_eq!(
                Context::get("hydrated").map_err(execution)?,
                Some(json!(true))
            );
            assert_eq!(
                Context::get("middleware").map_err(execution)?,
                Some(json!("tagged"))
            );
            assert_eq!(
                Context::get_hidden("protected").map_err(execution)?,
                Some(json!("hidden"))
            );
            assert!(Context::get_hidden("secret").map_err(execution)?.is_none());
            assert!(
                Context::get("previous_attempt")
                    .map_err(execution)?
                    .is_none()
            );
            Context::add("previous_attempt", json!(context.attempts())).map_err(execution)?;
            let db = Db::connection(None).map_err(execution)?;
            db.statement(
                "insert into receipts (name, value) values (?, ?)",
                &[payload.name().into(), i64::from(context.attempts()).into()],
            )
            .await
            .map_err(execution)?;
            match payload.name() {
                "timeout" | "retry_timeout" if context.attempts() == 1 => {
                    sleep(Duration::from_secs(10)).await;
                    db.statement("insert into receipts (name, value) values ('late', 1)", &[])
                        .await
                        .map_err(execution)?;
                }
                "mysql_disconnect" if context.attempts() == 1 => {
                    let mut transaction = db.begin_transaction().await.map_err(execution)?;
                    let id = transaction
                        .scalar("SELECT CONNECTION_ID()", &[])
                        .await
                        .map_err(execution)?;
                    let id = match id {
                        Value::Integer(id) => id,
                        Value::Unsigned(id) => i64::try_from(id).unwrap(),
                        _ => panic!("unexpected connection ID"),
                    };
                    println!("lost-mysql:{id}");
                    transaction
                        .scalar("SELECT SLEEP(30)", &[])
                        .await
                        .map_err(execution)?;
                    transaction.commit().await.map_err(execution)?;
                }
                "exception_budget" if context.attempts() > 1 => {
                    return Err(execution(std::io::Error::other("exception budget fixture")));
                }
                "exception_timeout" => sleep(Duration::from_secs(10)).await,
                "policy_type" if context.attempts() == 1 => return Err(execution(RetryDenied)),
                "policy_predicate" if context.attempts() == 1 => {
                    return Err(execution(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "queue fixture invalid payload",
                    )));
                }
                "policy_unmatched" if context.attempts() == 1 => {
                    return Err(execution(std::io::Error::other(
                        "queue fixture temporary failure",
                    )));
                }
                "crash_twice" | "crash_race" | "crash_disabled"
                    if payload.name() != "crash_disabled" || context.attempts() == 1 =>
                {
                    let base = Context::get("crash_fixture_root")
                        .map_err(execution)?
                        .unwrap();
                    let gate = Path::new(base.as_str().unwrap()).join(format!(
                        "{}-{}",
                        payload.name(),
                        context.attempts()
                    ));
                    while !gate.exists() {
                        sleep(Duration::from_millis(20)).await;
                    }
                }
                "crash_release" if context.attempts() == 1 => context.release(Duration::ZERO),
                "crash_timeout" if context.attempts() == 1 => sleep(Duration::from_secs(10)).await,
                "manual_release" | "exception_budget" if context.attempts() == 1 => {
                    context.release(Duration::ZERO);
                }
                "deadline_release" => context.release(Duration::from_secs(2)),
                "deadline_limit" => {
                    use openrust::rate_limit::{Limit, attempt};
                    let limit = Limit::per_minute(1);
                    attempt(payload.uuid(), limit).await.unwrap().unwrap();
                    return Err(execution(
                        attempt(payload.uuid(), limit).await.unwrap().unwrap_err(),
                    ));
                }
                "flaky" | "clock_retry" | "deadline_backoff" | "deadline_before"
                | "deadline_both" | "deadline_relative"
                    if context.attempts() == 1 =>
                {
                    return Err(execution(std::io::Error::other("retryable")));
                }
                "terminal"
                    if db
                        .table("receipts")
                        .r#where("name", "=", "allow")
                        .count_column("*")
                        .await
                        .map_err(execution)?
                        == 0 =>
                {
                    return Err(execution(std::io::Error::other("terminal")));
                }
                "pause_gate" | "restart_gate" | "signal_gate" => {
                    let release = format!("{}_release", payload.name());
                    while db
                        .table("receipts")
                        .r#where("name", "=", release.as_str())
                        .count_column("*")
                        .await
                        .map_err(execution)?
                        == 0
                    {
                        sleep(Duration::from_millis(20)).await;
                    }
                    db.statement(
                        "insert into receipts (name, value) values (?, 1)",
                        &[format!("{}_done", payload.name()).into()],
                    )
                    .await
                    .map_err(execution)?;
                }
                "slow" => {
                    sleep(Duration::from_millis(600)).await;
                    db.statement(
                        "insert into receipts (name, value) values ('slow_done', 1)",
                        &[],
                    )
                    .await
                    .map_err(execution)?;
                }
                _ => {}
            }
            Ok(())
        })
    }

    fn failed<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        error: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            if payload.name().starts_with("deadline_") {
                let reason = match error {
                    QueueError::Execution { source } => source.to_string(),
                    _ => error.to_string(),
                };
                Db::connection(None)
                    .map_err(execution)?
                    .statement(
                        "INSERT INTO receipts (name, value) VALUES (?, ?)",
                        &[
                            format!("{}:{reason}", payload.name()).into(),
                            i64::from(context.attempts()).into(),
                        ],
                    )
                    .await
                    .map_err(execution)?;
            }
            Ok(())
        })
    }
}

#[derive(Default)]
struct InterruptibleHandler(tokio::sync::Notify);

impl JobHandler for InterruptibleHandler {
    fn interruptible(&self) -> Option<&dyn Interruptible> {
        Some(self)
    }

    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        Handler.middleware()
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            Handler.handle(context, payload).await?;
            self.0.notified().await;
            Ok(())
        })
    }
}

impl Interruptible for InterruptibleHandler {
    fn interrupted(&self, signal: i32) -> QueueResult<()> {
        let trace = Context::get("trace").map_err(execution)?.unwrap();
        let kind = trace.as_str().unwrap();
        assert!(matches!(
            kind,
            "interrupt_gate" | "interrupt_timeout" | "interrupt_error"
        ));
        println!("job-interruption:callback:{kind}:{signal}");
        if kind == "interrupt_error" {
            return Err(execution(std::io::Error::other("interrupt-hook-error")));
        }
        self.0.notify_one();
        Ok(())
    }
}

struct JobInterruptListener;

impl Listener for JobInterruptListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<JobInterrupted>()
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(event.job.queue, "default");
            assert_eq!(event.job.attempts, 1);
            assert!(matches!(
                event.connection_name.as_str(),
                "database" | "redis"
            ));
            assert!(!event.job.id.is_empty());
            println!(
                "job-interruption:event:{}:{}",
                event.job.payload.name(),
                event.signal
            );
            Ok(None)
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Invoice(u32);
impl PayloadEvent for Invoice {
    fn name(&self) -> &str {
        "invoice.paid"
    }
}

struct InvoiceListener;
impl Listener for InvoiceListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let invoice = event
                .downcast_ref::<Invoice>()
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(Context::get("trace").unwrap(), Some(json!("invoice")));
            assert_eq!(Context::get("hydrated").unwrap(), Some(json!(true)));
            let db = Db::connection(None).map_err(EventError::Transaction)?;
            db.statement(
                "insert into receipts (name, value) values ('invoice', ?)",
                &[i64::from(invoice.0).into()],
            )
            .await
            .map_err(EventError::Transaction)?;
            Ok(None)
        })
    }
}

struct ControlListener;
impl Listener for ControlListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let value = match event
                .downcast_ref::<QueuePaused>()
                .and_then(|event| event.ttl)
            {
                Some(Ttl::Seconds(seconds)) => seconds,
                _ => 1,
            };
            let (name, value) = if let Some(event) = event.downcast_ref::<WorkerStopping>() {
                if event.reason == WorkerStopReason::MaxMemoryExceeded {
                    assert_eq!(event.status, 12);
                    assert!(event.memory_usage.is_some_and(|memory| memory >= 1.0));
                } else if event.reason == WorkerStopReason::TimedOut {
                    assert_eq!(
                        event.status,
                        i32::from(event.worker_options.timed_out_exit_code)
                    );
                } else {
                    assert_eq!(event.status, 0);
                }
                assert_eq!(
                    event.last_job_processed_at.is_some(),
                    event.jobs_processed > 0
                );
                (
                    format!("stop:{:?}", event.reason),
                    i64::try_from(event.jobs_processed).unwrap(),
                )
            } else if let Some(event) = event.downcast_ref::<WorkerInterrupted>() {
                assert_eq!(event.queue, "default");
                assert!(matches!(
                    event.connection_name.as_str(),
                    "database" | "redis" | "sqs" | "cloud" | "beanstalkd" | "failover"
                ));
                (event.name().to_owned(), i64::from(event.signal))
            } else {
                (event.name().to_owned(), value)
            };
            let db = Db::connection(None).map_err(EventError::Transaction)?;
            db.statement(
                "insert into receipts (name, value) values (?, ?)",
                &[name.into(), value.into()],
            )
            .await
            .map_err(EventError::Transaction)?;
            Ok(None)
        })
    }
}

struct LoopListener {
    attempts: AtomicUsize,
    later: bool,
}

impl Listener for LoopListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Looping>()
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(event.queue, "default");
            let attempt = self.attempts.fetch_add(1, Ordering::Relaxed);
            let mode = std::env::var("QUEUE_WORKER_VETO").unwrap_or_default();
            let veto = !self.later && (mode == "always" || (mode == "once" && attempt == 0));
            let name = if self.later {
                "loop:later"
            } else if veto {
                "loop:veto"
            } else {
                "loop:allowed"
            };
            Db::connection(None)
                .map_err(EventError::Transaction)?
                .statement(
                    "insert into receipts (name, value) values (?, 1)",
                    &[name.into()],
                )
                .await
                .map_err(EventError::Transaction)?;
            Ok(veto.then(|| ListenerResponse::Value(Box::new(false))))
        })
    }
}

struct PopListener;
impl Listener for PopListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let mode = std::env::var("QUEUE_WORKER_POP_EVENT").unwrap();
            let (phase, fail) = if let Some(event) = event.downcast_ref::<JobPopping>() {
                assert_eq!(event.queue.as_deref(), Some("default"));
                assert!(matches!(
                    event.connection_name.as_str(),
                    "database" | "redis"
                ));
                println!("pop-event:before");
                ("before", mode == "before-error")
            } else {
                let event = event
                    .downcast_ref::<JobPopped>()
                    .ok_or(EventError::InvalidPayload)?;
                assert_eq!(event.job.queue, "default");
                assert!(!event.job.id.is_empty());
                assert!(matches!(
                    event.connection_name.as_str(),
                    "database" | "redis"
                ));
                assert_eq!(event.job.payload.name(), "control_default");
                assert_eq!(event.job.attempts, if mode == "retry" { 2 } else { 1 });
                println!("pop-event:after:{}", event.job.attempts);
                ("after", mode == "after-error")
            };
            if fail {
                return Err(EventError::Listener {
                    source: Box::new(std::io::Error::other(format!("pop-event:{phase}-error"))),
                });
            }
            Ok(None)
        })
    }
}

const ATTEMPT_EVENTS: &[&str] = &[
    JobReleased::NAME,
    JobReleasedAfterException::NAME,
    JobTimedOut::NAME,
    JobAttempted::NAME,
];

struct AttemptListener;
impl Listener for AttemptListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            macro_rules! record {
                ($($ty:ty),+ $(,)?) => {
                    $(if let Some(value) = event.downcast_ref::<$ty>() {
                        assert_eq!(value.job.queue, "default");
                        assert!(!value.job.id.is_empty());
                        assert!(matches!(value.connection_name.as_str(), "database" | "redis"));
                        println!("attempt-event:{}:{}:{}", <$ty>::NAME, value.job.payload.name(), value.job.attempts);
                    })+
                };
            }
            record!(
                JobProcessing,
                JobProcessed,
                JobReleased,
                JobExceptionOccurred,
                JobReleasedAfterException,
                JobFailed,
                JobTimedOut,
                JobAttempted,
            );
            if let Some(event) = event.downcast_ref::<JobAttempted>() {
                assert_eq!(event.successful(), event.exception.is_none());
                if event
                    .exception
                    .as_deref()
                    .is_some_and(|e| e.contains("attempt-event:preflight-error"))
                {
                    assert_eq!(event.duration, None);
                } else {
                    assert!(event.duration.is_some_and(|duration| duration >= 0.0));
                }
            }
            if let Some(event) = event.downcast_ref::<JobReleasedAfterException>() {
                assert_eq!(event.backoff, Duration::ZERO);
            }
            if let Some(event) = event.downcast_ref::<JobTimedOut>() {
                assert_eq!(event.timeout, Duration::from_millis(100));
            }
            let mode = std::env::var("QUEUE_WORKER_ATTEMPT_EVENTS").unwrap_or_default();
            let error = match (event.name(), mode.as_str()) {
                (JobProcessing::NAME, "preflight-error") => Some("attempt-event:preflight-error"),
                (JobProcessed::NAME, "processed-error") => Some("attempt-event:processed-error"),
                _ => None,
            };
            if let Some(error) = error {
                return Err(EventError::Listener {
                    source: Box::new(std::io::Error::other(error)),
                });
            }
            Ok(None)
        })
    }
}

#[model(table = "queue_updated_entries")]
struct UpdatedEntry {
    id: i64,
    label: String,
    draft: String,
    updated_at: String,
    #[has_many(foreign_key = "entry_id")]
    notes: openrust::model::HasMany<UpdatedEntryNote>,
}

#[model(table = "queue_updated_entry_notes")]
struct UpdatedEntryNote {
    id: i64,
    entry_id: i64,
}

struct CreatedEntryListener;

impl Listener for CreatedEntryListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Created<UpdatedEntry>>()
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(event.model.label, "创建后修改");
            assert!(!event.model.notes.is_loaded());
            Db::connection(None)
                .map_err(EventError::Transaction)?
                .statement(
                    "insert into receipts (name, value) values (?, ?)",
                    &["模型创建队列".into(), event.model.id.into()],
                )
                .await
                .map_err(EventError::Transaction)?;
            Ok(None)
        })
    }
}

struct UpdatedEntryListener {
    queued: bool,
}

impl Listener for UpdatedEntryListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Updated<UpdatedEntry>>()
                .ok_or(EventError::InvalidPayload)?;
            assert!(event.changes.has(UpdatedEntry::label));
            assert!(!event.changes.has(UpdatedEntry::draft));
            let name = if self.queued {
                assert_eq!(event.model.label, "工作进程重新读取");
                assert_eq!(event.model.draft, "数据库草稿");
                assert!(!event.model.notes.is_loaded());
                assert_eq!(
                    event.changes.columns().collect::<Vec<_>>(),
                    ["label", "updated_at"]
                );
                assert!(
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        event.changes.old(UpdatedEntry::label);
                    }))
                    .is_err()
                );
                "模型更新队列"
            } else {
                assert!(event.model.notes.is_loaded());
                assert_eq!(event.model.draft, "请求内草稿");
                assert_eq!(event.changes.old(UpdatedEntry::draft), "请求内草稿");
                assert_eq!(event.model.label, *event.changes.new(UpdatedEntry::label));
                assert_eq!(event.changes.old(UpdatedEntry::label), "初始值");
                assert!(event.changes.has(UpdatedEntry::updated_at));
                "模型更新同步"
            };
            Db::connection(None)
                .map_err(EventError::Transaction)?
                .statement(
                    "insert into receipts (name, value) values (?, ?)",
                    &[name.into(), event.model.id.into()],
                )
                .await
                .map_err(EventError::Transaction)?;
            Ok(None)
        })
    }
}

fn listeners(registry: &mut ListenerRegistry) -> EventResult<()> {
    for event in [
        QueuePaused::NAME,
        QueueResumed::NAME,
        QueuesPaused::NAME,
        QueuesResumed::NAME,
        WorkerQueuePaused::NAME,
        WorkerQueueResumed::NAME,
        WorkerIdle::NAME,
        WorkerInterrupted::NAME,
        WorkerPausing::NAME,
        WorkerResuming::NAME,
    ] {
        registry.listen(event, Arc::new(ControlListener), Delivery::Sync)?;
    }
    if std::env::var_os("QUEUE_WORKER_POP_EVENT").is_some() {
        for name in [JobPopping::NAME, JobPopped::NAME] {
            registry.listen(name, Arc::new(PopListener), Delivery::Sync)?;
        }
    }
    if std::env::var_os("QUEUE_WORKER_ATTEMPT_EVENTS").is_some() {
        for name in ATTEMPT_EVENTS {
            registry.listen(name, Arc::new(AttemptListener), Delivery::Sync)?;
        }
    }
    registry.listen(
        JobInterrupted::NAME,
        Arc::new(JobInterruptListener),
        Delivery::Sync,
    )?;
    registry.listen(
        Updated::<UpdatedEntry>::event_name(),
        Arc::new(UpdatedEntryListener { queued: false }),
        Delivery::Sync,
    )?;
    registry.listen_queued::<Created<UpdatedEntry>>(
        Created::<UpdatedEntry>::event_name(),
        Arc::new(CreatedEntryListener),
        QueuedListenerOptions {
            listener_id: "entry.created.audit".into(),
            connection: Some("database".into()),
            queue: Some("created-entry".into()),
            ..Default::default()
        },
    )?;
    registry.listen_queued::<Updated<UpdatedEntry>>(
        Updated::<UpdatedEntry>::event_name(),
        Arc::new(UpdatedEntryListener { queued: true }),
        QueuedListenerOptions {
            listener_id: "entry.updated.audit".into(),
            fail_when_missing_models: true,
            connection: Some("database".into()),
            queue: Some("updated-entry".into()),
            delay: None,
            after_commit: None,
        },
    )?;
    registry.listen_queued::<Invoice>(
        "invoice.paid",
        Arc::new(InvoiceListener),
        QueuedListenerOptions {
            listener_id: "invoice.audit".into(),
            fail_when_missing_models: false,
            connection: None,
            queue: None,
            delay: None,
            after_commit: Some(true),
        },
    )
}

struct FixtureLostConnectionDetector;

impl LostConnectionDetector for FixtureLostConnectionDetector {
    fn caused_by_lost_connection(&self, error: &(dyn std::error::Error + 'static)) -> bool {
        let mut current = Some(error);
        while let Some(error) = current {
            if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.to_string() == "retryable")
            {
                return true;
            }
            current = error.source();
        }
        false
    }
}

struct LimitedHandler(&'static str);

fn release_deadline(seconds: u64) -> SystemTime {
    let start = if std::env::var_os("QUEUE_WORKER_FROZEN_RELEASE").is_some() {
        SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000)
    } else {
        SystemTime::now()
    };
    start + Duration::from_secs(seconds)
}

impl JobHandler for LimitedHandler {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        let limiter: Arc<dyn JobMiddleware> = match self.0 {
            "rate_drop" => Arc::new(RateLimited::new("job-drop").dont_release()),
            "rate_unlimited" => Arc::new(RateLimited::new("job-unlimited")),
            "rate_missing" => Arc::new(RateLimited::new("job-missing")),
            #[cfg(feature = "redis")]
            "rate_redis" => Arc::new(
                openrust::queue::middleware::RateLimitedWithRedis::new("job-redis")
                    .connection("default")
                    .dont_release(),
            ),
            // 数据库队列按整秒计时，保证再次领取时已跨过一秒限流窗口。
            _ => Arc::new(RateLimited::new("job-budget").release_after(release_deadline(2))),
        };
        vec![limiter, Arc::new(Tag)]
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Handler.handle(context, payload)
    }
}

struct ThrottledHandler(&'static str);

impl JobHandler for ThrottledHandler {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        let matches_error = |error: &QueueError, suffix| {
            std::error::Error::source(error)
                .is_some_and(|source| source.to_string().ends_with(suffix))
        };
        let throttle = ThrottlesExceptions::new(2, 8)
            .by("remote-service")
            .backoff_when(|_| 1)
            .when(move |error, _| !matches_error(error, "_bypass"))
            .report_when(|_, limiter| {
                match limiter {
                    ExceptionThrottleLimiter::Cache(_) => println!("throttle-cache"),
                    ExceptionThrottleLimiter::Redis {
                        remaining,
                        decays_at,
                    } => {
                        assert!(*remaining > 0);
                        assert!(*decays_at > 0);
                        println!("throttle-redis:{remaining}");
                    }
                }
                true
            })
            .delete_when(move |error| matches_error(error, "_discard"))
            .fail_when(move |error| matches_error(error, "_terminal"));
        #[cfg(not(feature = "redis"))]
        let middleware: Arc<dyn JobMiddleware> = Arc::new(throttle);
        #[cfg(feature = "redis")]
        let middleware: Arc<dyn JobMiddleware> = if self.0.starts_with("throttle_redis_") {
            Arc::new(
                openrust::queue::middleware::ThrottlesExceptionsWithRedis::from(throttle)
                    .connection("default"),
            )
        } else {
            Arc::new(throttle)
        };
        vec![middleware, Arc::new(Tag)]
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            Handler.handle(context, payload).await?;
            if self.0.ends_with("_success") {
                return Ok(());
            }
            Err(execution(std::io::Error::other(self.0)))
        })
    }
}

struct ConditionalHandler {
    name: &'static str,
    gate: PathBuf,
}

impl JobHandler for ConditionalHandler {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        let condition = || {
            println!("conditional-evaluation:{}", self.name);
            self.gate.exists()
        };
        let middleware: Arc<dyn JobMiddleware> = match self.name {
            "conditional_skip_when" => Arc::new(Skip::when(true)),
            "conditional_skip_unless" => Arc::new(Skip::unless(condition)),
            "conditional_run_when" => Arc::new(Skip::when(condition)),
            "conditional_run_unless" => Arc::new(Release::unless(true, Duration::from_secs(2))),
            "conditional_release_zero" => Arc::new(Release::when(|| !condition(), Duration::ZERO)),
            "conditional_release_delayed" => {
                Arc::new(Release::unless(condition, Duration::from_secs(2)))
            }
            _ => unreachable!(),
        };
        vec![middleware, Arc::new(Tag)]
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Handler.handle(context, payload)
    }
}

struct OverlapHandler {
    name: &'static str,
    gate: PathBuf,
}

impl JobHandler for OverlapHandler {
    fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
        let base = WithoutOverlapping::new("resource");
        let shared = || {
            WithoutOverlapping::new("resource")
                .shared()
                .with_prefix("fixture-overlap:")
        };
        let lease = || {
            WithoutOverlapping::new("lease")
                .shared()
                .with_prefix("fixture-overlap:")
        };
        let middleware = match self.name {
            "overlap_holder" | "overlap_after_error" | "overlap_error" => shared(),
            "overlap_deferred" => shared().release_after(release_deadline(3)),
            "overlap_discard" => shared().dont_release(),
            "overlap_isolated" => base.with_prefix("fixture-overlap:"),
            "overlap_other_prefix" => base.shared().with_prefix("fixture-other:"),
            "overlap_lease_holder" => {
                lease().expire_after(SystemTime::now() + Duration::from_secs(2))
            }
            "overlap_lease_probe" => lease().dont_release(),
            _ => unreachable!(),
        };
        vec![Arc::new(middleware), Arc::new(Tag)]
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            Handler.handle(context, payload).await?;
            if matches!(self.name, "overlap_holder" | "overlap_lease_holder") {
                while !self.gate.exists() {
                    sleep(Duration::from_millis(20)).await;
                }
            }
            if self.name == "overlap_error" {
                return Err(execution(std::io::Error::other("overlap fixture error")));
            }
            Ok(())
        })
    }
}

fn control_hook(
    event: &impl PayloadEvent,
) -> EventFuture<'_, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        ControlListener
            .handle(event, &mut EventContext::new())
            .await
    })
}

fn attempt_hook(
    event: &impl PayloadEvent,
) -> EventFuture<'_, EventResult<Option<ListenerResponse>>> {
    Box::pin(async move {
        AttemptListener
            .handle(event, &mut EventContext::new())
            .await
    })
}

struct Providers;
#[cfg(unix)]
struct PauseDatabaseClaim(PathBuf);

#[cfg(unix)]
impl JobHandler for PauseDatabaseClaim {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        _: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(
            async move { std::fs::write(self.0.join("claim-processed"), []).map_err(execution) },
        )
    }
}

#[cfg(unix)]
impl Listener for PauseDatabaseClaim {
    fn handle<'a>(
        &'a self,
        event: &'a dyn PayloadEvent,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let database_claim = event
                .downcast_ref::<openrust::database::events::QueryExecuted>()
                .is_some_and(|query| {
                    query.sql.starts_with("update ")
                        && query.sql.contains("attempts = attempts + 1")
                });
            if database_claim
                || event
                    .downcast_ref::<openrust::queue::events::RedisJobReserved>()
                    .is_some()
            {
                std::fs::write(self.0.join("claim-ready"), []).unwrap();
                while !self.0.join("claim-release").exists() {
                    sleep(Duration::from_millis(10)).await;
                }
            }
            Ok(None)
        })
    }
}

impl ServiceProvider for Providers {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            #[cfg(unix)]
            if std::env::var_os("QUEUE_WORKER_HOLD_DATABASE_CLAIM").is_some() {
                let gate = Arc::new(PauseDatabaseClaim(app.base_path().into()));
                Db::connection(None)?.listen_event(gate.clone())?;
                Queue::register("claim-shutdown", gate)?;
            }
            #[cfg(unix)]
            if std::env::var_os("QUEUE_WORKER_HOLD_REDIS_CLAIM").is_some() {
                use openrust::contracts::events::Dispatcher as _;

                let gate = Arc::new(PauseDatabaseClaim(app.base_path().into()));
                app.container().make::<Dispatcher>()?.listen(
                    openrust::queue::events::RedisJobReserved::NAME,
                    gate.clone(),
                    Delivery::Sync,
                )?;
                Queue::register("claim-shutdown", gate)?;
            }
            #[cfg(unix)]
            if std::env::var_os("QUEUE_WORKER_CLAIM_MARKER").is_some() {
                Queue::register(
                    "claim-shutdown",
                    Arc::new(PauseDatabaseClaim(app.base_path().into())),
                )?;
            }
            if std::env::var_os("QUEUE_WORKER_TEST_CUSTOM_DETECTOR").is_some() {
                app.container()
                    .instance::<dyn LostConnectionDetector>(Arc::new(
                        FixtureLostConnectionDetector,
                    ))?;
            }
            if std::env::var_os("QUEUE_WORKER_DISABLE_POLLING").is_some() {
                Queue::without_interruption_polling()?;
            }
            Queue::register("restore-models", Arc::new(RestoreModels))?;
            Queue::register("restore-pivots", Arc::new(RestorePivots))?;
            Queue::register("restore-required", Arc::new(RestoreRequiredModel))?;
            Queue::starting(control_hook)?;
            Queue::stopping(control_hook)?;
            if std::env::var_os("QUEUE_WORKER_VETO").is_some() {
                for later in [false, true] {
                    let listener = Arc::new(LoopListener {
                        attempts: AtomicUsize::new(0),
                        later,
                    });
                    Queue::looping(move |event| {
                        let listener = listener.clone();
                        Box::pin(
                            async move { listener.handle(event, &mut EventContext::new()).await },
                        )
                    })?;
                }
            }
            if std::env::var_os("QUEUE_WORKER_ATTEMPT_EVENTS").is_some() {
                Queue::before(attempt_hook)?;
                Queue::after(attempt_hook)?;
                Queue::exception_occurred(attempt_hook)?;
                Queue::failing(attempt_hook)?;
                Queue::when_job_runs_longer_than(Duration::from_millis(75), |job, elapsed| {
                    Box::pin(async move {
                        assert!(elapsed > Duration::from_millis(75));
                        println!("long-job:{}:{}", job.payload.name(), job.attempts);
                        Ok(None)
                    })
                })?;
            }
            for name in [
                "flaky",
                "clock_retry",
                "deadline_backoff",
                "deadline_before",
                "deadline_both",
                "deadline_relative",
                "deadline_release",
                "deadline_limit",
                "manual_release",
                "exception_budget",
                "exception_timeout",
                "policy_type",
                "policy_predicate",
                "policy_unmatched",
                "crash_twice",
                "crash_race",
                "crash_disabled",
                "crash_release",
                "crash_timeout",
                "mysql_disconnect",
                "terminal",
                "timeout",
                "retry_timeout",
                "slow",
                "pause_gate",
                "restart_gate",
                "signal_gate",
                "control_default",
                "control_low",
            ] {
                Queue::register(name, Arc::new(Handler))?;
            }
            for name in ["interrupt_gate", "interrupt_timeout", "interrupt_error"] {
                Queue::register(name, Arc::new(InterruptibleHandler::default()))?;
            }
            for name in [
                "rate_alpha",
                "rate_beta",
                "rate_drop",
                "rate_unlimited",
                "rate_missing",
                "rate_redis",
            ] {
                Queue::register(name, Arc::new(LimitedHandler(name)))?;
            }
            for name in [
                "throttle_cache_retry",
                "throttle_cache_success",
                "throttle_cache_blocked",
                "throttle_cache_discard",
                "throttle_cache_terminal",
                "throttle_cache_bypass",
                "throttle_redis_retry",
                "throttle_redis_success",
                "throttle_redis_blocked",
                "throttle_redis_discard",
                "throttle_redis_terminal",
                "throttle_redis_bypass",
            ] {
                Queue::register(name, Arc::new(ThrottledHandler(name)))?;
            }
            for name in [
                "conditional_skip_when",
                "conditional_skip_unless",
                "conditional_run_when",
                "conditional_run_unless",
                "conditional_release_zero",
                "conditional_release_delayed",
            ] {
                Queue::register(
                    name,
                    Arc::new(ConditionalHandler {
                        name,
                        gate: app.base_path().join("conditional.ready"),
                    }),
                )?;
            }
            for name in [
                "overlap_holder",
                "overlap_deferred",
                "overlap_discard",
                "overlap_isolated",
                "overlap_other_prefix",
                "overlap_lease_holder",
                "overlap_lease_probe",
                "overlap_error",
                "overlap_after_error",
            ] {
                Queue::register(
                    name,
                    Arc::new(OverlapHandler {
                        name,
                        gate: app.base_path().join("overlap.ready"),
                    }),
                )?;
            }
            let cache_error = |source| HttpError::Internal {
                source: Box::new(source),
            };
            RateLimiter::r#for("job-budget", |_| Limit::per_minute(0)).map_err(cache_error)?;
            RateLimiter::for_job("job-budget", |job| {
                Limit::per_second(1).by(job.data().as_str().unwrap())
            })
            .map_err(cache_error)?;
            RateLimiter::for_job("job-drop", |_| Limit::per_minute(0)).map_err(cache_error)?;
            RateLimiter::for_job("job-unlimited", |_| Limit::none()).map_err(cache_error)?;
            RateLimiter::for_job("job-redis", |job| {
                vec![
                    Limit::per_minute(1).by(job.data().as_str().unwrap()),
                    Limit::per_minute(2).by("all"),
                ]
            })
            .map_err(cache_error)?;
            Context::dehydrating(|context| context.forget_hidden("secret"))?;
            let crash_root = app.base_path().to_path_buf();
            Context::hydrated(move |context| {
                context.add("hydrated", json!(true));
                context.add("crash_fixture_root", json!(crash_root));
            })?;
            Ok(())
        })
    }
}

fn dispatch(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let kind = request.route("kind").unwrap();
        let trace = if kind == "rollback" { "invoice" } else { kind };
        Context::add("trace", json!(trace)).unwrap();
        Context::add_hidden("secret", json!("remove")).unwrap();
        Context::add_hidden("protected", json!("hidden")).unwrap();
        if matches!(kind, "entry-update" | "entry-update-rollback") {
            let db = Db::connection(None)?;
            let mut entry = UpdatedEntry::query()
                .with(UpdatedEntry::notes)
                .find_or_fail(1)
                .await?;
            let rollback = kind == "entry-update-rollback";
            let result = db
                .transaction_boxed(
                    |_| {
                        let mut entry = entry.clone();
                        entry.draft = "请求内草稿".into();
                        Box::pin(async move {
                            entry.update().label("发布的更新").await?;
                            assert!(entry.is_dirty()?);
                            assert_eq!(Db::table("jobs")?.count().await?, 0);
                            if rollback {
                                return Err(DatabaseError::InvalidQuery("回滚本次更新"));
                            }
                            Ok(())
                        })
                    },
                    1,
                )
                .await;
            if rollback {
                assert!(matches!(
                    result,
                    Err(DatabaseError::InvalidQuery("回滚本次更新"))
                ));
            } else {
                result?;
            }
            entry.refresh().await?;
            if kind == "entry-update" {
                entry.update().label("发布的更新").await?;
                entry.update().label("静默更新").quietly().await?;
                entry
                    .update_values(openrust::database::values! { label: "工作进程重新读取" })
                    .await?;
            }
        } else if matches!(kind, "missing-chain" | "missing-sync") {
            let model = QueuedModel::new_instance(Default::default())?;
            let id = ModelIdentifier::capture(&model)?;
            let jobs = [
                Payload::new("restore-required", id)?.delete_when_missing_models(),
                Payload::new("restore-required", "chain successor must not run")?,
            ];
            let chain = Bus::chain(jobs).on_queue("missing-chain");
            if kind == "missing-sync" {
                chain.on_connection("sync").dispatch().await?;
            } else {
                chain.dispatch().await?;
            }
        } else if kind == "timed_pause" {
            let connection = Queue::connection(None)?;
            let name = connection.get_connection_name();
            Queue::pause_for(&name, "default", Ttl::Seconds(3)).await?;
            assert!(Queue::is_paused(&name, "default").await?);
            assert_eq!(
                Queue::get_paused_queues(&name, &["low", "default"]).await?,
                ["default"]
            );
        } else if matches!(kind, "entry-create" | "entry-create-rollback") {
            let model = UpdatedEntry::query()
                .with(UpdatedEntry::notes)
                .find_or_fail(1)
                .await?;
            assert!(model.notes.is_loaded());
            let mut transaction = Db::begin_transaction().await?;
            Event::dispatch_in_transaction(Created { model }, &mut transaction).await?;
            if kind == "entry-create-rollback" {
                transaction.roll_back(None).await
            } else {
                transaction.commit().await
            }?;
        } else if matches!(kind, "invoice" | "rollback") {
            let mut transaction = Db::begin_transaction().await?;
            Event::dispatch_in_transaction(Invoice(42), &mut transaction).await?;
            if kind == "rollback" {
                transaction.roll_back(None).await
            } else {
                transaction.commit().await
            }?;
        } else {
            let mut payload = if kind.starts_with("rate_") {
                Payload::new(kind, kind)?
            } else {
                Payload::new(kind, ())?
            };
            if matches!(
                kind,
                "timeout" | "retry_timeout" | "interrupt_timeout" | "interrupt_error"
            ) {
                payload = payload.with_options(JobOptions {
                    timeout: Some(Duration::from_millis(
                        if matches!(kind, "timeout" | "retry_timeout") {
                            100
                        } else {
                            250
                        },
                    )),
                    fail_on_timeout: kind != "retry_timeout",
                    ..Default::default()
                });
            }
            if kind.starts_with("deadline_") {
                let deadline = SystemTime::UNIX_EPOCH
                    + Duration::new(
                        2_000_000_002,
                        if kind == "deadline_before" {
                            CLOCK_TICK_NS
                        } else {
                            0
                        },
                    );
                payload = payload.with_options(JobOptions {
                    retry_until: Some(deadline),
                    retry_for: match kind {
                        "deadline_both" => Some(Duration::from_secs(60)),
                        "deadline_relative" => Some(Duration::from_secs(1)),
                        _ => None,
                    },
                    backoff: vec![Duration::from_secs(if kind == "deadline_relative" {
                        1
                    } else {
                        2
                    })],
                    ..Default::default()
                });
            }
            if kind == "clock_retry" {
                payload = payload.with_options(JobOptions {
                    retry_for: Some(Duration::from_millis(1500)),
                    backoff: vec![Duration::from_secs(2)],
                    ..Default::default()
                });
            }
            if matches!(kind, "exception_budget" | "exception_timeout") {
                payload = payload.with_options(JobOptions {
                    max_exceptions: Some(if kind == "exception_budget" { 2 } else { 1 }),
                    timeout: (kind == "exception_timeout").then_some(Duration::from_millis(150)),
                    ..Default::default()
                });
            }
            if kind.starts_with("crash_") {
                payload = payload.with_options(JobOptions {
                    max_exceptions: Some(
                        if matches!(kind, "crash_twice" | "crash_race" | "crash_timeout") {
                            2
                        } else {
                            1
                        },
                    ),
                    count_crashes_as_exceptions: kind != "crash_disabled",
                    timeout: (kind == "crash_timeout").then_some(Duration::from_millis(150)),
                    ..Default::default()
                });
            }
            let options = DispatchOptions {
                connection: kind.starts_with("crash_").then(|| "crash".into()),
                queue: if kind.starts_with("throttle_redis_") {
                    Some("throttle-redis".into())
                } else if kind.starts_with("throttle_cache_") {
                    Some("throttle-cache".into())
                } else if kind.starts_with("conditional_") {
                    Some("conditional".into())
                } else if kind.starts_with("overlap_") {
                    Some("overlap".into())
                } else if kind.starts_with("exception_") {
                    Some("exceptions".into())
                } else if kind.starts_with("crash_") {
                    Some("crashes".into())
                } else if kind.starts_with("policy_") {
                    Some("policy".into())
                } else {
                    (kind == "control_low").then(|| "low".to_owned())
                },
                ..Default::default()
            };
            Queue::dispatch(payload, options, None).await?;
        }
        assert_eq!(
            Context::get_hidden("secret").unwrap(),
            Some(json!("remove"))
        );
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.get("/dispatch/{kind}", dispatch);
    Ok(router)
}

fn application(root: &Path) -> Application {
    Application::configure_at(root.into())
        .with_config(|base, _| {
            let mut config: serde_json::Map<String, Json> =
                serde_json::from_slice(&std::fs::read(base.join("queue-fixture.json")).unwrap())
                    .unwrap();
            if std::env::var_os("QUEUE_WORKER_POP_EVENT").is_some() {
                for driver in ["database", "redis"] {
                    config.get_mut("queue").unwrap()["connections"][driver]["retry_after"] =
                        json!(2);
                }
            }
            if let Some(budget) = std::env::var("QUEUE_WORKER_TEST_MEMORY_BUDGET")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
            {
                config.get_mut("queue").unwrap()["memory_limit"] = json!(budget);
            }
            if let Ok(port) = std::env::var("QUEUE_WORKER_TEST_REDIS_PROXY") {
                config.get_mut("database").unwrap()["redis"]["default"]["port"] =
                    json!(port.parse::<u16>().unwrap());
            }
            if std::env::var_os("QUEUE_WORKER_TEST_CONTINUE_ON_DISCONNECT").is_some() {
                config.get_mut("queue").unwrap()["stop_on_lost_connection"] = json!(false);
            }
            if std::env::var_os("QUEUE_WORKER_TEST_SHORT_LEASE").is_some() {
                for driver in ["database", "redis"] {
                    config.get_mut("queue").unwrap()["connections"][driver]["retry_after"] =
                        json!(2);
                }
            }
            if std::env::var_os("QUEUE_WORKER_TEST_KEEP_ON_TIMEOUT").is_some() {
                config.get_mut("queue").unwrap()["kill_on_timeout"] = json!(false);
            }
            if let Ok(code) = std::env::var("QUEUE_WORKER_TEST_TIMEOUT_EXIT_CODE") {
                config.get_mut("queue").unwrap()["timed_out_exit_code"] =
                    json!(code.parse::<u8>().unwrap());
            }
            Ok(config.into_iter().collect())
        })
        .with_providers(vec![Box::new(Providers)])
        .with_event_manifest(DiscoverEvents::new(&[listeners]))
        .with_exceptions(|exceptions| {
            if std::env::var_os("QUEUE_WORKER_POLICY_DISABLED").is_none() {
                exceptions
                    .dont_retry_when(|exception| {
                        assert!(exception.downcast_ref::<RetryDenied>().is_none());
                        exception
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|error| {
                                error.kind() == std::io::ErrorKind::InvalidData
                                    && error.to_string() == "queue fixture invalid payload"
                            })
                    })
                    .dont_retry::<RetryDenied>();
            }
            exceptions.report::<RetryDenied>(|_| {
                println!("queue-policy:reported");
                ReportDecision::Stop
            });
            exceptions.report::<mysql_async::Error>(|_| {
                println!("lost-report:mysql");
                ReportDecision::Continue
            });
            #[cfg(feature = "redis")]
            exceptions.report::<::redis::RedisError>(|_| {
                println!("lost-report:redis");
                ReportDecision::Continue
            });
            exceptions.report::<std::io::Error>(|error| {
                if error.to_string() == "pop-event:after-error" {
                    println!("pop-event:reported");
                    ReportDecision::Stop
                } else if error.to_string() == "interrupt-hook-error" {
                    println!("job-interruption:reported");
                    ReportDecision::Stop
                } else if error.to_string().starts_with("throttle_") {
                    println!("throttle-report:{error}");
                    ReportDecision::Stop
                } else if error.to_string().starts_with("attempt-event:") {
                    println!("attempt-report:{error}");
                    ReportDecision::Stop
                } else {
                    ReportDecision::Continue
                }
            });
        })
        .with_route_files(Routing::new(routes))
        .create()
}

#[tokio::test]
#[ignore = "Spawned by the worker integration test"]
async fn worker_artisan_fixture() {
    let root = PathBuf::from(std::env::var_os("QUEUE_WORKER_FIXTURE").unwrap());
    let args: Vec<String> =
        serde_json::from_str(&std::env::var("QUEUE_WORKER_ARGS").unwrap()).unwrap();
    let args: Vec<_> = args.into_iter().map(OsString::from).collect();
    let expected = std::env::var("QUEUE_WORKER_EXPECT_EXIT")
        .ok()
        .map_or(0, |status| status.parse().unwrap());
    let mut app = application(&root);
    if let Ok(offset) = std::env::var("QUEUE_WORKER_FROZEN_RELEASE") {
        app.boot().await.unwrap();
        app.make::<openrust::support::DateFactory>()
            .await
            .unwrap()
            .set_test_now(Some(openrust::support::Date::from_utc(
                jiff::Timestamp::from_second(2_000_000_000 + offset.parse::<i64>().unwrap())
                    .unwrap(),
                openrust::support::DateTimezone::UTC,
            )));
    }
    let fake = if std::env::var_os("QUEUE_WORKER_FAKE_POP").is_some() {
        app.boot().await.unwrap();
        Some(
            app.make::<Dispatcher>()
                .await
                .unwrap()
                .fake(&[JobPopping::NAME, JobPopped::NAME]),
        )
    } else {
        None
    };
    let status = app.handle_command(&args).await.unwrap();
    assert_eq!(status, expected);
    if std::env::var_os("QUEUE_WORKER_TEST_REAL_EXIT").is_some() {
        std::process::exit(status);
    }
    if let Some(fake) = fake {
        fake.assert_dispatched_times(JobPopping::NAME, 1)
            .assert_dispatched_times(JobPopped::NAME, 1);
        println!("pop-event:fake");
    }
}

fn artisan(root: &Path, args: &[&str]) -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "worker_artisan_fixture",
            "--ignored",
            "--nocapture",
        ])
        .env("QUEUE_WORKER_FIXTURE", root)
        .env("QUEUE_WORKER_ARGS", serde_json::to_string(args).unwrap())
        .kill_on_drop(true);
    child
}

async fn run(root: &Path, args: &[&str]) -> String {
    run_command(&mut artisan(root, args), args).await
}

async fn run_command(command: &mut Command, args: &[&str]) -> String {
    let output = timeout(Duration::from_secs(12), command.output())
        .await
        .unwrap()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn json_lines(output: &str) -> Vec<Json> {
    output
        .lines()
        .filter_map(|line| line.find('{').map(|offset| &line[offset..]))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

async fn captured_worker_output(worker: &mut tokio::process::Child) -> Vec<Json> {
    let mut stdout = String::new();
    timeout(
        Duration::from_secs(2),
        worker.stdout.take().unwrap().read_to_string(&mut stdout),
    )
    .await
    .unwrap()
    .unwrap();
    json_lines(&stdout)
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn request(address: SocketAddr, kind: &str) {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!("GET /dispatch/{kind} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 204 "), "{response}");
    }).await.unwrap();
}

struct TempRoot(PathBuf);
impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn verify_pivot_restoration(
    root: &Path,
    app: &Application,
    db: &Connection,
    models: &Connection,
    sql_server: bool,
) {
    // The related rows live in the write database for this fixture.
    let writer = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(Some("models::write"))
        .unwrap();
    let mut schema = models.get_schema_builder();
    for table in ["queued_links", "queued_morph_links"] {
        schema.drop_if_exists(table).await.unwrap();
    }
    let identity = if sql_server {
        "BIGINT"
    } else {
        "BIGINT UNIQUE"
    };
    models.statement(&format!("CREATE TABLE queued_links (id {identity}, owner_id BIGINT NOT NULL, item_id BIGINT NOT NULL, label VARCHAR(80), PRIMARY KEY (owner_id, item_id))"), &[]).await.unwrap();
    if sql_server {
        models
            .statement(
                "CREATE UNIQUE INDEX queued_links_id ON queued_links (id) WHERE id IS NOT NULL",
                &[],
            )
            .await
            .unwrap();
    }
    for sql in [
        "CREATE TABLE queued_morph_links (owner_id BIGINT NOT NULL, item_id BIGINT NOT NULL, kind VARCHAR(20) NOT NULL, label VARCHAR(80), PRIMARY KEY (owner_id, item_id, kind))",
        "INSERT INTO queued_links VALUES (NULL,1,2,'old'), (NULL,1,4,'missing'), (19,1,5,'keyed'), (NULL,2,2,'neighbor')",
        "INSERT INTO queued_morph_links VALUES (1,2,'owner','morph'), (1,2,'other','neighbor')",
    ] {
        models.statement(sql, &[]).await.unwrap();
    }
    let owner = QueuedModel::query_on(&writer)
        .without_global_scopes()
        .find_or_fail(1)
        .await
        .unwrap();
    let links = QUEUE_LINK
        .using::<QueuedPivot>()
        .with_pivot(["id", "label"])
        .get_results(&owner)
        .await
        .unwrap();
    let morphs = QUEUE_MORPH_LINK
        .using::<QueuedPivot>()
        .with_pivot(["label"])
        .get_results(&owner)
        .await
        .unwrap();
    let pivot = |id| {
        links
            .iter()
            .find(|link| link.get_key() == Some(&id))
            .unwrap()
            .get_relation::<QueuedPivot>("pivot")
            .unwrap()
    };
    let first = pivot(2.into());
    let missing = pivot(4.into());
    let morph = morphs[0].get_relation::<QueuedPivot>("pivot").unwrap();
    let payload = Payload::new(
        "restore-pivots",
        PivotJob {
            single: ModelIdentifier::capture(first).unwrap(),
            missing: ModelIdentifier::capture(missing).unwrap(),
            morph: ModelIdentifier::capture(morph).unwrap(),
            keyed: ModelIdentifier::capture(pivot(5.into())).unwrap(),
            collection: ModelCollectionIdentifier::capture(&Collection::new(
                [missing, first, first]
                    .map(|pivot| QueuedPivot::from_state(pivot.state().clone()))
                    .into(),
            ))
            .unwrap(),
        },
    )
    .unwrap();
    let manager = app.container().make::<QueueManager>().unwrap();
    manager
        .dispatch(
            payload,
            DispatchOptions {
                queue: Some("pivot-restoration".into()),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    models
        .statement(
            "UPDATE queued_links SET label = 'fresh' WHERE owner_id = 1 AND item_id = 2",
            &[],
        )
        .await
        .unwrap();
    models
        .statement(
            "DELETE FROM queued_links WHERE owner_id = 1 AND item_id = 4",
            &[],
        )
        .await
        .unwrap();
    run(root, &["queue:work", "--queue=pivot-restoration", "--once"]).await;
    assert_eq!(
        db.scalar(
            "SELECT value FROM receipts WHERE name = 'restored-pivots'",
            &[]
        )
        .await
        .unwrap(),
        1.into()
    );
    assert_eq!(
        writer
            .scalar(
                "SELECT label FROM queued_links WHERE owner_id = 2 AND item_id = 2",
                &[]
            )
            .await
            .unwrap(),
        "neighbor".into()
    );
    assert_eq!(
        writer
            .scalar("SELECT kind FROM queued_morph_links", &[])
            .await
            .unwrap(),
        "other".into()
    );
    for table in ["queued_links", "queued_morph_links"] {
        schema.drop_if_exists(table).await.unwrap();
    }
}

async fn verify_model_restoration(
    root: &Path,
    app: &Application,
    db: &Connection,
    sql_server: bool,
) {
    let models = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(Some("models"))
        .unwrap();
    let mut schema = models.get_schema_builder();
    schema.drop_if_exists("queued_models").await.unwrap();
    schema
        .create("queued_models", |table| {
            table.big_integer("id").primary();
            table.big_integer("parent_id").nullable();
            table.string("label", 80);
            table.timestamp("deleted_at", 0).nullable();
        })
        .await
        .unwrap();
    models.statement(
        "INSERT INTO queued_models (id, parent_id, label) VALUES (1,NULL,'original'), (2,NULL,'other'), (3,NULL,'missing'), (4,1,'child')",
        &[],
    ).await.unwrap();
    if root.join("models-reader.sqlite").is_file() {
        let reader = app
            .container()
            .make::<DatabaseManager>()
            .unwrap()
            .connection(Some("models::read"))
            .unwrap();
        reader.statement(
            "CREATE TABLE IF NOT EXISTS queued_models (id BIGINT PRIMARY KEY, parent_id BIGINT, label VARCHAR(80), deleted_at DATETIME)",
            &[],
        ).await.unwrap();
        reader.statement(
            "INSERT INTO queued_models (id, parent_id, label) VALUES (1,NULL,'original'), (2,NULL,'other'), (3,NULL,'missing'), (4,1,'child')",
            &[],
        ).await.unwrap();
    }
    let captured = QueuedModel::query_on(&models)
        .with_paths(&["children"])
        .unwrap()
        .get_collection()
        .await
        .unwrap();
    let single = captured.find_or_fail(&1.into()).unwrap();
    let missing = captured.find_or_fail(&3.into()).unwrap();
    let ordered = [2, 3, 1, 2].map(|id| {
        QueuedModel::from_state(captured.find_or_fail(&id.into()).unwrap().state().clone())
    });
    let payload = Payload::new(
        "restore-models",
        ModelJob {
            single: ModelIdentifier::capture(single).unwrap(),
            omitted: ModelIdentifier::capture(single)
                .unwrap()
                .without_relations(),
            missing: ModelIdentifier::capture(missing).unwrap(),
            collection: ModelCollectionIdentifier::capture(&Collection::new(Vec::from(ordered)))
                .unwrap(),
        },
    )
    .unwrap();
    assert!(!payload.data().to_string().contains("original"));
    app.container()
        .make::<QueueManager>()
        .unwrap()
        .dispatch(
            payload,
            DispatchOptions {
                queue: Some("model-restoration".into()),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    models.statement("UPDATE queued_models SET label = 'updated', deleted_at = '2026-01-01 00:00:00' WHERE id = 1", &[]).await.unwrap();
    models
        .statement("DELETE FROM queued_models WHERE id = 3", &[])
        .await
        .unwrap();
    models
        .statement(
            "INSERT INTO queued_models (id, parent_id, label) VALUES (5,1,'new child')",
            &[],
        )
        .await
        .unwrap();
    if root.join("models-reader.sqlite").is_file() {
        let reader = app
            .container()
            .make::<DatabaseManager>()
            .unwrap()
            .connection(Some("models::read"))
            .unwrap();
        reader
            .statement("UPDATE queued_models SET label = 'stale' WHERE id = 1", &[])
            .await
            .unwrap();
        reader
            .statement(
                "INSERT INTO queued_models (id, parent_id, label) VALUES (5,1,'new child')",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(
            QueuedModel::query_on(&reader)
                .find_or_fail(1)
                .await
                .unwrap()
                .get_attribute("label"),
            Some(&"stale".into())
        );
    }
    run(root, &["queue:work", "--queue=model-restoration", "--once"]).await;
    assert_eq!(
        db.scalar(
            "SELECT value FROM receipts WHERE name = 'restored-models'",
            &[]
        )
        .await
        .unwrap(),
        1.into()
    );
    verify_pivot_restoration(root, app, db, &models, sql_server).await;
    let required = || {
        Payload::new(
            "restore-required",
            ModelIdentifier::capture(missing).unwrap(),
        )
        .unwrap()
        .with_options(JobOptions {
            max_tries: Some(4),
            ..Default::default()
        })
    };
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    let options = || DispatchOptions {
        queue: Some("missing-model".into()),
        ..Default::default()
    };
    manager.dispatch(required(), options(), None).await.unwrap();
    let output = run(
        root,
        &["queue:work", "--queue=missing-model", "--once", "--json"],
    )
    .await;
    assert_eq!(json_lines(&output)[1]["status"], "failed");
    assert_eq!(queue.size(Some("missing-model")).await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
    for _ in 0..2 {
        assert!(matches!(
            manager
                .dispatch(required().delete_when_missing_models(), options(), None)
                .await
                .unwrap(),
            openrust::queue::DispatchResult::Queued(_)
        ));
        run(root, &["queue:work", "--queue=missing-model", "--once"]).await;
        assert_eq!(queue.size(Some("missing-model")).await.unwrap(), 0);
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
    }
    run(root, &["queue:flush"]).await;
    schema.drop_if_exists("queued_models").await.unwrap();
}

async fn prepare_worker_tables(db: &Connection) {
    let mut schema = db.get_schema_builder();
    for table in ["receipts", "jobs", "failed_jobs"] {
        schema.drop_if_exists(table).await.unwrap();
    }
    create_worker_tables(db).await;
}

async fn create_worker_tables(db: &Connection) {
    let mut schema = db.get_schema_builder();
    schema
        .create("receipts", |table| {
            table.string("name", 255);
            table.big_integer("value");
        })
        .await
        .unwrap();
    schema
        .create("jobs", |table| {
            table.id();
            table.string("queue", 255).index();
            table.long_text("payload");
            table.unsigned_integer("attempts");
            table.unsigned_big_integer("reserved_at").nullable();
            table.unsigned_big_integer("available_at");
            table.unsigned_big_integer("created_at");
        })
        .await
        .unwrap();
    schema
        .create("failed_jobs", |table| {
            table.id();
            table.string("uuid", 255).unique();
            table.text("connection");
            table.text("queue");
            table.long_text("payload");
            table.long_text("exception");
            table.timestamp("failed_at", 0);
        })
        .await
        .unwrap();
}

async fn exercise(redis: Option<u16>, database_url: Option<&str>) {
    exercise_with_cluster(redis, database_url, false).await;
}

async fn exercise_with_cluster(redis: Option<u16>, database_url: Option<&str>, cluster: bool) {
    let id = format!("{:016x}", fastrand::u64(..));
    let root = TempRoot(std::env::temp_dir().join(format!("queue-worker-{id}")));
    std::fs::create_dir_all(&root.0).unwrap();
    let default_queue = if redis.is_some() && !cluster {
        "redis"
    } else {
        "database"
    };
    let db_config = database_url.map_or_else(
        || {
            std::fs::File::create(root.0.join("fixture.sqlite")).unwrap();
            json!({"driver":"sqlite", "database":"fixture.sqlite"})
        },
        |url| json!({"url":url}),
    );
    let model_config = database_url.map_or_else(
        || {
            std::fs::File::create(root.0.join("models.sqlite")).unwrap();
            std::fs::File::create(root.0.join("models-reader.sqlite")).unwrap();
            json!({"driver":"sqlite", "database":"models.sqlite", "read":{"database":"models-reader.sqlite"}})
        },
        |url| json!({"url":url}),
    );
    let mut config = json!({
        "app": {"locale": "en"},
        "database": {
            "default": "worker", "connections": {"worker":db_config, "models":model_config},
            "redis": {"options":{"prefix":format!("queue-worker:{id}:")}, "default":{"port":redis.unwrap_or(6379)}}
        },
        "cache": {"default":if redis.is_some() {"redis"} else {"file"},"stores":{"redis":{"driver":"redis"},"file":{"driver":"file","path":"control-cache"}}},
        "queue": {
            "default": default_queue, "output_timezone": "Asia/Shanghai",
            "connections":{"sync":{"driver":"sync"},"database":{"driver":"database","retry_after":30},"redis":{"driver":"redis","retry_after":30,"block_for":0},"crash":{"driver":default_queue,"retry_after":2}},
            "failed":{"driver":"database-uuids","database":"worker","table":"failed_jobs"}
        }
    });
    if cluster {
        config["database"]["redis"]["clusters"] = json!({
            "default": [{"port": redis.unwrap(), "password": "cluster-fixture"}]
        });
        config["database"]["redis"]
            .as_object_mut()
            .unwrap()
            .remove("default");
        config["cache"]["default"] = json!("file");
    }
    std::fs::write(root.0.join("queue-fixture.json"), config.to_string()).unwrap();
    let mut app = application(&root.0);
    app.boot().await.unwrap();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    prepare_worker_tables(&db).await;
    let mut schema = db.get_schema_builder();
    if !cluster && std::env::var_os("TEST_WORKER_CTRL_C_ONLY").is_none() {
        verify_model_restoration(
            &root.0,
            &app,
            &db,
            database_url.is_some_and(|url| url.starts_with("sqlsrv://")),
        )
        .await;
    }
    let (address, server) = serve_dispatch(app).await;
    if cluster {
        verify_job_rate_limits(&root.0, &db, &*queue, address, true).await;
        server.abort();
        return;
    }
    if std::env::var_os("TEST_WORKER_CTRL_C_ONLY").is_none() {
        request(address, "missing-sync").await;
        request(address, "missing-chain").await;
        run(&root.0, &["queue:work", "--queue=missing-chain", "--once"]).await;
        assert_eq!(queue.size(Some("missing-chain")).await.unwrap(), 0);
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);
    }
    #[cfg(windows)]
    if std::env::var_os("TEST_WORKER_CTRL_C_ONLY").is_some() {
        verify_windows_ctrl_c(&root.0, &db, &*queue, address).await;
        server.abort();
        return;
    }
    request(address, "flaky").await;
    let output = run(&root.0, &["queue:work", "--json", "--once", "--tries=2"]).await;
    let rows = json_lines(&output);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["status"], "starting");
    assert_eq!(rows[1]["status"], "released_after_exception");
    assert_eq!(rows[1]["retrying"], true);
    assert_eq!(rows[1]["result"], "released");
    assert_eq!(rows[1]["exception"], "QueueError");
    assert_eq!(rows[1]["attempts"], 1);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    let output = run(&root.0, &["queue:work", "--json", "--once", "--tries=2"]).await;
    let rows = json_lines(&output);
    assert_eq!(rows[1]["status"], "success");
    assert_eq!(rows[1]["attempts"], 2);
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "flaky")
            .count_column("*")
            .await
            .unwrap(),
        2
    );

    request(address, "manual_release").await;
    let output = run(&root.0, &["queue:work", "--json", "--once", "--tries=2"]).await;
    let rows = json_lines(&output);
    assert_eq!(rows[1]["status"], "released");
    assert_eq!(rows[1]["retrying"], false);
    assert_eq!(rows[1]["level"], "info");
    assert_eq!(rows[1]["result"], "released");
    assert!(rows[1].get("exception").is_none());
    run(&root.0, &["queue:work", "--quiet", "--once", "--tries=2"]).await;
    assert_eq!(queue.size(None).await.unwrap(), 0);

    for (job, status) in [("manual_release", "RELEASED"), ("flaky", "RETRYING")] {
        request(address, job).await;
        let args = ["queue:work", "--once", "--tries=2"];
        let first = run(&root.0, &args).await;
        assert!(
            first
                .lines()
                .any(|line| line.contains(job) && line.ends_with(status)),
            "{first}"
        );
        assert_eq!(queue.size(None).await.unwrap(), 1);
        let second = run(&root.0, &args).await;
        assert!(
            second
                .lines()
                .any(|line| line.contains(job) && line.ends_with("DONE")),
            "{second}"
        );
        assert_eq!(queue.size(None).await.unwrap(), 0);
    }

    request(address, "rollback").await;
    assert_eq!(queue.size(None).await.unwrap(), 0);
    request(address, "invoice").await;
    let output = run(&root.0, &["queue:work", "--json", "--stop-when-empty"]).await;
    let rows = json_lines(&output);
    let stop = rows.last().unwrap();
    assert_eq!(stop["reason"], "empty");
    assert_eq!(stop["jobs_processed"], 1);
    assert_eq!(stop["exit_code"], 0);
    assert_eq!(stop["connection"], default_queue);
    assert_eq!(stop["queue"], "default");
    assert!(stop["timestamp"].as_str().unwrap().ends_with("+08:00"));
    assert_eq!(
        db.scalar("select value from receipts where name = 'invoice'", &[])
            .await
            .unwrap(),
        Value::Integer(42)
    );

    request(address, "terminal").await;
    request(address, "timeout").await;
    let args = ["queue:work", "--json", "--stop-when-empty"];
    let output = timeout(
        Duration::from_secs(8),
        artisan(&root.0, &args)
            .env("QUEUE_WORKER_EXPECT_EXIT", "1")
            .env("QUEUE_WORKER_TEST_REAL_EXIT", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let output = String::from_utf8(output.stdout).unwrap();
    let rows = json_lines(&output);
    assert!(
        rows.iter()
            .any(|row| row["job"] == "terminal" && row["status"] == "failed")
    );
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 2);
    assert_eq!(rows.last().unwrap()["reason"], "timed_out");
    assert_eq!(rows.last().unwrap()["exit_code"], 1);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "late")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.scalar(
            r#"select exception from failed_jobs where payload like '%"name":"timeout"%'"#,
            &[]
        )
        .await
        .unwrap(),
        Value::Text("queued job timed out".into())
    );
    let listing = run(&root.0, &["queue:failed", "--json"]).await;
    let data: Vec<Json> = serde_json::from_str(
        listing
            .lines()
            .map(|line| {
                line.strip_prefix("test worker_artisan_fixture ... ")
                    .unwrap_or(line)
            })
            .find(|line| line.starts_with("[{"))
            .unwrap(),
    )
    .unwrap();
    let terminal = data.iter().find(|job| job["name"] == "terminal").unwrap()["id"]
        .as_str()
        .unwrap();
    db.statement(
        "insert into receipts (name, value) values ('allow', 1)",
        &[],
    )
    .await
    .unwrap();
    run(&root.0, &["queue:retry", terminal]).await;
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
    run(&root.0, &["queue:work", "--once"]).await;
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "terminal")
            .r#where("value", "=", 1_i64)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    run(&root.0, &["queue:flush"]).await;
    assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 0);

    #[cfg(unix)]
    {
        request(address, "slow").await;
        let mut worker = artisan(&root.0, &["queue:work", "--json", "--sleep=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        timeout(Duration::from_secs(5), async {
            while db
                .table("receipts")
                .r#where("name", "=", "slow")
                .count_column("*")
                .await
                .unwrap()
                == 0
            {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert!(
            Command::new("kill")
                .arg("-TERM")
                .arg(worker.id().unwrap().to_string())
                .status()
                .await
                .unwrap()
                .success()
        );
        assert!(
            timeout(Duration::from_secs(5), worker.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert_eq!(
            db.table("receipts")
                .r#where("name", "=", "slow_done")
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        assert_eq!(queue.size(None).await.unwrap(), 0);
        let rows = captured_worker_output(&mut worker).await;
        assert_eq!(rows.last().unwrap()["reason"], "interrupted");
        assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    }
    if redis.is_none() && database_url.is_none() {
        let separate = TempRoot(root.0.join("separate-app"));
        std::fs::create_dir_all(&separate.0).unwrap();
        std::fs::write(separate.0.join("queue-fixture.json"), config.to_string()).unwrap();
        let mut other = application(&separate.0);
        other.boot().await.unwrap();
        let dispatcher = other.container().make::<Dispatcher>().unwrap();
        let events = dispatcher.fake(&[QueuePaused::NAME, QueueResumed::NAME]);
        let other_manager = other.container().make::<QueueManager>().unwrap();
        other_manager
            .pause_for(
                "database",
                "default",
                Ttl::Until(SystemTime::now() + Duration::from_secs(30)),
            )
            .await
            .unwrap();
        assert!(
            other_manager
                .is_paused("database", "default")
                .await
                .unwrap()
        );
        assert!(!manager.is_paused("database", "default").await.unwrap());
        other_manager.resume("database", "default").await.unwrap();
        assert!(
            !other_manager
                .is_paused("database", "default")
                .await
                .unwrap()
        );
        assert_eq!(events.dispatched(QueuePaused::NAME).len(), 1);
        assert_eq!(events.dispatched(QueueResumed::NAME).len(), 1);
    }
    verify_worker_control(&root.0, &db, &*queue, address, default_queue).await;
    verify_worker_cadence(&root.0, &db, address, redis.is_some()).await;
    verify_worker_lifecycle(&root.0, &db, &*queue, address).await;
    verify_job_pop_events(&root.0, &db, &*queue, address).await;
    verify_job_attempt_events(&root.0, &db, &*queue, address).await;
    #[cfg(unix)]
    verify_worker_signals(&root.0, &db, &*queue, address).await;
    verify_job_interruption(&root.0, &db, address).await;
    verify_worker_memory(&root.0, &*queue, address).await;
    verify_worker_timeout(&root.0, &*queue, address).await;
    verify_job_rate_limits(&root.0, &db, &*queue, address, redis.is_some()).await;
    verify_conditional_middleware(&root.0, &db, &*queue, address).await;
    verify_job_overlap(&root.0, &db, &*queue, address).await;
    verify_max_exceptions(&root.0, &db, &*queue, address).await;
    verify_stop_retry_policy(&root.0, &db, &*queue, address).await;
    #[cfg(any(unix, windows))]
    verify_crash_exception_count(
        &root.0,
        &db,
        &*manager.connection(Some("crash")).unwrap(),
        address,
    )
    .await;
    verify_exception_throttle(&root.0, &db, &*queue, address, "cache").await;
    if redis.is_some() {
        verify_exception_throttle(&root.0, &db, &*queue, address, "redis").await;
    }
    if database_url.is_none() && redis.is_none() {
        verify_custom_disconnect(&root.0, &*queue, address).await;
    }
    if database_url.is_some_and(|url| url.starts_with("mysql://")) {
        verify_mysql_disconnect(&root.0, &db, &*queue, address).await;
    }
    #[cfg(feature = "redis")]
    if let Some(port) = redis {
        verify_redis_disconnect(&root.0, port, address).await;
    }
    server.abort();
    for table in ["receipts", "jobs", "failed_jobs"] {
        schema.drop_if_exists(table).await.unwrap();
    }
}

async fn verify_worker_control(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
    connection: &str,
) {
    let selected = format!("{connection}:default");
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    let wait_for = |name| async move {
        timeout(Duration::from_secs(6), async {
            while count(name).await == 0 {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
    };
    let release = |name: &'static str| async move {
        db.statement(
            "insert into receipts (name, value) values (?, 1)",
            &[name.into()],
        )
        .await
        .unwrap();
    };
    let once = ["queue:work", "--once"];
    run(root, &["queue:pause", &selected]).await;
    request(address, "control_default").await;
    request(address, "control_low").await;
    run(root, &["queue:pause", "--all"]).await;
    run(root, &["queue:work", "--once", "--queue=default,low"]).await;
    assert_eq!(count("control_low").await, 0);
    run(root, &["queue:resume", "--all"]).await;
    run(root, &["queue:work", "--once", "--queue=default,low"]).await;
    assert_eq!(count("control_low").await, 1);
    assert_eq!(count("control_default").await, 0);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    run(root, &["queue:continue", "default"]).await;
    run(root, &once).await;
    assert_eq!(count("control_default").await, 1);

    request(address, "pause_gate").await;
    request(address, "control_default").await;
    let mut worker = artisan(root, &["queue:work", "--json", "--sleep=1", "--max-jobs=2"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for("pause_gate").await;
    run(root, &["queue:pause", &selected]).await;
    release("pause_gate_release").await;
    wait_for("pause_gate_done").await;
    assert!(
        timeout(Duration::from_millis(1200), worker.wait())
            .await
            .is_err()
    );
    assert_eq!(count("control_default").await, 1);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    run(root, &["queue:resume", &selected]).await;
    assert!(
        timeout(Duration::from_secs(6), worker.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    let rows = captured_worker_output(&mut worker).await;
    assert!(rows.iter().any(|row| row["status"] == "paused"));
    assert!(rows.iter().any(|row| row["status"] == "resumed"));
    assert_eq!(rows.last().unwrap()["reason"], "max_jobs");
    assert_eq!(count("control_default").await, 2);

    request(address, "restart_gate").await;
    request(address, "control_default").await;
    let mut worker = artisan(root, &["queue:work", "--json", "--sleep=1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for("restart_gate").await;
    let broadcast = run(root, &["queue:restart"]).await;
    assert!(broadcast.contains("Broadcasting queue restart signal."));
    release("restart_gate_release").await;
    assert!(
        timeout(Duration::from_secs(6), worker.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    let rows = captured_worker_output(&mut worker).await;
    assert_eq!(rows.last().unwrap()["reason"], "restart_signal");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    assert_eq!(
        db.scalar(
            "select value from receipts where name = ?",
            &[format!("stop:{:?}", WorkerStopReason::ReceivedRestartSignal).into()]
        )
        .await
        .unwrap(),
        Value::Integer(1)
    );
    assert_eq!(count("restart_gate_done").await, 1);
    assert_eq!(count("control_default").await, 2);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    run(root, &once).await;
    assert_eq!(count("control_default").await, 3);
    assert_eq!(queue.size(None).await.unwrap(), 0);
    run(root, &["queue:pause", &selected]).await;
    request(address, "control_default").await;
    let result = timeout(
        Duration::from_secs(6),
        artisan(root, &once)
            .env("QUEUE_WORKER_DISABLE_POLLING", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(count("control_default").await, 4);
    request(address, "control_default").await;
    run(root, &once).await;
    assert_eq!(count("control_default").await, 4);
    run(root, &["queue:resume", &selected]).await;
    run(root, &once).await;
    assert_eq!(count("control_default").await, 5);
    assert_eq!(count(QueuesPaused::NAME).await, 1);
    assert_eq!(count(QueuesResumed::NAME).await, 1);
    assert!(count(QueuePaused::NAME).await >= 3);
    assert!(count(QueueResumed::NAME).await >= 3);
    assert!(count(WorkerQueuePaused::NAME).await >= 1);
    assert!(count(WorkerQueueResumed::NAME).await >= 1);

    let paused = count(WorkerQueuePaused::NAME).await;
    let resumed = count(WorkerQueueResumed::NAME).await;
    request(address, "timed_pause").await;
    request(address, "control_default").await;
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", QueuePaused::NAME)
            .r#where("value", "=", 3)
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    let mut worker = artisan(root, &["queue:work", "--sleep=1", "--max-jobs=1"])
        .spawn()
        .unwrap();
    timeout(Duration::from_secs(2), async {
        while count(WorkerQueuePaused::NAME).await == paused {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(count("control_default").await, 5);
    assert!(
        timeout(Duration::from_secs(7), worker.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert_eq!(count(WorkerQueuePaused::NAME).await, paused + 1);
    assert_eq!(count(WorkerQueueResumed::NAME).await, resumed + 1);
    assert_eq!(count("control_default").await, 6);
    let output = run(
        root,
        &[
            "queue:work",
            "--json",
            "--max-time=1",
            "--stop-when-empty-for=0",
        ],
    )
    .await;
    assert_eq!(json_lines(&output).last().unwrap()["reason"], "max_time");
    let output = run(
        root,
        &["queue:work", "--json", "--quiet", "--stop-when-empty"],
    )
    .await;
    assert!(json_lines(&output).is_empty());
    let output = run(root, &["queue:work", "--stop-when-empty"]).await;
    assert!(output.contains("Worker STOPPED Queue empty"));
}

async fn verify_worker_cadence(
    root: &Path,
    db: &openrust::database::Connection,
    address: SocketAddr,
    redis: bool,
) {
    request(address, "control_default").await;
    request(address, "control_default").await;
    let mut worker = artisan(
        root,
        &[
            "queue:work",
            "--json",
            "--rest=1",
            "--stop-when-empty-for=2",
            "--sleep=30",
        ],
    )
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    let mut lines = BufReader::new(worker.stdout.take().unwrap()).lines();
    let (rows, observed) = timeout(Duration::from_secs(12), async {
        let mut rows = Vec::new();
        let mut observed = Vec::new();
        while let Some(line) = lines.next_line().await.unwrap() {
            for row in json_lines(&line) {
                rows.push(row);
                observed.push(tokio::time::Instant::now());
            }
        }
        assert!(worker.wait().await.unwrap().success());
        (rows, observed)
    })
    .await
    .unwrap();
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert_eq!(rows[0]["status"], "starting");
    assert_eq!(rows[1]["status"], "success");
    assert_eq!(rows[2]["status"], "starting");
    assert_eq!(rows[3]["status"], "success");
    assert_eq!(rows[4]["reason"], "empty_for");
    assert_eq!(rows[4]["jobs_processed"], 2);
    assert!(observed[2] - observed[1] >= Duration::from_millis(950));
    assert!(observed[4] - observed[3] >= Duration::from_millis(1950));
    assert_eq!(
        db.scalar(
            "select value from receipts where name = 'stop:QueueEmptyFor'",
            &[]
        )
        .await
        .unwrap(),
        Value::Integer(2)
    );

    let output = run(
        root,
        &[
            "queue:work",
            "--json",
            "--stop-when-empty",
            "--stop-when-empty-for=30",
        ],
    )
    .await;
    assert_eq!(json_lines(&output).last().unwrap()["reason"], "empty");

    if redis {
        let start = tokio::time::Instant::now();
        let mut worker = artisan(
            root,
            &[
                "queue:work",
                "--json",
                "--stop-when-empty-for=5",
                "--sleep=30",
                "--max-jobs=1",
            ],
        )
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
        sleep(Duration::from_millis(400)).await;
        request(address, "control_default").await;
        assert!(
            timeout(Duration::from_secs(3), worker.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(start.elapsed() < Duration::from_secs(4));
        let rows = captured_worker_output(&mut worker).await;
        assert_eq!(rows.last().unwrap()["reason"], "max_jobs");
        assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    }
}

async fn verify_worker_lifecycle(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    let launch = |args: &[&str], veto: &'static str| {
        let mut command = artisan(root, args);
        command.env("QUEUE_WORKER_VETO", veto);
        async move {
            let output = timeout(Duration::from_secs(6), command.output())
                .await
                .unwrap()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            json_lines(&String::from_utf8(output.stdout).unwrap())
        }
    };
    let starting = count(WorkerStarting::NAME).await;
    let idle = count(WorkerIdle::NAME).await;
    let stopped = count("stop:MaxJobsExceeded").await;
    request(address, "control_default").await;
    let start = tokio::time::Instant::now();
    let rows = launch(
        &["queue:work", "--json", "--max-jobs=1", "--sleep=0"],
        "once",
    )
    .await;
    assert!(start.elapsed() >= Duration::from_millis(950));
    assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    assert_eq!(count("loop:veto").await, 1);
    assert_eq!(count("loop:allowed").await, 1);
    assert_eq!(count("loop:later").await, 1);
    assert_eq!(count(WorkerStarting::NAME).await, starting + 1);
    assert_eq!(count(WorkerIdle::NAME).await, idle);
    assert_eq!(count("stop:MaxJobsExceeded").await, stopped + 1);

    request(address, "control_default").await;
    let rows = launch(
        &["queue:work", "--json", "--max-time=1", "--sleep=0"],
        "always",
    )
    .await;
    assert_eq!(rows.last().unwrap()["reason"], "max_time");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 0);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    assert_eq!(count("loop:later").await, 1);
    assert_eq!(count(WorkerIdle::NAME).await, idle);

    let veto_count = count("loop:veto").await;
    let rows = launch(&["queue:work", "--json", "--once"], "always").await;
    assert_eq!(rows.last().unwrap()["status"], "success");
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(count("loop:veto").await, veto_count);
    assert_eq!(count(WorkerStarting::NAME).await, starting + 2);
    assert_eq!(count("stop:MaxJobsExceeded").await, stopped + 1);

    let rows = launch(&["queue:work", "--json", "--stop-when-empty"], "allow").await;
    assert_eq!(rows.last().unwrap()["reason"], "empty");
    assert_eq!(count(WorkerIdle::NAME).await, idle + 1);
    assert_eq!(count(WorkerStarting::NAME).await, starting + 3);

    request(address, "control_default").await;
    let veto_count = count("loop:veto").await;
    let mut worker = artisan(
        root,
        &["queue:work", "--json", "--stop-when-empty", "--sleep=3"],
    )
    .env("QUEUE_WORKER_VETO", "always")
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();
    timeout(Duration::from_secs(5), async {
        while count("loop:veto").await == veto_count {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    run(root, &["queue:restart"]).await;
    assert!(
        timeout(Duration::from_secs(6), worker.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    let rows = captured_worker_output(&mut worker).await;
    assert_eq!(rows.last().unwrap()["reason"], "restart_signal");
    assert_eq!(queue.size(None).await.unwrap(), 1);
    launch(&["queue:work", "--json", "--once"], "always").await;
    assert_eq!(queue.size(None).await.unwrap(), 0);
}

async fn verify_job_pop_events(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let processed = || async {
        db.table("receipts")
            .r#where("name", "=", "control_default")
            .count_column("*")
            .await
            .unwrap()
    };
    let launch = |mode: &'static str, status: &'static str| async move {
        let output = timeout(
            Duration::from_secs(8),
            artisan(root, &["queue:work", "--json", "--once", "--tries=2"])
                .env("QUEUE_WORKER_POP_EVENT", mode)
                .env("QUEUE_WORKER_EXPECT_EXIT", status)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let count = processed().await;
    let empty = launch("normal", "0").await;
    assert!(empty.contains("pop-event:before"));
    assert!(!empty.contains("pop-event:after"));

    request(address, "control_default").await;
    let before = launch("before-error", "1").await;
    assert!(before.contains("pop-event:before"));
    assert!(!before.contains("pop-event:after"));
    assert_eq!(queue.size(None).await.unwrap(), 1);
    assert_eq!(processed().await, count);

    let after = launch("after-error", "0").await;
    assert!(after.find("pop-event:before").unwrap() < after.find("pop-event:after:1").unwrap());
    assert!(after.contains("pop-event:reported"));
    assert!(json_lines(&after).is_empty());
    assert_eq!(processed().await, count);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    assert!(queue.pop_now(None).await.unwrap().is_none());

    let retry = timeout(Duration::from_secs(6), async {
        loop {
            let retry = launch("retry", "0").await;
            if retry.contains("pop-event:after:") {
                break retry;
            }
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("两秒租约到期后应能再次领取任务");
    assert!(
        retry.find("pop-event:after:2").unwrap() < retry.find(r#""status":"starting""#).unwrap()
    );
    assert_eq!(json_lines(&retry).last().unwrap()["status"], "success");
    assert_eq!(processed().await, count + 1);
    assert_eq!(queue.size(None).await.unwrap(), 0);

    request(address, "control_default").await;
    let output = timeout(
        Duration::from_secs(8),
        artisan(root, &["queue:work", "--once"])
            .env("QUEUE_WORKER_FAKE_POP", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("pop-event:fake")
    );
    assert_eq!(processed().await, count + 2);
}

async fn verify_job_attempt_events(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let launch = |kind: &'static str, attempt, mode: &'static str, tries: &'static str| async move {
        let output = timeout(
            Duration::from_secs(8),
            artisan(root, &["queue:work", "--json", "--once", tries])
                .env("QUEUE_WORKER_ATTEMPT_EVENTS", mode)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        if mode.ends_with("-error") {
            let report = format!("attempt-report:attempt-event:{mode}");
            let expected = usize::from(mode != "preflight-error");
            assert_eq!(stdout.matches(&report).count(), expected, "{stdout}");
        }
        if kind == "timeout" {
            assert!(stdout.contains("long-job:timeout:1"), "{stdout}");
        }
        if mode == "preflight-error" {
            assert!(!stdout.contains("long-job:"), "{stdout}");
        }
        let suffix = format!(":{kind}:{attempt}");
        stdout
            .lines()
            .filter_map(|line| {
                line.strip_prefix("attempt-event:")?
                    .strip_suffix(&suffix)
                    .map(str::to_owned)
            })
            .collect::<Vec<_>>()
    };
    request(address, "manual_release").await;
    assert_eq!(
        launch("manual_release", 1, "normal", "--tries=2").await,
        [
            "JobProcessing",
            "JobProcessed",
            "JobReleased",
            "JobAttempted"
        ]
    );
    assert_eq!(
        launch("manual_release", 2, "normal", "--tries=2").await,
        ["JobProcessing", "JobProcessed", "JobAttempted"]
    );

    request(address, "flaky").await;
    assert_eq!(
        launch("flaky", 1, "normal", "--tries=2").await,
        [
            "JobProcessing",
            "JobExceptionOccurred",
            "JobReleasedAfterException",
            "JobAttempted"
        ]
    );
    assert_eq!(
        launch("flaky", 2, "normal", "--tries=2").await,
        ["JobProcessing", "JobProcessed", "JobAttempted"]
    );

    request(address, "flaky").await;
    assert_eq!(
        launch("flaky", 1, "normal", "--tries=1").await,
        [
            "JobProcessing",
            "JobFailed",
            "JobExceptionOccurred",
            "JobAttempted"
        ]
    );

    request(address, "timeout").await;
    assert_eq!(
        launch("timeout", 1, "normal", "--tries=2").await,
        [
            "JobProcessing",
            "JobFailed",
            "JobTimedOut",
            "JobExceptionOccurred",
            "JobAttempted"
        ]
    );

    let count = || async {
        db.table("receipts")
            .r#where("name", "=", "control_default")
            .count_column("*")
            .await
            .unwrap()
    };
    let before = count().await;
    request(address, "control_default").await;
    assert_eq!(
        launch("control_default", 1, "preflight-error", "--tries=2").await,
        [
            "JobProcessing",
            "JobExceptionOccurred",
            "JobReleasedAfterException",
            "JobAttempted"
        ]
    );
    assert_eq!(count().await, before);
    assert_eq!(
        launch("control_default", 2, "normal", "--tries=2").await,
        ["JobProcessing", "JobProcessed", "JobAttempted"]
    );
    assert_eq!(count().await, before + 1);

    request(address, "control_default").await;
    assert_eq!(
        launch("control_default", 1, "processed-error", "--tries=2").await,
        ["JobProcessing", "JobProcessed", "JobAttempted"],
    );
    assert_eq!(count().await, before + 2);
    assert_eq!(queue.size(None).await.unwrap(), 0);
}

#[cfg(unix)]
async fn verify_worker_signals(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    async fn wait_for(db: &openrust::database::Connection, name: &str) {
        timeout(Duration::from_secs(5), async {
            while db
                .table("receipts")
                .r#where("name", "=", name)
                .count_column("*")
                .await
                .unwrap()
                == 0
            {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("missing receipt {name}"));
    }
    fn send(worker: &tokio::process::Child, signal: rustix::process::Signal) {
        let pid = rustix::process::Pid::from_raw(worker.id().unwrap().try_into().unwrap()).unwrap();
        rustix::process::kill_process(pid, signal).unwrap();
    }

    use rustix::process::Signal;
    request(address, "signal_gate").await;
    let mut worker = artisan(root, &["queue:work", "--json", "--sleep=1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for(db, "signal_gate").await;
    send(&worker, Signal::USR2);
    wait_for(db, WorkerPausing::NAME).await;
    request(address, "control_default").await;
    db.statement(
        "insert into receipts (name, value) values ('signal_gate_release', 1)",
        &[],
    )
    .await
    .unwrap();
    wait_for(db, "signal_gate_done").await;
    sleep(Duration::from_millis(250)).await;
    assert_eq!(queue.size(None).await.unwrap(), 1);
    send(&worker, Signal::CONT);
    wait_for(db, WorkerResuming::NAME).await;
    timeout(Duration::from_secs(5), async {
        while queue.size(None).await.unwrap() > 0 {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();

    send(&worker, Signal::QUIT);
    assert!(
        timeout(Duration::from_secs(5), worker.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    let rows = captured_worker_output(&mut worker).await;
    assert_eq!(rows.last().unwrap()["reason"], "interrupted");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 2);
    let starts = || async {
        db.table("receipts")
            .r#where("name", "=", WorkerStarting::NAME)
            .count_column("*")
            .await
            .unwrap()
    };
    let before = starts().await;
    let mut idle = artisan(root, &["queue:work", "--json", "--sleep=1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    timeout(Duration::from_secs(5), async {
        while starts().await == before {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    send(&idle, Signal::INT);
    assert!(
        timeout(Duration::from_secs(5), idle.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    let rows = captured_worker_output(&mut idle).await;
    assert_eq!(rows.last().unwrap()["reason"], "interrupted");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 0);

    for signal in [Signal::TERM, Signal::QUIT, Signal::INT] {
        assert_eq!(
            db.table("receipts")
                .r#where("name", "=", WorkerInterrupted::NAME)
                .r#where("value", "=", i64::from(signal.as_raw()))
                .count_column("*")
                .await
                .unwrap(),
            1,
        );
    }
}

async fn verify_job_interruption(
    root: &Path,
    db: &openrust::database::Connection,
    address: SocketAddr,
) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process};
        request(address, "interrupt_gate").await;
        let mut worker = artisan(root, &["queue:work", "--json", "--sleep=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        timeout(Duration::from_secs(5), async {
            while db
                .table("receipts")
                .r#where("name", "=", "interrupt_gate")
                .count_column("*")
                .await
                .unwrap()
                == 0
            {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let pid = Pid::from_raw(worker.id().unwrap().try_into().unwrap()).unwrap();
        kill_process(pid, Signal::TERM).unwrap();
        assert!(
            timeout(Duration::from_secs(5), worker.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        let mut out = String::new();
        worker
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut out)
            .await
            .unwrap();
        let signal = Signal::TERM.as_raw();
        let callback = out
            .find(&format!(
                "job-interruption:callback:interrupt_gate:{signal}"
            ))
            .unwrap();
        let event = out
            .find(&format!("job-interruption:event:interrupt_gate:{signal}"))
            .unwrap();
        assert!(callback < event, "{out}");
        let rows = json_lines(&out);
        assert_eq!(rows[1]["status"], "success");
        assert_eq!(rows.last().unwrap()["reason"], "interrupted");
    }
    #[cfg(unix)]
    let alarm = rustix::process::Signal::ALARM.as_raw();
    #[cfg(not(unix))]
    let alarm = 14;
    let before = db.table("failed_jobs").count_column("*").await.unwrap();
    for kind in ["interrupt_timeout", "interrupt_error"] {
        request(address, kind).await;
        let out = run(root, &["queue:work", "--json", "--once", "--tries=2"]).await;
        assert!(
            out.contains(&format!("job-interruption:callback:{kind}:{alarm}")),
            "{out}"
        );
        assert_eq!(
            out.contains(&format!("job-interruption:event:{kind}:{alarm}")),
            kind == "interrupt_timeout",
            "{out}",
        );
        assert_eq!(
            out.contains("job-interruption:reported"),
            kind == "interrupt_error",
            "{out}"
        );
        assert_eq!(json_lines(&out)[1]["status"], "failed");
    }
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        before + 2
    );
}

async fn verify_worker_memory(
    root: &Path,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let launch = |limit: &'static str, budget: Option<&'static str>, expected: &'static str| async move {
        let mut command = artisan(root, &["queue:work", "--json", "--stop-when-empty", limit]);
        command.env("QUEUE_WORKER_EXPECT_EXIT", expected);
        if let Some(budget) = budget {
            command.env("QUEUE_WORKER_TEST_MEMORY_BUDGET", budget);
        }
        let output = timeout(Duration::from_secs(8), command.output())
            .await
            .unwrap()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        format!(
            "{}{}",
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap()
        )
    };
    request(address, "control_default").await;
    request(address, "control_default").await;
    let output = launch("--memory=1", None, "12").await;
    let rows = json_lines(&output);
    let stop = rows.last().unwrap();
    assert_eq!(stop["reason"], "memory");
    assert_eq!(stop["exit_code"], 12);
    assert_eq!(stop["level"], "warning");
    assert_eq!(stop["jobs_processed"], 1);
    assert!(stop["memory"].as_f64().unwrap() >= 1.0);
    assert_eq!(queue.size(None).await.unwrap(), 1);

    let once = run(root, &["queue:work", "--json", "--once", "--memory=1"]).await;
    assert_eq!(json_lines(&once).last().unwrap()["status"], "success");
    assert_eq!(queue.size(None).await.unwrap(), 0);

    let output = launch("--memory=50%", Some("2"), "12").await;
    let rows = json_lines(&output);
    assert_eq!(rows.last().unwrap()["reason"], "memory");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 0);

    let output = launch("--memory=50%", None, "1").await;
    assert!(output.contains("queue.memory_limit"), "{output}");
    let output = launch("--memory=NaN%", Some("2"), "1").await;
    assert!(output.contains("finite percentage"), "{output}");
    for limit in ["--memory=0", "--memory=-1"] {
        let output = launch(limit, None, "0").await;
        let rows = json_lines(&output);
        assert_eq!(rows.last().unwrap()["reason"], "empty");
        assert!(rows.last().unwrap()["memory"].as_f64().unwrap() > 0.0);
    }
}

async fn verify_worker_timeout(
    root: &Path,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let args = ["queue:work", "--json", "--stop-when-empty", "--tries=2"];
    request(address, "retry_timeout").await;
    request(address, "control_default").await;
    let output = timeout(
        Duration::from_secs(8),
        artisan(root, &args)
            .env("QUEUE_WORKER_TEST_SHORT_LEASE", "1")
            .env("QUEUE_WORKER_ATTEMPT_EVENTS", "observe")
            .env("QUEUE_WORKER_TEST_TIMEOUT_EXIT_CODE", "124")
            .env("QUEUE_WORKER_EXPECT_EXIT", "124")
            .env("QUEUE_WORKER_TEST_REAL_EXIT", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(output.status.code(), Some(124), "{output:?}");
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        out.contains("attempt-event:JobTimedOut:retry_timeout:1"),
        "{out}"
    );
    assert!(
        !out.contains("attempt-event:JobAttempted:retry_timeout:1"),
        "{out}"
    );
    assert!(
        !out.contains("attempt-event:JobReleasedAfterException:retry_timeout:1"),
        "{out}"
    );
    let rows = json_lines(&out);
    assert_eq!(rows[1]["status"], "timed_out");
    assert!(rows[1].get("result").is_none());
    assert_eq!(rows.last().unwrap()["reason"], "timed_out");
    assert_eq!(rows.last().unwrap()["exit_code"], 124);
    assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    assert_eq!(queue.size(None).await.unwrap(), 2);
    let next = run(root, &["queue:work", "--json", "--once"]).await;
    assert_eq!(json_lines(&next).last().unwrap()["job"], "control_default");
    assert_eq!(queue.size(None).await.unwrap(), 1);

    let output = timeout(
        Duration::from_secs(8),
        artisan(
            root,
            &[
                "queue:work",
                "--json",
                "--stop-when-empty-for=5",
                "--sleep=1",
                "--max-jobs=1",
                "--tries=2",
            ],
        )
        .env("QUEUE_WORKER_TEST_SHORT_LEASE", "1")
        .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let out = String::from_utf8(output.stdout).unwrap();
    assert!(
        json_lines(&out)
            .iter()
            .any(|row| row["job"] == "retry_timeout"
                && row["attempts"] == 2
                && row["status"] == "success"),
        "{out}"
    );
    assert_eq!(queue.size(None).await.unwrap(), 0);

    request(address, "retry_timeout").await;
    let output = timeout(
        Duration::from_secs(8),
        artisan(root, &args)
            .env("QUEUE_WORKER_TEST_KEEP_ON_TIMEOUT", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let out = String::from_utf8(output.stdout).unwrap();
    let rows = json_lines(&out);
    assert!(
        rows.iter()
            .any(|row| row["status"] == "released_after_exception")
    );
    assert_eq!(rows.last().unwrap()["reason"], "empty");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 2);
    assert_eq!(queue.size(None).await.unwrap(), 0);
}

async fn verify_job_rate_limits(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
    redis: bool,
) {
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    for kind in [
        "rate_alpha",
        "rate_alpha",
        "rate_beta",
        "rate_drop",
        "rate_unlimited",
        "rate_missing",
    ] {
        request(address, kind).await;
    }
    let args = [
        "queue:work",
        "--json",
        "--stop-when-empty",
        "--max-jobs=6",
        "--tries=3",
    ];
    let output = if !redis && db.get_driver_name() == "sqlite" {
        let output = run_command(
            artisan(root, &args).env("QUEUE_WORKER_FROZEN_RELEASE", "0"),
            &args,
        )
        .await;
        assert_eq!(db.scalar("SELECT available_at - created_at FROM jobs WHERE attempts = 1 AND reserved_at IS NULL AND queue = 'default'", &[]).await.unwrap(), Value::Integer(2));
        output
    } else {
        run(root, &args).await
    };
    let rows = json_lines(&output);
    assert!(
        rows.iter()
            .any(|row| row["job"] == "rate_alpha" && row["result"] == "released")
    );
    assert_eq!(count("rate_alpha").await, 1);
    assert_eq!(count("rate_beta").await, 1);
    assert_eq!(count("rate_drop").await, 0);
    assert_eq!(count("rate_unlimited").await, 1);
    assert_eq!(count("rate_missing").await, 1);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    let retry_args = [
        "queue:work",
        "--json",
        "--stop-when-empty-for=5",
        "--sleep=1",
        "--max-jobs=1",
        "--tries=3",
    ];
    let mut command = artisan(root, &retry_args);
    if !redis && db.get_driver_name() == "sqlite" {
        command.env("QUEUE_WORKER_FROZEN_RELEASE", "2");
    }
    let retry = run_command(&mut command, &retry_args).await;
    assert!(
        json_lines(&retry)
            .iter()
            .any(|row| row["job"] == "rate_alpha"
                && row["attempts"] == 2
                && row["status"] == "success"),
        "{retry}"
    );
    assert_eq!(count("rate_alpha").await, 2);
    assert_eq!(queue.size(None).await.unwrap(), 0);

    if redis {
        request(address, "rate_redis").await;
        request(address, "rate_redis").await;
        let args = ["queue:work", "--json", "--once", "--tries=2"];
        tokio::join!(run(root, &args), run(root, &args));
        assert_eq!(count("rate_redis").await, 1);
        assert_eq!(queue.size(None).await.unwrap(), 0);
    }
}

#[cfg(any(unix, windows))]
async fn verify_crash_exception_count(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    async fn terminate(worker: &mut tokio::process::Child) {
        worker.kill().await.unwrap();
        let status = worker.wait().await.unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(status.signal(), Some(9));
        }
        #[cfg(windows)]
        assert_eq!(status.code(), Some(1));
    }

    let args = [
        "queue:work",
        "crash",
        "--json",
        "--queue=crashes",
        "--once",
        "--tries=0",
    ];
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    let start = |kind, attempts, expected| async move {
        let worker = artisan(root, &args)
            .env("QUEUE_WORKER_EXPECT_EXIT", expected)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        timeout(Duration::from_secs(5), async {
            while count(kind).await < attempts {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        worker
    };
    let failed_before = db.table("failed_jobs").count_column("*").await.unwrap();
    request(address, "crash_twice").await;
    for attempts in 1..=2 {
        let mut worker = start("crash_twice", attempts, "0").await;
        terminate(&mut worker).await;
        sleep(Duration::from_secs(3)).await;
    }
    let out = run(root, &args).await;
    assert_eq!(
        json_lines(&out).last().unwrap()["status"],
        "failed",
        "{out}"
    );
    assert_eq!(count("crash_twice").await, 2);

    request(address, "crash_race").await;
    let mut first = start("crash_race", 1, "1").await;
    sleep(Duration::from_secs(3)).await;
    let mut second = start("crash_race", 2, "0").await;
    std::fs::write(root.join("crash_race-1"), []).unwrap();
    assert!(
        timeout(Duration::from_secs(5), first.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    terminate(&mut second).await;
    sleep(Duration::from_secs(3)).await;
    let out = run(root, &args).await;
    assert_eq!(
        json_lines(&out).last().unwrap()["status"],
        "failed",
        "{out}"
    );
    assert_eq!(count("crash_race").await, 2);

    request(address, "crash_disabled").await;
    let mut worker = start("crash_disabled", 1, "0").await;
    terminate(&mut worker).await;
    sleep(Duration::from_secs(3)).await;
    let out = run(root, &args).await;
    assert_eq!(
        json_lines(&out).last().unwrap()["status"],
        "success",
        "{out}"
    );
    assert_eq!(count("crash_disabled").await, 2);

    for kind in ["crash_release", "crash_timeout"] {
        request(address, kind).await;
        let first = run(root, &args).await;
        assert_eq!(
            json_lines(&first).last().unwrap()["result"],
            "released",
            "{first}"
        );
        let second = run(root, &args).await;
        assert_eq!(
            json_lines(&second).last().unwrap()["status"],
            "success",
            "{second}"
        );
        assert_eq!(count(kind).await, 2);
    }
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        failed_before + 2
    );
    assert_eq!(queue.size(Some("crashes")).await.unwrap(), 0);
}

async fn verify_stop_retry_policy(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let args = [
        "queue:work",
        "--json",
        "--queue=policy",
        "--once",
        "--tries=0",
    ];
    let failed_before = db.table("failed_jobs").count_column("*").await.unwrap();
    for kind in ["policy_type", "policy_predicate"] {
        request(address, kind).await;
        let out = run(root, &args).await;
        let rows = json_lines(&out);
        assert_eq!(rows.last().unwrap()["status"], "failed", "{out}");
        assert_eq!(rows.last().unwrap()["attempts"], 1, "{out}");
        if kind == "policy_type" {
            assert!(out.contains("queue-policy:reported"), "{out}");
        }
    }
    request(address, "policy_unmatched").await;
    let first = run(root, &args).await;
    assert_eq!(json_lines(&first).last().unwrap()["retrying"], true);
    assert_eq!(
        json_lines(&first).last().unwrap()["status"],
        "released_after_exception"
    );
    let second = run(root, &args).await;
    assert_eq!(json_lines(&second).last().unwrap()["status"], "success");

    request(address, "policy_type").await;
    let alternate_app = timeout(
        Duration::from_secs(8),
        artisan(root, &args)
            .env("QUEUE_WORKER_POLICY_DISABLED", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(alternate_app.status.success(), "{alternate_app:?}");
    let out = String::from_utf8(alternate_app.stdout).unwrap();
    assert!(!out.contains("queue-policy:reported"), "{out}");
    assert_eq!(json_lines(&out).last().unwrap()["retrying"], true);
    assert_eq!(
        json_lines(&out).last().unwrap()["status"],
        "released_after_exception",
        "{out}"
    );
    let out = run(root, &args).await;
    assert_eq!(
        json_lines(&out).last().unwrap()["status"],
        "success",
        "{out}"
    );
    assert_eq!(json_lines(&out).last().unwrap()["attempts"], 2, "{out}");
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        failed_before + 2
    );
    assert_eq!(queue.size(Some("policy")).await.unwrap(), 0);
}

async fn verify_max_exceptions(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let mut old_payload =
        serde_json::to_value(Payload::new("exception_budget", ()).unwrap()).unwrap();
    assert_eq!(
        old_payload["options"]
            .as_object_mut()
            .unwrap()
            .remove("max_exceptions"),
        Some(Json::Null)
    );
    let old_payload: Payload = serde_json::from_value(old_payload).unwrap();
    assert_eq!(old_payload.options().max_exceptions, None);

    let failed_before = db.table("failed_jobs").count_column("*").await.unwrap();
    let args = [
        "queue:work",
        "--json",
        "--queue=exceptions",
        "--once",
        "--tries=0",
    ];
    request(address, "exception_budget").await;
    request(address, "exception_budget").await;
    let mut attempts = std::collections::BTreeMap::new();
    for _ in 0..6 {
        let output = run(root, &args).await;
        let rows = json_lines(&output);
        let row = rows.last().unwrap();
        let uuid = row["uuid"].as_str().unwrap().to_owned();
        let history = attempts.entry(uuid).or_insert_with(Vec::new);
        assert_eq!(row["attempts"], history.len() + 1, "{output}");
        history.push(row["status"].as_str().unwrap().to_owned());
    }
    assert_eq!(attempts.len(), 2);
    for history in attempts.values() {
        assert_eq!(history, &["released", "released_after_exception", "failed"]);
    }
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        failed_before + 2
    );

    request(address, "exception_timeout").await;
    let output = run(root, &args).await;
    let rows = json_lines(&output);
    let row = rows.last().unwrap();
    assert_eq!(row["status"], "failed", "{output}");
    assert_eq!(row["attempts"], 1);
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        failed_before + 3
    );
    assert_eq!(queue.size(Some("exceptions")).await.unwrap(), 0);
}

async fn verify_job_overlap(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let args = [
        "queue:work",
        "--json",
        "--queue=overlap",
        "--once",
        "--tries=2",
    ];
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    let gate = root.join("overlap.ready");
    let start = |kind| async move {
        request(address, kind).await;
        let worker = artisan(root, &args).stdout(Stdio::piped()).spawn().unwrap();
        timeout(Duration::from_secs(5), async {
            while count(kind).await == 0 {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        worker
    };
    let payload = Payload::new("overlap_holder", ()).unwrap();
    assert_eq!(
        WithoutOverlapping::new("resource").get_lock_key(&payload),
        "queue:overlap:overlap_holder:resource",
    );
    assert_eq!(
        WithoutOverlapping::new("resource")
            .shared()
            .with_prefix("fixture-overlap:")
            .get_lock_key(&payload),
        "fixture-overlap:resource",
    );

    let worker = start("overlap_holder").await;
    for kind in [
        "overlap_deferred",
        "overlap_discard",
        "overlap_isolated",
        "overlap_other_prefix",
    ] {
        request(address, kind).await;
        let output = if kind == "overlap_deferred"
            && db.get_driver_name() == "sqlite"
            && queue.get_connection_name() == "database"
        {
            let output = run_command(
                artisan(root, &args).env("QUEUE_WORKER_FROZEN_RELEASE", "0"),
                &args,
            )
            .await;
            assert_eq!(db.scalar("SELECT available_at - created_at FROM jobs WHERE attempts = 1 AND reserved_at IS NULL AND queue = 'overlap'", &[]).await.unwrap(), Value::Integer(3));
            output
        } else {
            run(root, &args).await
        };
        let rows = json_lines(&output);
        let outcome = rows.last().unwrap();
        let expected = if kind == "overlap_deferred" {
            "released"
        } else {
            "deleted"
        };
        assert_eq!(outcome["result"], expected, "{output}");
    }
    assert_eq!(count("overlap_deferred").await, 0);
    assert_eq!(count("overlap_discard").await, 0);
    assert_eq!(count("overlap_isolated").await, 1);
    assert_eq!(count("overlap_other_prefix").await, 1);

    std::fs::write(&gate, []).unwrap();
    assert!(
        timeout(Duration::from_secs(5), worker.wait_with_output())
            .await
            .unwrap()
            .unwrap()
            .status
            .success()
    );
    std::fs::remove_file(&gate).unwrap();
    sleep(Duration::from_secs(3)).await;
    let output = run(root, &args).await;
    let rows = json_lines(&output);
    assert_eq!(rows.last().unwrap()["job"], "overlap_deferred");
    assert_eq!(rows.last().unwrap()["attempts"], 2);
    assert_eq!(count("overlap_deferred").await, 1);

    let worker = start("overlap_lease_holder").await;
    request(address, "overlap_lease_probe").await;
    run(root, &args).await;
    assert_eq!(count("overlap_lease_probe").await, 0);
    sleep(Duration::from_secs(3)).await;
    request(address, "overlap_lease_probe").await;
    run(root, &args).await;
    assert_eq!(count("overlap_lease_probe").await, 1);
    std::fs::write(&gate, []).unwrap();
    assert!(
        timeout(Duration::from_secs(5), worker.wait_with_output())
            .await
            .unwrap()
            .unwrap()
            .status
            .success()
    );

    request(address, "overlap_error").await;
    let output = run(
        root,
        &[
            "queue:work",
            "--json",
            "--queue=overlap",
            "--once",
            "--tries=1",
        ],
    )
    .await;
    assert_eq!(json_lines(&output).last().unwrap()["status"], "failed");
    request(address, "overlap_after_error").await;
    run(root, &args).await;
    assert_eq!(count("overlap_after_error").await, 1);
    assert_eq!(queue.size(Some("overlap")).await.unwrap(), 0);
}

async fn verify_conditional_middleware(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    let args = [
        "queue:work",
        "--json",
        "--queue=conditional",
        "--once",
        "--tries=2",
    ];
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    for kind in [
        "conditional_skip_when",
        "conditional_skip_unless",
        "conditional_run_when",
        "conditional_run_unless",
    ] {
        request(address, kind).await;
        let out = run(root, &args).await;
        assert_eq!(
            json_lines(&out).last().unwrap()["result"],
            "deleted",
            "{out}"
        );
        assert_eq!(
            count(kind).await,
            u64::from(kind.starts_with("conditional_run"))
        );
        if matches!(kind, "conditional_skip_unless" | "conditional_run_when") {
            assert_eq!(
                out.matches(&format!("conditional-evaluation:{kind}"))
                    .count(),
                1
            );
        }
    }
    let gate = root.join("conditional.ready");
    for kind in ["conditional_release_zero", "conditional_release_delayed"] {
        request(address, kind).await;
        let out = run(root, &args).await;
        assert_eq!(
            json_lines(&out).last().unwrap()["result"],
            "released",
            "{out}"
        );
        assert_eq!(
            out.matches(&format!("conditional-evaluation:{kind}"))
                .count(),
            1
        );
        assert_eq!(count(kind).await, 0);
        assert_eq!(queue.size(Some("conditional")).await.unwrap(), 1);
        if kind == "conditional_release_delayed" {
            let out = run(root, &args).await;
            assert!(json_lines(&out).is_empty(), "{out}");
        }
        std::fs::write(&gate, []).unwrap();
        let out = if kind == "conditional_release_delayed" {
            run(
                root,
                &[
                    "queue:work",
                    "--json",
                    "--queue=conditional",
                    "--stop-when-empty-for=5",
                    "--sleep=1",
                    "--max-jobs=1",
                    "--tries=2",
                ],
            )
            .await
        } else {
            run(root, &args).await
        };
        let rows = json_lines(&out);
        let completed = rows.iter().find(|row| row["status"] == "success");
        let completed = completed.unwrap_or_else(|| panic!("{kind}: {out}"));
        assert_eq!(completed["result"], "deleted", "{out}");
        assert_eq!(completed["attempts"], 2);
        assert_eq!(count(kind).await, 1);
        std::fs::remove_file(&gate).unwrap();
        assert_eq!(queue.size(Some("conditional")).await.unwrap(), 0);
    }
}

async fn verify_exception_throttle(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
    limiter: &str,
) {
    let name = |kind| format!("throttle_{limiter}_{kind}");
    let failed_before = db.table("failed_jobs").count_column("*").await.unwrap();
    let queue_name = format!("throttle-{limiter}");
    let queue_arg = format!("--queue={queue_name}");
    let args = [
        "queue:work",
        "--json",
        "--stop-when-empty",
        "--tries=3",
        "--backoff=60",
        &queue_arg,
    ];
    for kind in [
        "discard", "terminal", "bypass", "retry", "success", "retry", "retry", "blocked",
    ] {
        request(address, &name(kind)).await;
    }
    let output = run(root, &args).await;
    let rows = json_lines(&output);
    let result = |kind| {
        rows.iter()
            .find(|row| row["job"] == name(kind) && row["status"] != "starting")
            .unwrap()
    };
    assert_eq!(result("discard")["result"], "deleted", "{output}");
    assert_eq!(result("terminal")["status"], "failed", "{output}");
    assert_eq!(result("bypass")["result"], "released", "{output}");
    assert_eq!(result("blocked")["result"], "released", "{output}");
    assert_eq!(
        output
            .matches(&format!("throttle-report:{}", name("retry")))
            .count(),
        3
    );
    if limiter == "redis" {
        assert_eq!(output.matches("throttle-redis:2").count(), 4, "{output}");
        assert_eq!(output.matches("throttle-redis:1").count(), 1, "{output}");
    }
    let count = |kind| {
        let job = name(kind);
        async move {
            db.table("receipts")
                .r#where("name", "=", job)
                .count_column("*")
                .await
                .unwrap()
        }
    };
    assert_eq!(count("retry").await, 3);
    assert_eq!(count("success").await, 1);
    assert_eq!(count("blocked").await, 0);
    assert_eq!(
        db.table("failed_jobs").count_column("*").await.unwrap(),
        failed_before + 1
    );
    assert_eq!(queue.size(Some(&queue_name)).await.unwrap(), 5);
    sleep(Duration::from_secs(if limiter == "redis" { 9 } else { 12 })).await;
    run(root, &args).await;
    assert_eq!(count("blocked").await, 1);
    // The three middleware backoffs and the ordinary bypass backoff are still pending.
    assert_eq!(count("retry").await, 3);
    assert_eq!(count("bypass").await, 1);
    assert_eq!(queue.size(Some(&queue_name)).await.unwrap(), 5);
}

async fn verify_custom_disconnect(
    root: &Path,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    request(address, "flaky").await;
    let args = ["queue:work", "--json", "--stop-when-empty", "--tries=2"];
    let output = timeout(
        Duration::from_secs(8),
        artisan(root, &args)
            .env("QUEUE_WORKER_TEST_CUSTOM_DETECTOR", "1")
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let output = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        json_lines(&output).last().unwrap()["reason"],
        "lost_connection"
    );
    assert_eq!(queue.size(None).await.unwrap(), 1);
    let output = run(root, &args).await;
    assert_eq!(json_lines(&output).last().unwrap()["reason"], "empty");
    assert_eq!(queue.size(None).await.unwrap(), 0);
}

async fn verify_mysql_disconnect(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    for keep_running in [false, true] {
        request(address, "mysql_disconnect").await;
        request(address, "control_default").await;
        let mut command = artisan(
            root,
            &["queue:work", "--json", "--stop-when-empty", "--tries=2"],
        );
        if keep_running {
            command.env("QUEUE_WORKER_TEST_CONTINUE_ON_DISCONNECT", "1");
        }
        let mut worker = command.stdout(Stdio::piped()).spawn().unwrap();
        let mut stdout = BufReader::new(worker.stdout.take().unwrap());
        let id = timeout(Duration::from_secs(8), async {
            loop {
                let mut line = String::new();
                assert!(
                    stdout.read_line(&mut line).await.unwrap() > 0,
                    "worker stopped before the SQL fault"
                );
                if let Some(id) = line.trim().strip_prefix("lost-mysql:") {
                    break id.parse::<u64>().unwrap();
                }
            }
        })
        .await
        .unwrap();
        db.unprepared(&format!("KILL CONNECTION {id}"))
            .await
            .unwrap();
        let mut output = String::new();
        timeout(Duration::from_secs(10), stdout.read_to_string(&mut output))
            .await
            .unwrap()
            .unwrap();
        assert!(worker.wait().await.unwrap().success(), "{output}");
        assert_eq!(output.matches("lost-report:mysql").count(), 1, "{output}");
        let rows = json_lines(&output);
        let stop = rows.last().unwrap();
        assert_eq!(stop["exit_code"], 0);
        if keep_running {
            assert_eq!(stop["reason"], "empty");
            assert_eq!(stop["jobs_processed"], 3);
        } else {
            assert_eq!(stop["reason"], "lost_connection");
            assert_eq!(stop["jobs_processed"], 1);
            assert_eq!(queue.size(None).await.unwrap(), 2);
            run(root, &["queue:work", "--stop-when-empty", "--tries=2"]).await;
        }
        assert_eq!(queue.size(None).await.unwrap(), 0);
    }
}

#[cfg(feature = "redis")]
async fn verify_redis_disconnect(root: &Path, port: u16, address: SocketAddr) {
    for keep_running in [false, true] {
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_port = proxy.local_addr().unwrap().port();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let proxy_fault = dropped.clone();
        let relay = tokio::spawn(async move {
            let mut sockets = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    result = proxy.accept() => {
                        let (mut client, _) = result.unwrap();
                        let fault = proxy_fault.clone();
                        sockets.spawn(async move {
                            let Ok(mut backend) = TcpStream::connect(("127.0.0.1", port)).await else { return };
                            let (mut input, mut output) = client.split();
                            let (mut read, mut write) = backend.split();
                            let forward = async {
                                let mut buf = [0; 4096];
                                let mut matched = 0;
                                while let Ok(n @ 1..) = input.read(&mut buf).await {
                                    for &byte in &buf[..n] {
                                        matched = if byte == b"BLPOP"[matched] {
                                            matched + 1
                                        } else {
                                            usize::from(byte == b'B')
                                        };
                                        if matched == 5 {
                                            matched = 0;
                                            if !fault.swap(true, Ordering::SeqCst) {
                                                return;
                                            }
                                        }
                                    }
                                    if write.write_all(&buf[..n]).await.is_err() {
                                        return;
                                    }
                                }
                            };
                            tokio::select! {
                                () = forward => {},
                                _ = tokio::io::copy(&mut read, &mut output) => {},
                            }
                        });
                    }
                    _ = sockets.join_next(), if !sockets.is_empty() => {},
                }
            }
        });
        let mut command = artisan(
            root,
            &["queue:work", "--json", "--max-jobs=1", "--max-time=8"],
        );
        command
            .env("QUEUE_WORKER_DISABLE_POLLING", "1")
            .env("QUEUE_WORKER_TEST_REDIS_PROXY", proxy_port.to_string());
        if keep_running {
            command.env("QUEUE_WORKER_TEST_CONTINUE_ON_DISCONNECT", "1");
        }
        let worker = command.stdout(Stdio::piped()).spawn().unwrap();
        timeout(Duration::from_secs(5), async {
            while !dropped.load(Ordering::SeqCst) {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        if keep_running {
            request(address, "control_default").await;
        }
        let output = timeout(Duration::from_secs(10), worker.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        relay.abort();
        assert!(output.status.success(), "{output:?}");
        let output = String::from_utf8(output.stdout).unwrap();
        assert!(output.contains("lost-report:redis"), "{output}");
        let rows = json_lines(&output);
        let stop = rows.last().unwrap();
        assert_eq!(stop["exit_code"], 0);
        if keep_running {
            assert_eq!(stop["reason"], "max_jobs");
            assert_eq!(stop["jobs_processed"], 1);
        } else {
            assert_eq!(stop["reason"], "lost_connection");
            assert_eq!(stop["jobs_processed"], 0);
        }
    }
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_worker_rate_limits_use_real_redis_cluster() {
    let Ok(port) = std::env::var("TEST_REDIS_CLUSTER_PORT") else {
        assert!(std::env::var_os("REQUIRE_REDIS_CLUSTER").is_none());
        return;
    };
    exercise_with_cluster(Some(port.parse().unwrap()), None, true).await;
}

#[tokio::test]
async fn artisan_worker_database_retries_failures_and_hydrates_context() {
    exercise(None, None).await;
}

async fn serve_dispatch(app: Application) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    (address, server)
}

async fn clock_fixture() -> (
    tempfile::TempDir,
    Application,
    openrust::database::Connection,
) {
    clock_fixture_on(None).await
}

async fn clock_fixture_on(url: Option<String>) -> (tempfile::TempDir, Application, Connection) {
    let root = tempfile::tempdir().unwrap();
    let database = if let Some(url) = url {
        json!({"url":url})
    } else {
        std::fs::File::create(root.path().join("fixture.sqlite")).unwrap();
        json!({"driver":"sqlite","database":"fixture.sqlite"})
    };
    std::fs::write(root.path().join("queue-fixture.json"), json!({
        "app":{"locale":"en"},
        "database":{"default":"worker","connections":{"worker":database}},
        "cache":{"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
        "queue":{"default":"database","connections":{"database":{"driver":"database","retry_after":30}},
            "failed":{"driver":"database-uuids","database":"worker","table":"failed_jobs"}}
    }).to_string()).unwrap();

    let mut app = application(root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_worker_tables(&db).await;
    (root, app, db)
}

#[tokio::test]
async fn custom_reservations_isolate_scoped_services_and_hidden_context() {
    use openrust::{
        container::Container,
        queue::{WorkResult, Worker, WorkerOptions},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio_util::sync::CancellationToken;
    struct Reservation(AtomicUsize);
    let (_root, app, _db) = clock_fixture().await;
    app.container()
        .scoped::<Reservation, _>(|_| Ok(Arc::new(Reservation(AtomicUsize::new(0)))))
        .unwrap();
    let connection = app
        .container()
        .make::<QueueManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    app.scope(async {
        let owner = Container::get_instance();
        let worker = Worker::new(owner.clone()).unwrap();
        let options = WorkerOptions {
            force: true,
            memory: 0,
            stop_when_empty: true,
            ..WorkerOptions::default()
        };
        let parent = owner.make::<Reservation>().unwrap();
        parent.0.store(9, Ordering::SeqCst);
        Context::add_hidden("reservation", json!("outer")).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        worker
            .pop_using(
                &options.name,
                Some(Arc::new({
                    let calls = calls.clone();
                    move |_, _| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Box::pin(async {
                            let state = Container::get_instance().make::<Reservation>().unwrap();
                            assert_eq!(state.0.fetch_add(1, Ordering::SeqCst), 0);
                            assert!(Context::get_hidden("reservation").unwrap().is_none());
                            Context::add_hidden("reservation", json!("private")).unwrap();
                            Ok(None)
                        })
                    }
                })),
            )
            .unwrap();
        for _ in 0..2 {
            assert_eq!(
                worker
                    .run_next_job(&*connection, None, &options)
                    .await
                    .unwrap(),
                WorkResult::Idle
            );
        }
        assert_eq!(
            worker
                .daemon(
                    &*connection,
                    &["default"],
                    &options,
                    &CancellationToken::new()
                )
                .await
                .unwrap(),
            0
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(parent.0.load(Ordering::SeqCst), 9);
        assert_eq!(
            Context::get_hidden("reservation").unwrap(),
            Some(json!("outer"))
        );
    })
    .await;
}

#[tokio::test]
async fn artisan_worker_round_robin_rotates_after_a_claim_and_skips_paused_queues() {
    for (fair, paused, remaining_low) in [(false, false, 1), (true, false, 0), (true, true, 1)] {
        let (root, app, db) = clock_fixture().await;
        let (address, server) = serve_dispatch(app).await;
        for name in ["control_default", "control_default", "control_low"] {
            request(address, name).await;
        }
        if paused {
            run(root.path(), &["queue:pause", "low"]).await;
        }
        let mut args = vec![
            "queue:work",
            "--queue=empty,default,low",
            "--max-jobs=2",
            "--stop-when-empty",
        ];
        if fair {
            args.push("--round-robin");
        }
        run(root.path(), &args).await;
        assert_eq!(db.table("jobs").count().await.unwrap(), 1);
        assert_eq!(
            db.table("jobs")
                .r#where("queue", "=", "low")
                .count()
                .await
                .unwrap(),
            remaining_low
        );
        assert_eq!(
            db.table("receipts")
                .r#where("name", "=", "control_low")
                .count()
                .await
                .unwrap(),
            1 - remaining_low
        );
        server.abort();
    }
}

// Windows 的 SystemTime 以 100 纳秒为单位，派发时与截止时刻必须能表示为两个不同时间。
const CLOCK_TICK_NS: u32 = if cfg!(windows) { 100 } else { 1 };

async fn work_at_offset(root: &Path, offset: &str) -> Json {
    let args = ["queue:work", "--once", "--json", "--tries=1"];
    let output = run_command(
        artisan(root, &args).env("QUEUE_WORKER_FROZEN_RELEASE", offset),
        &args,
    )
    .await;
    json_lines(&output).pop().unwrap()
}

#[tokio::test]
async fn absolute_deadline_settles_unreachable_retries_with_the_original_cause() {
    let (root, app, db) = clock_fixture_on(std::env::var("TEST_WORKER_DEADLINE_URL").ok()).await;
    app.make::<openrust::support::DateFactory>()
        .await
        .unwrap()
        .set_test_now(Some(openrust::support::Date::from_utc(
            jiff::Timestamp::from_second(2_000_000_000).unwrap(),
            openrust::support::DateTimezone::UTC,
        )));
    let (address, server) = serve_dispatch(app).await;
    let work = |offset| work_at_offset(root.path(), offset);
    for (kind, reason) in [
        ("deadline_backoff", "retryable"),
        ("deadline_both", "retryable"),
        ("deadline_relative", "retryable"),
        (
            "deadline_release",
            "queued job exceeded its allowed attempts",
        ),
        ("deadline_limit", "Too Many Attempts."),
    ] {
        request(address, kind).await;
        let row = work("0").await;
        assert_eq!(row["status"], "failed", "{kind}: {row}");
        assert_eq!(row["attempts"], 1);
        assert_eq!(db.table("jobs").count().await.unwrap(), 0);
        assert_eq!(
            db.table("failed_jobs")
                .r#where("uuid", "=", row["uuid"].as_str().unwrap())
                .r#where("exception", "like", format!("%{reason}%"))
                .count()
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db.table("receipts")
                .r#where("name", "=", format!("{kind}:{reason}"))
                .r#where("value", "=", 1)
                .count()
                .await
                .unwrap(),
            1
        );
    }
    // 退避结束时距绝对期限还差一个刻度。
    request(address, "deadline_before").await;
    let first = work("0").await;
    assert_eq!(first["status"], "released_after_exception", "{first}");
    db.statement("UPDATE jobs SET available_at = created_at", &[])
        .await
        .unwrap();
    let second = work("2").await;
    assert_eq!(second["uuid"], first["uuid"]);
    assert_eq!(second["attempts"], 2);
    assert_eq!(second["status"], "success");
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 5);
    server.abort();
}

#[tokio::test]
async fn http_dispatch_preserves_retry_deadline_across_worker_clock_rollback() {
    use openrust::support::{Date, DateFactory, DateTimezone};
    let (root, app, db) = clock_fixture().await;
    let clock = app.make::<DateFactory>().await.unwrap();
    let (address, server) = serve_dispatch(app).await;
    let work = |offset| work_at_offset(root.path(), offset);
    // 派发后 1.5 秒截止。回拨后退避 2 秒仍可重试，重领时不能重新计算期限。
    for (nanos, expected) in [
        (500_000_000 + CLOCK_TICK_NS as i32, "success"),
        (500_000_000, "failed"),
    ] {
        clock.set_test_now(Some(Date::from_utc(
            jiff::Timestamp::new(2_000_000_000, nanos).unwrap(),
            DateTimezone::UTC,
        )));
        request(address, "clock_retry").await;
        let first = work("-1").await;
        assert!(first["uuid"].as_str().is_some_and(|id| !id.is_empty()));
        assert_eq!(first["attempts"], 1);
        assert_eq!(first["retrying"], true, "{first}");
        db.statement(
            "UPDATE jobs SET available_at = cast(strftime('%s','now') as integer)",
            &[],
        )
        .await
        .unwrap();
        let second = work("2").await;
        assert_eq!(second["uuid"], first["uuid"]);
        assert_eq!(second["attempts"], 2);
        assert_eq!(second["status"], expected, "{second}");
    }
    // 此时退避恰好触及截止点，应立即失败，不再入列。
    request(address, "clock_retry").await;
    let terminal = work("0").await;
    assert_eq!(terminal["status"], "failed", "{terminal}");
    assert_eq!(
        db.table("receipts")
            .r#where("value", "=", 1)
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        db.table("receipts")
            .r#where("value", "=", 2)
            .count()
            .await
            .unwrap(),
        1
    );
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 2);
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    server.abort();
}

#[tokio::test]
async fn artisan_worker_uses_database_time_for_delayed_jobs_with_frozen_application_clock() {
    use openrust::{
        queue::Delay,
        support::{Date, DateFactory, DateTimezone},
    };
    let (root, app, db) = clock_fixture().await;
    let frozen = 2_000_000_000;
    app.make::<DateFactory>()
        .await
        .unwrap()
        .set_test_now(Some(Date::from_utc(
            jiff::Timestamp::from_second(frozen).unwrap(),
            DateTimezone::UTC,
        )));

    app.scope(async {
        Context::add("trace", json!("control_default")).unwrap();
        Context::add_hidden("protected", json!("hidden")).unwrap();
        for (queue, delay) in [
            ("relative", Delay::For(Duration::from_secs(600))),
            (
                "absolute",
                Delay::Until(SystemTime::UNIX_EPOCH + Duration::from_secs(frozen as u64 + 10)),
            ),
        ] {
            Queue::dispatch(
                Payload::new("control_default", ()).unwrap(),
                DispatchOptions {
                    queue: Some(queue.into()),
                    delay: Some(delay),
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        }
    })
    .await;

    assert_eq!(
        db.scalar(
            "SELECT available_at - created_at FROM jobs WHERE queue = 'relative'",
            &[]
        )
        .await
        .unwrap(),
        Value::Integer(600)
    );
    assert_eq!(
        db.scalar(
            "SELECT available_at FROM jobs WHERE queue = 'absolute'",
            &[]
        )
        .await
        .unwrap(),
        Value::Integer(frozen + 10)
    );
    let args = [
        "queue:work",
        "--queue=relative,absolute",
        "--stop-when-empty",
        "--json",
    ];
    // 即使 Worker 的应用时钟已越过绝对排期，数据库时钟尚未到期。
    let early = run_command(
        artisan(root.path(), &args).env("QUEUE_WORKER_FROZEN_RELEASE", "20"),
        &args,
    )
    .await;
    let receipts = || db.table("receipts").r#where("name", "=", "control_default");
    assert_eq!(json_lines(&early).last().unwrap()["jobs_processed"], 0);
    assert_eq!(
        db.table("jobs")
            .r#where("attempts", "=", 0)
            .count()
            .await
            .unwrap(),
        2
    );
    assert_eq!(receipts().count().await.unwrap(), 0);

    // 用数据库当前秒模拟排期到达，不改变派发或 Worker 的应用时钟。
    db.statement(
        "UPDATE jobs SET available_at = cast(strftime('%s','now') as integer)",
        &[],
    )
    .await
    .unwrap();
    let due = run_command(
        artisan(root.path(), &args).env("QUEUE_WORKER_FROZEN_RELEASE", "20"),
        &args,
    )
    .await;
    assert_eq!(
        json_lines(&due)
            .iter()
            .filter(|job| job["status"] == "success")
            .count(),
        2,
        "{due}"
    );
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(
        receipts().r#where("value", "=", 1).count().await.unwrap(),
        2
    );
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn artisan_worker_finishes_a_database_claim_during_shutdown() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("fixture.sqlite")).unwrap();
    verify_database_claim_during_shutdown(
        root.path(),
        json!({"driver":"sqlite","database":"fixture.sqlite"}),
        "sqlite",
    )
    .await;
}

#[cfg(unix)]
#[tokio::test]
async fn artisan_worker_finishes_a_postgres_claim_during_shutdown() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    let root = tempfile::tempdir().unwrap();
    verify_database_claim_during_shutdown(root.path(), json!({"url":url}), "postgres").await;
}

#[cfg(unix)]
#[tokio::test]
async fn artisan_worker_finishes_a_mysql_claim_during_shutdown() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = tempfile::tempdir().unwrap();
    verify_database_claim_during_shutdown(root.path(), json!({"url":url}), "mysql").await;
}

#[cfg(unix)]
async fn verify_database_claim_during_shutdown(root: &Path, database: Json, driver: &str) {
    std::fs::write(
        root.join("queue-fixture.json"),
        json!({
            "app": {"locale":"en"},
            "database": {"default":"worker","connections":{"worker":database}},
            "cache": {"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
            "queue": {"default":"database","connections":{"database":{"driver":"database","retry_after":30}},
                "failed":{"driver":"database-uuids","database":"worker","table":"failed_jobs"}}
        }).to_string(),
    ).unwrap();
    let mut app = application(root);
    app.boot().await.unwrap();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(
        db.get_driver_name(),
        if driver == "postgres" {
            "pgsql"
        } else {
            driver
        }
    );
    prepare_worker_tables(&db).await;
    verify_worker_claim_during_shutdown(root, &app, "QUEUE_WORKER_HOLD_DATABASE_CLAIM").await;
}

#[cfg(feature = "redis")]
async fn redis_worker_fixture(port: u16) -> (tempfile::TempDir, Application, String) {
    let root = tempfile::tempdir().unwrap();
    let prefix = format!("worker-claim:{:016x}:", fastrand::u64(..));
    let database = std::env::var("TEST_FAILED_RETRY_URL").map_or_else(
        |_| json!({"driver":"sqlite","database":"fixture.sqlite"}),
        |url| json!({"url":url, "prefix":"retry_race_"}),
    );
    std::fs::File::create(root.path().join("fixture.sqlite")).unwrap();
    std::fs::write(
        root.path().join("queue-fixture.json"),
        json!({
            "app": {"locale":"en"},
            "database": {"default":"worker","connections":{"worker":database},
                "redis":{"options":{"prefix":prefix},"default":{"port":port}}},
            "cache": {"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
            "queue": {"default":"redis","connections":{"redis":{"driver":"redis","retry_after":30,"block_for":0}},
                "failed":{"driver":"database-uuids","database":"worker","table":"failed_jobs"}}
        }).to_string(),
    ).unwrap();
    let mut app = application(root.path());
    app.boot().await.unwrap();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    prepare_worker_tables(&db).await;
    (root, app, prefix)
}

#[cfg(feature = "redis")]
#[tokio::test]
async fn competing_redis_retries_claim_the_database_failure_before_publishing() {
    use openrust::queue::failed::{FailedJob, FailedJobProviderInterface};
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(std::env::var_os("REQUIRE_REDIS").is_none());
        return;
    };
    let (_root, app, _prefix) = redis_worker_fixture(port.parse().unwrap()).await;
    let failures = app
        .container()
        .get::<dyn FailedJobProviderInterface>("queue.failer")
        .unwrap();
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    let payload = Payload::new("control_default", ()).unwrap();
    let job = FailedJob {
        id: payload.uuid().into(),
        connection: "redis".into(),
        queue: "default".into(),
        payload,
        exception: "temporary".into(),
        failed_at: "2026-12-19 00:00:00".into(),
    };
    failures.log(&job).await.unwrap();
    let stale = FailedJob {
        exception: "TEMPORARY".into(),
        ..job.clone()
    };
    assert!(
        !manager
            .retry_failed(&*failures, &stale.id, &stale)
            .await
            .unwrap()
    );
    assert!(failures.ids(Some("DEFAULT")).await.unwrap().is_empty());
    assert_eq!(queue.size(None).await.unwrap(), 0);
    let retry = || manager.retry_failed(&*failures, &job.id, &job);
    let (first, second) = tokio::join!(retry(), retry());
    assert_ne!(first.unwrap(), second.unwrap());
    assert!(!retry().await.unwrap());
    assert!(failures.find(&job.id).await.unwrap().is_none());
    assert_eq!(queue.size(None).await.unwrap(), 1);
    queue.clearable().unwrap().clear("default").await.unwrap();
    let bad = FailedJob {
        queue: String::new(),
        ..job
    };
    failures.log(&bad).await.unwrap();
    assert!(
        manager
            .retry_failed(&*failures, &bad.id, &bad)
            .await
            .is_err()
    );
    assert!(failures.find(&bad.id).await.unwrap().is_some());
}

#[cfg(unix)]
#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_worker_finishes_a_redis_claim_during_shutdown() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(std::env::var_os("REQUIRE_REDIS").is_none());
        return;
    };
    let port: u16 = port.parse().unwrap();
    let (root, app, prefix) = redis_worker_fixture(port).await;
    verify_worker_claim_during_shutdown(root.path(), &app, "QUEUE_WORKER_HOLD_REDIS_CLAIM").await;
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    assert_eq!(
        queue.clearable().unwrap().clear("default").await.unwrap(),
        0
    );
    verify_redis_notification_during_shutdown(root.path(), &*queue, port, &prefix).await;
}

#[cfg(unix)]
#[cfg(feature = "redis")]
async fn verify_redis_notification_during_shutdown(
    root: &Path,
    queue: &dyn openrust::contracts::queue::Queue,
    port: u16,
    prefix: &str,
) {
    use tokio::sync::Notify;

    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = proxy.local_addr().unwrap().port();
    let waiting = Arc::new(Notify::new());
    let received = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let relay = tokio::spawn({
        let (waiting, received, release) = (waiting.clone(), received.clone(), release.clone());
        async move {
            let mut sockets = tokio::task::JoinSet::new();
            loop {
                let (mut client, _) = proxy.accept().await.unwrap();
                let (waiting, received, release) =
                    (waiting.clone(), received.clone(), release.clone());
                sockets.spawn(async move {
                    let mut backend = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                    let (mut input, mut output) = client.split();
                    let (mut reader, mut writer) = backend.split();
                    let observing = std::sync::atomic::AtomicBool::new(false);
                    let request = async {
                        let mut buffer = [0; 4096];
                        let mut matched = 0;
                        while let Ok(length @ 1..) = input.read(&mut buffer).await {
                            for &byte in &buffer[..length] {
                                matched = if byte == b"BLPOP"[matched] {
                                    matched + 1
                                } else {
                                    usize::from(byte == b'B')
                                };
                                if matched == 5 {
                                    matched = 0;
                                    observing.store(true, Ordering::Relaxed);
                                    waiting.notify_one();
                                }
                            }
                            if writer.write_all(&buffer[..length]).await.is_err() {
                                return;
                            }
                        }
                    };
                    let response = async {
                        let mut buffer = [0; 4096];
                        while let Ok(length @ 1..) = reader.read(&mut buffer).await {
                            if observing.swap(false, Ordering::Relaxed) {
                                received.notify_one();
                                release.notified().await;
                            }
                            if output.write_all(&buffer[..length]).await.is_err() {
                                return;
                            }
                        }
                    };
                    tokio::select! { () = request => {}, () = response => {} }
                });
            }
        }
    });
    let worker = artisan(root, &["queue:work", "--json", "--sleep=0"])
        .env("QUEUE_WORKER_TEST_REDIS_PROXY", proxy_port.to_string())
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    timeout(Duration::from_secs(5), waiting.notified())
        .await
        .unwrap();
    let payload = Payload::new("claim-shutdown", json!({})).unwrap();
    let id = queue.push(&payload, None).await.unwrap().unwrap();
    timeout(Duration::from_secs(5), received.notified())
        .await
        .unwrap();
    let mut redis = ::redis::Client::open(format!("redis://127.0.0.1:{port}/"))
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let mut notify = ::redis::cmd("LLEN");
    notify.arg(format!("{prefix}queues:default:notify"));
    assert_eq!(notify.query_async::<u64>(&mut redis).await.unwrap(), 0);
    let pid = rustix::process::Pid::from_raw(worker.id().unwrap().try_into().unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    sleep(Duration::from_millis(150)).await;
    release.notify_one();
    let output = timeout(Duration::from_secs(5), worker.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    relay.abort();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = json_lines(&stdout);
    assert_eq!(rows.last().unwrap()["reason"], "interrupted", "{stdout}");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 0, "{stdout}");
    assert_eq!(notify.query_async::<u64>(&mut redis).await.unwrap(), 1);
    let mut job = queue.pop_now(None).await.unwrap().unwrap();
    assert_eq!(job.get_job_id(), id);
    assert_eq!(job.attempts(), 1);
    job.delete().await.unwrap();
}

#[cfg(not(feature = "sqs"))]
#[tokio::test]
async fn cloud_queue_requires_sqs_support_at_boot() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("queue-fixture.json"),
        json!({"queue":{"default":"remote","connections":{"remote":{"driver":"cloud"}}}})
            .to_string(),
    )
    .unwrap();
    let mut app = application(root.path());
    let error = app.boot().await.unwrap_err();
    assert!(
        matches!(&error, openrust::foundation::BootstrapError::Queue(message)
        if message.contains("`remote`") && message.contains("`cloud`")),
        "{error:?}"
    );
}

#[cfg(all(unix, feature = "sqs"))]
#[tokio::test]
async fn artisan_worker_finishes_a_cloud_agent_response_during_shutdown() {
    for claimed in [false, true] {
        let root = tempfile::Builder::new().prefix("c").tempdir().unwrap();
        let socket = root.path().join("s");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        std::fs::write(root.path().join(".env"), "MANAGED_CLOUD=1\n").unwrap();
        std::fs::write(root.path().join("queue-fixture.json"), json!({
            "app":{"locale":"en"},
            "database":{"default":"worker","connections":{"worker":{"driver":"sqlite","database":"fixture.sqlite"}}},
            "cache":{"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
            "queue":{"default":"cloud","connections":{"cloud":{"driver":"cloud",
                "connection":{"queue":"default","prefix":"https://sqs.example.test/account"},
                "agent":{"enabled":true,"socket":socket}}},"failed":{"driver":"null"}}
        }).to_string()).unwrap();
        prepare_remote_worker_fixture(root.path()).await;
        let worker = artisan(root.path(), &["queue:work", "cloud", "--json", "--force"])
            .env("QUEUE_WORKER_CLAIM_MARKER", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (mut poll, _) = timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let (path, _) = read_agent_request(&mut poll).await;
        assert_eq!(path, "GET /next HTTP/1.1");
        let body = json!({
            "messageId":"cloud-claim", "receiptHandle":"cloud-receipt",
            "body":serde_json::to_string(&Payload::new("claim-shutdown", json!({})).unwrap()).unwrap(),
            "attributes":{"ApproximateReceiveCount":"1"}
        }).to_string();
        if claimed {
            poll.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes()).await.unwrap();
            sleep(Duration::from_millis(150)).await;
        }
        signal_worker_to_stop(&worker);
        if claimed {
            sleep(Duration::from_millis(150)).await;
            poll.write_all(body.as_bytes()).await.unwrap();
            let (mut report, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let (path, result) = read_agent_request(&mut report).await;
            assert_eq!(path, "POST /result HTTP/1.1");
            assert_eq!(
                result,
                json!({"messageId":"cloud-claim","receiptHandle":"cloud-receipt","status":"processed"})
            );
            report
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        }
        let rows = stopped_worker_output(worker).await;
        assert_eq!(
            rows.last().unwrap()["jobs_processed"],
            u64::from(claimed),
            "{rows:?}"
        );
        assert_eq!(root.path().join("claim-processed").exists(), claimed);
        if claimed {
            assert!(
                rows.iter()
                    .any(|row| row["id"] == "cloud-claim" && row["result"] == "deleted"),
                "{rows:?}"
            );
        }
    }
}

#[cfg(all(unix, feature = "sqs"))]
async fn read_agent_request(stream: &mut tokio::net::UnixStream) -> (String, Json) {
    let mut stream = BufReader::new(stream);
    timeout(Duration::from_secs(5), async {
        let mut lines = (&mut stream).lines();
        let first = lines.next_line().await.unwrap().unwrap();
        let mut length = 0;
        while let Some(line) = lines.next_line().await.unwrap() {
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await.unwrap();
        (first, serde_json::from_slice(&body).unwrap_or(Json::Null))
    })
    .await
    .unwrap()
}

#[cfg(unix)]
#[tokio::test]
#[cfg(feature = "sqs")]
async fn artisan_worker_finishes_a_received_sqs_delivery_during_shutdown() {
    use tokio::sync::Notify;

    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requeue = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let deleted = Arc::new(AtomicUsize::new(0));
    let received = Arc::new(AtomicUsize::new(0));
    let body = json!({"@available_at":SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() + 3600}).to_string();
    let route = axum::routing::post({
        let (requeue, release, received, deleted) = (
            requeue.clone(),
            release.clone(),
            received.clone(),
            deleted.clone(),
        );
        move |headers: http::HeaderMap, bytes: axum::body::Bytes| {
            let (requeue, release, received, deleted, body) = (
                requeue.clone(),
                release.clone(),
                received.clone(),
                deleted.clone(),
                body.clone(),
            );
            async move {
                let request: Json = serde_json::from_slice(&bytes).unwrap();
                let response = match headers["x-amz-target"].to_str().unwrap() {
                    "AmazonSQS.ReceiveMessage" => {
                        assert_eq!(received.fetch_add(1, Ordering::SeqCst), 0);
                        json!({"Messages":[{"MessageId":"early","ReceiptHandle":"original","Body":body,"Attributes":{"ApproximateReceiveCount":"1"}}]})
                    }
                    "AmazonSQS.SendMessage" => {
                        assert_eq!(request["MessageBody"], body);
                        assert_eq!(request["DelaySeconds"], 900);
                        requeue.notify_one();
                        release.notified().await;
                        json!({"MessageId":"replacement"})
                    }
                    "AmazonSQS.DeleteMessage" => {
                        assert_eq!(request["ReceiptHandle"], "original");
                        deleted.fetch_add(1, Ordering::SeqCst);
                        json!({})
                    }
                    operation => panic!("{operation}"),
                };
                (
                    [("content-type", "application/x-amz-json-1.0")],
                    response.to_string(),
                )
            }
        }
    });
    let server = tokio::spawn(async move {
        axum::serve(listener, axum::Router::new().route("/", route))
            .await
            .unwrap()
    });
    std::fs::write(
        root.path().join("queue-fixture.json"),
        json!({
            "app":{"locale":"en"},
            "database":{"default":"worker","connections":{"worker":{"driver":"sqlite","database":"fixture.sqlite"}}},
            "cache":{"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
            "queue":{"default":"sqs","connections":{"sqs":{"driver":"sqs","queue":"default",
                "prefix":format!("http://{address}/account"),"endpoint":format!("http://{address}"),
                "region":"us-east-1","key":"test","secret":"test"}},"failed":{"driver":"null"}}
        })
        .to_string(),
    )
    .unwrap();
    prepare_remote_worker_fixture(root.path()).await;
    let worker = artisan(root.path(), &["queue:work", "sqs", "--json", "--force"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    timeout(Duration::from_secs(5), requeue.notified())
        .await
        .unwrap();
    signal_worker_to_stop(&worker);
    sleep(Duration::from_millis(150)).await;
    release.notify_one();
    let rows = stopped_worker_output(worker).await;
    server.abort();
    assert_eq!(rows.last().unwrap()["jobs_processed"], 0, "{rows:?}");
    assert_eq!(received.load(Ordering::SeqCst), 1);
    assert_eq!(deleted.load(Ordering::SeqCst), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn artisan_worker_finishes_a_beanstalkd_claim_after_the_reservation_header() {
    let Ok(port) = std::env::var("TEST_BEANSTALKD_PORT") else {
        assert!(std::env::var_os("REQUIRE_BEANSTALKD").is_none());
        return;
    };
    let port = port.parse::<u16>().unwrap();
    for connection in ["beanstalkd", "failover"] {
        let root = tempfile::tempdir().unwrap();
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_port = proxy.local_addr().unwrap().port();
        std::fs::write(root.path().join("queue-fixture.json"), json!({
            "app":{"locale":"en"},
            "database":{"default":"worker","connections":{"worker":{"driver":"sqlite","database":"fixture.sqlite"}}},
            "cache":{"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
            "queue":{"default":connection,"connections":{
                "backend":{"driver":"beanstalkd","host":"127.0.0.1","port":port},
                "beanstalkd":{"driver":"beanstalkd","host":"127.0.0.1","port":proxy_port},
                "failover":{"driver":"failover","connections":["beanstalkd","backend"]}
            },"failed":{"driver":"null"}}
        }).to_string()).unwrap();
        prepare_remote_worker_fixture(root.path()).await;
        let mut app = application(root.path());
        app.boot().await.unwrap();
        let manager = app.container().make::<QueueManager>().unwrap();
        let backend = manager.connection(Some("backend")).unwrap();
        let payload = Payload::new("claim-shutdown", ()).unwrap();
        let first = backend.push(&payload, None).await.unwrap().unwrap();
        let second = backend.push(&payload, None).await.unwrap().unwrap();
        let worker = artisan(
            root.path(),
            &["queue:work", connection, "--json", "--force"],
        )
        .env("QUEUE_WORKER_CLAIM_MARKER", "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
        let (mut client, _) = timeout(Duration::from_secs(5), proxy.accept())
            .await
            .unwrap()
            .unwrap();
        let mut server = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (mut client, mut server) = {
            let mut request = String::new();
            let mut client = BufReader::new(&mut client);
            timeout(Duration::from_secs(5), client.read_line(&mut request))
                .await
                .unwrap()
                .unwrap();
            assert!(request.starts_with("reserve-with-timeout "), "{request}");
            server.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            let mut server = BufReader::new(server);
            timeout(Duration::from_secs(5), server.read_line(&mut response))
                .await
                .unwrap()
                .unwrap();
            assert!(
                response.starts_with(&format!("RESERVED {first} ")),
                "{response}"
            );
            let size = response
                .split_whitespace()
                .nth(2)
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body = vec![0; size + 2];
            server.read_exact(&mut body).await.unwrap();
            client
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
            sleep(Duration::from_millis(150)).await;
            signal_worker_to_stop(&worker);
            sleep(Duration::from_millis(150)).await;
            client.get_mut().write_all(&body).await.unwrap();
            (client, server)
        };
        let forwarding = timeout(
            Duration::from_secs(5),
            tokio::io::copy_bidirectional(client.get_mut(), server.get_mut()),
        );
        let (rows, forwarded) = tokio::join!(stopped_worker_output(worker), forwarding);
        forwarded.unwrap().unwrap();
        assert!(root.path().join("claim-processed").exists());
        assert_eq!(rows.last().unwrap()["jobs_processed"], 1, "{rows:?}");
        assert!(
            rows.iter()
                .any(|row| row["id"] == first && row["result"] == "deleted"),
            "{rows:?}"
        );
        assert_eq!(backend.size(None).await.unwrap(), 1);
        let mut job = backend.pop_now(None).await.unwrap().unwrap();
        assert_eq!(job.get_job_id(), second);
        assert_eq!(job.attempts(), 1);
        job.delete().await.unwrap();
    }
}

#[cfg(unix)]
#[tokio::test]
async fn worker_accepts_a_ready_custom_reservation_and_cancels_a_pending_one() {
    use openrust::{
        container::Container,
        contracts::queue::{Job, Queue as QueueContract},
        queue::{Delay, Worker, WorkerOptions},
    };
    use std::sync::Mutex;
    use tokio_util::sync::CancellationToken;

    struct CustomQueue {
        name: &'static str,
        shutdown: CancellationToken,
        job: Mutex<Option<Box<dyn Job>>>,
        polled: AtomicUsize,
    }

    impl QueueContract for CustomQueue {
        fn get_connection_name(&self) -> String {
            self.name.into()
        }

        fn size<'a>(&'a self, _: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>> {
            Box::pin(async { Ok(0) })
        }

        fn push<'a>(
            &'a self,
            _: &'a Payload,
            _: Option<&'a str>,
        ) -> QueueFuture<'a, QueueResult<Option<String>>> {
            Box::pin(async { Err(QueueError::InvalidConfiguration) })
        }

        fn later<'a>(
            &'a self,
            _: Delay,
            _: &'a Payload,
            _: Option<&'a str>,
        ) -> QueueFuture<'a, QueueResult<Option<String>>> {
            Box::pin(async { Err(QueueError::InvalidConfiguration) })
        }

        fn pop<'a>(
            &'a self,
            _: Option<&'a str>,
        ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
            Box::pin(async {
                self.polled.fetch_add(1, Ordering::SeqCst);
                let job = self.job.lock().unwrap().take();
                self.shutdown.cancel();
                match job {
                    Some(job) => Ok(Some(job)),
                    None => std::future::pending().await,
                }
            })
        }
    }

    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("queue-fixture.json"), json!({
        "app":{"locale":"en"},
        "database":{"default":"worker","connections":{"worker":{"driver":"sqlite","database":"fixture.sqlite"}}},
        "cache":{"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
        "queue":{"default":"database","connections":{"database":{"driver":"database"}},"failed":{"driver":"null"}}
    }).to_string()).unwrap();
    prepare_remote_worker_fixture(root.path()).await;
    let mut app = application(root.path());
    app.boot().await.unwrap();
    let manager = app.container().make::<QueueManager>().unwrap();
    let backend = manager.connection(None).unwrap();
    manager
        .register(
            "claim-shutdown",
            Arc::new(PauseDatabaseClaim(root.path().into())),
        )
        .unwrap();
    let options = WorkerOptions {
        force: true,
        memory: 0,
        ..WorkerOptions::default()
    };

    for ready in [false, true] {
        let job = if ready {
            backend
                .push(&Payload::new("claim-shutdown", ()).unwrap(), None)
                .await
                .unwrap();
            backend.pop_now(None).await.unwrap()
        } else {
            None
        };
        // 每种状态使用独立连接，验证应用扩展解析和真正的 Worker daemon 入口。
        let name = if ready {
            "ready-extension"
        } else {
            "pending-extension"
        };
        let driver = Arc::new(CustomQueue {
            name,
            shutdown: CancellationToken::new(),
            job: Mutex::new(job),
            polled: AtomicUsize::new(0),
        });
        app.config()
            .unwrap()
            .set(&format!("queue.connections.{name}"), json!({"driver":name}))
            .unwrap();
        manager.extend(name, {
            let driver = driver.clone();
            move |_, _, _| Ok(driver.clone())
        });
        let connection = manager.connection(Some(name)).unwrap();
        let processed = timeout(
            Duration::from_secs(2),
            app.scope(async {
                let worker = Worker::new(Container::get_instance()).unwrap();
                worker
                    .daemon(&*connection, &["default"], &options, &driver.shutdown)
                    .await
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(processed, u64::from(ready));
        assert_eq!(root.path().join("claim-processed").exists(), ready);
        assert_eq!(driver.polled.load(Ordering::SeqCst), 1);
        assert_eq!(backend.size(None).await.unwrap(), 0);
    }
}

#[cfg(unix)]
async fn prepare_remote_worker_fixture(root: &Path) {
    std::fs::File::create(root.join("fixture.sqlite")).unwrap();
    let mut app = application(root);
    app.boot().await.unwrap();
    let database = app.container().make::<DatabaseManager>().unwrap();
    prepare_worker_tables(&database.connection(None).unwrap()).await;
}

#[cfg(unix)]
fn signal_worker_to_stop(worker: &tokio::process::Child) {
    let pid = rustix::process::Pid::from_raw(worker.id().unwrap().try_into().unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
}

#[cfg(unix)]
async fn stopped_worker_output(worker: tokio::process::Child) -> Vec<Json> {
    let output = timeout(Duration::from_secs(5), worker.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = json_lines(&stdout);
    assert_eq!(rows.last().unwrap()["reason"], "interrupted", "{stdout}");
    rows
}

#[cfg(unix)]
async fn verify_worker_claim_during_shutdown(root: &Path, app: &Application, gate: &str) {
    let manager = app.container().make::<QueueManager>().unwrap();
    let queue = manager.connection(None).unwrap();
    let mut expected = Vec::new();
    for _ in 0..3 {
        let payload = Payload::new("claim-shutdown", ()).unwrap();
        expected.push(payload.uuid().to_owned());
        queue.push(&payload, None).await.unwrap();
    }
    let run_one = async || {
        let output = timeout(
            Duration::from_secs(5),
            artisan(root, &["queue:work", "--json", "--sleep=0", "--max-jobs=1"])
                .env("QUEUE_WORKER_CLAIM_MARKER", "1")
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        let rows = json_lines(&String::from_utf8(output.stdout).unwrap());
        assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
        rows
    };
    let worker = artisan(root, &["queue:work", "--json", "--sleep=0"])
        .env(gate, "1")
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    timeout(Duration::from_secs(5), async {
        while !root.join("claim-ready").exists() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let pid = rustix::process::Pid::from_raw(worker.id().unwrap().try_into().unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::TERM).unwrap();
    sleep(Duration::from_millis(150)).await;
    assert!(!root.join("claim-processed").exists());
    let competing_rows = run_one().await;
    std::fs::remove_file(root.join("claim-processed")).unwrap();
    std::fs::write(root.join("claim-release"), []).unwrap();
    let output = timeout(Duration::from_secs(5), worker.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(root.join("claim-processed").exists(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let rows = json_lines(&stdout);
    assert_eq!(rows.last().unwrap()["reason"], "interrupted", "{stdout}");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 1, "{stdout}");
    assert_eq!(queue.size(None).await.unwrap(), 1);
    assert_eq!(queue.reserved_size(None).await.unwrap(), Some(0));
    let restarted_rows = run_one().await;
    let mut completed = Vec::new();
    for worker_rows in [&rows, &competing_rows, &restarted_rows] {
        let finished: Vec<_> = worker_rows
            .iter()
            .filter(|row| row["status"] == "success" && row["result"] == "deleted")
            .collect();
        assert_eq!(finished.len(), 1, "{worker_rows:?}");
        assert_eq!(finished[0]["attempts"], 1);
        completed.push(finished[0]["uuid"].as_str().unwrap().to_owned());
    }
    assert_eq!(completed[0], expected[0]);
    completed.sort_unstable();
    expected.sort_unstable();
    assert_eq!(completed, expected);
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(queue.reserved_size(None).await.unwrap(), Some(0));
}

async fn verify_declared_updated_event(url: Option<&str>) {
    let id = fastrand::u64(..);
    let root = TempRoot(std::env::temp_dir().join(format!("worker-updated-entry-{id:x}")));
    std::fs::create_dir_all(&root.0).unwrap();
    let database = url.map_or_else(
        || {
            std::fs::File::create(root.0.join("fixture.sqlite")).unwrap();
            json!({"driver":"sqlite", "database":"fixture.sqlite"})
        },
        |url| json!({"url":url}),
    );
    let config = json!({
        "app": {"locale":"en"},
        "database": {"default":"worker","connections":{"worker":database}},
        "cache": {"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}},
        "queue": {
            "default":"database",
            "connections":{"database":{"driver":"database","retry_after":30}},
            "failed":{"driver":"database-uuids","database":"worker","table":"failed_jobs"}
        }
    });
    std::fs::write(root.0.join("queue-fixture.json"), config.to_string()).unwrap();
    let mut app = application(&root.0);
    app.boot().await.unwrap();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    prepare_worker_tables(&db).await;
    let mut schema = db.get_schema_builder();
    schema
        .drop_if_exists("queue_updated_entry_notes")
        .await
        .unwrap();
    schema
        .drop_if_exists("queue_updated_entries")
        .await
        .unwrap();
    schema
        .create("queue_updated_entries", |table| {
            table.id();
            table.string("label", 255);
            table.string("draft", 255);
            table.string("updated_at", 32);
        })
        .await
        .unwrap();
    schema
        .create("queue_updated_entry_notes", |table| {
            table.id();
            table.big_integer("entry_id");
        })
        .await
        .unwrap();
    db.statement(
        "insert into queue_updated_entry_notes (entry_id) values (1)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into queue_updated_entries (id, label, draft, updated_at) values (1, ?, ?, ?)",
        &[
            "初始值".into(),
            "数据库草稿".into(),
            "2002-03-04 05:06:07".into(),
        ],
    )
    .await
    .unwrap();

    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });

    request(address, "entry-update-rollback").await;
    request(address, "entry-create-rollback").await;
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("receipts").count().await.unwrap(), 0);
    assert_eq!(
        db.scalar("select label from queue_updated_entries where id = 1", &[])
            .await
            .unwrap(),
        Value::Text("初始值".into())
    );
    request(address, "entry-create").await;
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    db.statement(
        "update queue_updated_entries set label = ? where id = 1",
        &["创建后修改".into()],
    )
    .await
    .unwrap();
    let output = run(
        &root.0,
        &["queue:work", "--queue=created-entry", "--once", "--json"],
    )
    .await;
    assert_eq!(json_lines(&output)[1]["status"], "success");
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "模型创建队列")
            .count()
            .await
            .unwrap(),
        1
    );
    db.statement(
        "update queue_updated_entries set label = ? where id = 1",
        &["初始值".into()],
    )
    .await
    .unwrap();
    request(address, "entry-update").await;
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "模型更新同步")
            .count()
            .await
            .unwrap(),
        1
    );
    let Value::Text(encoded) = db.scalar("select payload from jobs", &[]).await.unwrap() else {
        panic!("队列载荷应为文本");
    };
    let payload: Payload = serde_json::from_str(&encoded).unwrap();
    assert_eq!(payload.data()["changes"], json!(["label", "updated_at"]));
    assert_eq!(payload.data()["model"]["connection"], "worker");
    assert_eq!(payload.data()["model"]["relations"], json!([]));
    assert!(!encoded.contains("初始值") && !encoded.contains("发布的更新"));
    let run_queue = [
        "queue:work",
        "--queue=updated-entry",
        "--once",
        "--tries=1",
        "--json",
    ];
    let output = run(&root.0, &run_queue).await;
    assert_eq!(json_lines(&output)[1]["status"], "success");
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "模型更新队列")
            .count()
            .await
            .unwrap(),
        1
    );

    // 损坏的模型标识应立即失败，不能当作缺行删除或再次投递。
    request(address, "entry-create").await;
    let Value::Text(encoded) = db.scalar("select payload from jobs", &[]).await.unwrap() else {
        panic!("队列载荷应为文本");
    };
    let mut broken: Json = serde_json::from_str(&encoded).unwrap();
    assert!(broken["data"]["model"].is_object());
    broken["data"]["model"] = json!(false);
    db.statement("update jobs set payload = ?", &[broken.to_string().into()])
        .await
        .unwrap();
    let output = run(
        &root.0,
        &[
            "queue:work",
            "--queue=created-entry",
            "--once",
            "--tries=3",
            "--json",
        ],
    )
    .await;
    let rows = json_lines(&output);
    assert_eq!(rows[1]["status"], "failed", "{output}");
    assert_eq!(rows[1]["attempts"], 1);
    assert_eq!(rows[1]["uuid"], broken["uuid"]);
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(
        db.table("failed_jobs")
            .r#where("uuid", "=", broken["uuid"].as_str().unwrap())
            .count()
            .await
            .unwrap(),
        1
    );

    db.statement(
        "update queue_updated_entries set label = ?, updated_at = ? where id = 1",
        &["初始值".into(), "2002-03-04 05:06:07".into()],
    )
    .await
    .unwrap();
    request(address, "entry-update").await;
    request(address, "entry-create").await;
    db.statement("delete from queue_updated_entries where id = 1", &[])
        .await
        .unwrap();
    let output = run(
        &root.0,
        &["queue:work", "--queue=created-entry", "--once", "--json"],
    )
    .await;
    assert_eq!(json_lines(&output)[1]["status"], "missing_models");
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 1);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "模型创建队列")
            .count()
            .await
            .unwrap(),
        1
    );
    let output = run(&root.0, &run_queue).await;
    assert_eq!(json_lines(&output)[1]["status"], "failed");
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 2);
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", "模型更新队列")
            .count()
            .await
            .unwrap(),
        1
    );
    request(address, "invoice").await;
    let output = run(&root.0, &["queue:work", "--once", "--json"]).await;
    assert_eq!(json_lines(&output)[1]["status"], "success");
    assert_eq!(
        db.scalar("select value from receipts where name = 'invoice'", &[])
            .await
            .unwrap(),
        Value::Integer(42)
    );
    server.abort();
    for table in [
        "queue_updated_entry_notes",
        "queue_updated_entries",
        "receipts",
        "jobs",
        "failed_jobs",
    ] {
        schema.drop_if_exists(table).await.unwrap();
    }
}

#[tokio::test]
async fn declared_model_updates_dispatch_through_http_and_independent_worker() {
    verify_declared_updated_event(None).await;
    for variable in ["TEST_TYPED_POSTGRES_URL", "TEST_TYPED_MYSQL_URL"] {
        if let Ok(url) = std::env::var(variable) {
            verify_declared_updated_event(Some(&url)).await;
        }
    }
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn artisan_worker_redis_retries_failures_and_hydrates_context() {
    let port = std::env::var("TEST_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_QUEUE_REDIS").is_none());
    if let Some(port) = port {
        exercise(Some(port.parse().unwrap()), None).await;
    }
}

#[tokio::test]
async fn artisan_worker_mysql_retries_failures_and_hydrates_context() {
    let url = std::env::var("TEST_WORKER_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_WORKER_MYSQL").is_none());
    if let Some(url) = url {
        exercise(None, Some(&url)).await;
    }
}

#[tokio::test]
async fn artisan_worker_sql_server_retries_failures_and_hydrates_context() {
    let url = std::env::var("TEST_SQL_SERVER_WORKER_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_SQL_SERVER").is_none());
    if let Some(url) = url {
        exercise(None, Some(&url)).await;
    }
}

#[tokio::test]
async fn long_job_hooks_require_a_measured_duration_above_the_threshold_and_are_application_local()
{
    use openrust::{contracts::events::Dispatcher as _, queue::events::JobSnapshot};

    let build_app = || Application::configure_at(std::env::temp_dir()).create();
    let mut first = build_app();
    let mut second = build_app();
    first.boot().await.unwrap();
    second.boot().await.unwrap();

    let count = Arc::new(AtomicUsize::new(0));
    let observed = count.clone();
    first
        .container()
        .make::<QueueManager>()
        .unwrap()
        .when_job_runs_longer_than(Duration::from_secs(1), move |job, elapsed| {
            assert_eq!(job.payload.name(), "threshold-probe");
            assert_eq!(elapsed, Duration::from_millis(1001));
            observed.fetch_add(1, Ordering::Relaxed);
            Box::pin(async { Ok(None) })
        })
        .unwrap();

    for (app, durations) in [
        (&second, [None, Some(999.0), Some(1000.0), Some(1001.0)]),
        (&first, [None, Some(999.0), Some(1000.0), Some(1001.0)]),
    ] {
        let dispatcher = app.container().make::<Dispatcher>().unwrap();
        for duration in durations {
            dispatcher
                .dispatch(
                    Arc::new(JobAttempted {
                        connection_name: "database".into(),
                        job: JobSnapshot {
                            id: "probe".into(),
                            queue: "default".into(),
                            attempts: 1,
                            payload: Payload::new("threshold-probe", ()).unwrap(),
                        },
                        exception: None,
                        duration,
                    }),
                    &mut EventContext::new(),
                )
                .await
                .unwrap();
        }
    }
    assert_eq!(count.load(Ordering::Relaxed), 1);
}

#[cfg(windows)]
#[test]
#[ignore = "Sends an OS console event to the isolated Worker console"]
fn windows_send_worker_ctrl_c() {
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
        fn GenerateConsoleCtrlEvent(event: u32, process_group: u32) -> i32;
    }
    let pid = std::env::var("TEST_WORKER_CONSOLE_PID")
        .unwrap()
        .parse()
        .unwrap();
    let check = |result| assert_ne!(result, 0, "{}", std::io::Error::last_os_error());
    // The detached sender attaches only to the Worker's new console.
    unsafe {
        check(AttachConsole(pid));
        check(SetConsoleCtrlHandler(None, 1));
        check(GenerateConsoleCtrlEvent(0, 0));
    }
}

#[cfg(windows)]
async fn verify_windows_ctrl_c(
    root: &Path,
    db: &openrust::database::Connection,
    queue: &dyn openrust::contracts::queue::Queue,
    address: SocketAddr,
) {
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let count = |name: &'static str| async move {
        db.table("receipts")
            .r#where("name", "=", name)
            .count_column("*")
            .await
            .unwrap()
    };
    let wait = |name: &'static str| async move {
        timeout(Duration::from_secs(10), async {
            while count(name).await == 0 {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("missing receipt {name}"));
    };

    request(address, "signal_gate").await;
    request(address, "control_default").await;
    let mut worker = artisan(root, &["queue:work", "--json", "--sleep=1"])
        .creation_flags(CREATE_NEW_CONSOLE)
        .env("QUEUE_WORKER_TEST_REAL_EXIT", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait("signal_gate").await;

    let sender = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "windows_send_worker_ctrl_c",
            "--ignored",
            "--nocapture",
        ])
        .creation_flags(DETACHED_PROCESS)
        .env("TEST_WORKER_CONSOLE_PID", worker.id().unwrap().to_string())
        .output()
        .await
        .unwrap();
    assert!(sender.status.success(), "{sender:?}");
    wait(WorkerInterrupted::NAME).await;
    assert_eq!(
        db.table("receipts")
            .r#where("name", "=", WorkerInterrupted::NAME)
            .r#where("value", "=", 2)
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert!(worker.try_wait().unwrap().is_none());

    db.statement(
        "insert into receipts (name, value) values ('signal_gate_release', 1)",
        &[],
    )
    .await
    .unwrap();
    let status = timeout(Duration::from_secs(10), worker.wait())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    let rows = captured_worker_output(&mut worker).await;
    assert_eq!(rows.last().unwrap()["reason"], "interrupted");
    assert_eq!(rows.last().unwrap()["jobs_processed"], 1);
    assert_eq!(count("signal_gate_done").await, 1);
    assert_eq!(queue.size(None).await.unwrap(), 1);
    assert_eq!(count("control_default").await, 0);
    run(root, &["queue:work", "--once"]).await;
    assert_eq!(count("control_default").await, 1);
    assert_eq!(queue.size(None).await.unwrap(), 0);
    println!("Windows Ctrl+C completed the current job and retained the next job.");
}
