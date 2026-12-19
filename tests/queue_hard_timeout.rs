//! Runs real Artisan workers and their isolated job executors.
#[cfg(not(any(unix, windows)))]
fn main() {}

#[cfg(any(unix, windows))]
mod acceptance {
    use std::{
        error::Error,
        net::SocketAddr,
        path::{Path, PathBuf},
        process::ExitCode,
        sync::Arc,
        time::{Duration, SystemTime},
    };

    use openrust::contracts::http::Kernel as _;
    use openrust::{
        console::{
            Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
            ConsoleFuture, Input, Output,
        },
        contracts::events::{Event as EventPayload, Listener},
        contracts::{container::Container as _, foundation::Application as _, queue::JobHandler},
        database::{Connection as DatabaseConnection, DatabaseManager, Value as DatabaseValue},
        events::{Delivery, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
        foundation::{
            Application,
            configuration::{ReportDecision, Routing},
            http::Kernel,
            run_application,
        },
        http::{HttpError, HttpFuture, Request, Response},
        log::context::Context,
        queue::{
            Delay, DispatchOptions, DispatchResult, JobContext, JobOptions, Payload, QueueError,
            QueueFuture, QueueManager, QueueResult, UniqueJob,
            console::ClearCommand,
            failed::{FailedJob, FailedJobProviderInterface},
        },
        queue::{
            events::{
                JobAttempted, JobExceptionOccurred, JobFailed, JobProcessed, JobProcessing,
                JobRetryRequested, JobTimedOut, QueueBusy, WorkerInterrupted, WorkerStarting,
            },
            middleware::{FailOnException, JobMiddleware, ThrottlesExceptions},
        },
        redis::{RedisManager, connections::Connection},
        routing::{Router, RoutingError},
        support::{
            ProviderResult, ServiceProvider,
            facades::{Bus, Event, Process, Queue, Schedule},
        },
    };
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    type SetupError = Box<dyn Error + Send + Sync>;

    #[cfg(unix)]
    const TIMEOUT: Duration = Duration::from_millis(350);
    #[cfg(windows)]
    const TIMEOUT: Duration = Duration::from_secs(2);
    const RETRY_AFTER: u64 = if cfg!(windows) { 6 } else { 2 };
    const BLOCKING_TIME: Duration = Duration::from_secs(if cfg!(windows) { 7 } else { 2 });

    #[derive(Debug)]
    struct HardPolicyError;

    impl std::fmt::Display for HardPolicyError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("typed isolated retry denied")
        }
    }

    impl std::error::Error for HardPolicyError {}

    #[derive(Debug)]
    struct FailProbeError;

    impl std::fmt::Display for FailProbeError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("exception matched by FailOnException")
        }
    }

    impl std::error::Error for FailProbeError {}

    struct FailProbe(Probe);

    #[openrust::model::model(table = "worker_restore_rows")]
    struct IsolatedJobRow {
        id: i64,
    }

    #[derive(openrust::queue::Queueable)]
    struct OutcomeProbe {
        marker: String,
    }

    #[openrust::queue::job(name = "worker-outcome", debounce_for = Duration::from_secs(60))]
    impl OutcomeProbe {
        async fn handle(self, attempt: &openrust::queue::Attempt) -> openrust::Result<()> {
            let root = openrust::resolve::<WorkerRoot>().await?;
            let marker = root.0.join(self.marker);
            let _ = openrust::support::defer(
                async move { std::fs::write(marker, b"done") },
                None,
                false,
            )?;
            attempt.delete();
            Ok(())
        }
    }

    #[derive(openrust::queue::Queueable)]
    struct TypedTimeoutProbe;

    #[openrust::queue::job(name = "typed-timeout")]
    impl TypedTimeoutProbe {
        async fn handle(self) -> openrust::Result<()> {
            let root = openrust::resolve::<WorkerRoot>().await?;
            std::fs::write(
                root.0.join("typed-timeout.pid"),
                std::process::id().to_string(),
            )?;
            std::thread::sleep(BLOCKING_TIME);
            std::fs::write(root.0.join("typed-timeout.finished"), [])?;
            Ok(())
        }

        async fn failed(self, error: &openrust::Error) -> openrust::Result<()> {
            let timeout = error
                .downcast_ref::<openrust::queue::JobTimedOut>()
                .expect("隔离任务的终态回调应保留类型化超时原因");
            assert_eq!(timeout.after(), TIMEOUT);
            let root = openrust::resolve::<WorkerRoot>().await?;
            assert_executor_reaped(&root.0, "typed-timeout");
            std::fs::write(
                root.0.join("typed-timeout.failed"),
                std::process::id().to_string(),
            )?;
            Ok(())
        }
    }

    #[derive(openrust::queue::Queueable)]
    struct RestoreIsolatedRow {
        row: IsolatedJobRow,
    }

    #[openrust::queue::job(name = "restore-isolated-row")]
    impl RestoreIsolatedRow {
        async fn handle(self) {
            panic!("已删除的行不应进入处理器");
        }
    }

    impl JobHandler for FailProbe {
        fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
            vec![Arc::new(FailOnException::for_exception::<FailProbeError>())]
        }

        fn handle<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            payload: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            if payload.data() == "missing-model" {
                return Box::pin(async { Err(QueueError::MissingModel("users".into())) });
            }
            if payload.data() == "fail-on-exception" {
                Box::pin(async {
                    Err(QueueError::Execution {
                        source: std::sync::Arc::new(FailProbeError),
                    })
                })
            } else {
                self.0.handle(context, payload)
            }
        }

        fn failed<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            payload: &'a Payload,
            cause: &'a QueueError,
        ) -> QueueFuture<'a, QueueResult<()>> {
            self.0.failed(context, payload, cause)
        }
    }

    struct WorkerRoot(PathBuf);
    struct Probe(PathBuf, bool);
    impl JobHandler for Probe {
        fn unique_job(&self, payload: &Payload) -> Option<UniqueJob> {
            let kind = payload.data().as_str()?;
            kind.starts_with("unique-").then(|| UniqueJob {
                id: kind.into(),
                for_seconds: Some(60),
                via: Some("redis".into()),
                until_processing: kind == "unique-until-processing",
            })
        }

        fn middleware(&self) -> Vec<Arc<dyn JobMiddleware>> {
            if !self.1 {
                return Vec::new();
            }
            vec![Arc::new(
                ThrottlesExceptions::default()
                    .when(|error, _| {
                        std::error::Error::source(error)
                            .is_some_and(|source| source.to_string() == "hard throttle terminal")
                    })
                    .fail_when(|_| true),
            )]
        }

        fn handle<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            payload: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                let root = openrust::resolve::<WorkerRoot>()
                    .await
                    .map_err(QueueError::execution)?;
                assert_eq!(root.0, self.0);
                let kind = payload.data().as_str().unwrap_or_else(|| {
                    assert_eq!(payload.data()["body"].as_str().unwrap().len(), 1024 * 1024);
                    "sqs-overflow"
                });
                if kind.starts_with("sync-") {
                    assert!(context.job_id().is_none());
                }
                let error = |source: std::io::Error| QueueError::Execution {
                    source: std::sync::Arc::new(source),
                };
                if context.attempts() > 1 {
                    std::fs::write(self.0.join("retried"), []).map_err(error)?;
                    return Ok(());
                }
                std::fs::write(
                    self.0.join(format!("{kind}.pid")),
                    std::process::id().to_string(),
                )
                .map_err(error)?;
                match kind {
                    value if value.starts_with("quota-") => {
                        use openrust::rate_limit::{Limit, attempt};
                        let limit = Limit::per_minute(1);
                        attempt(kind, limit).await.unwrap().unwrap();
                        let denied = attempt(kind, limit).await.unwrap().unwrap_err();
                        if kind.ends_with("-explicit") {
                            context.fail_without_retry();
                        }
                        return Err(QueueError::Execution {
                            source: Arc::new(denied),
                        });
                    }
                    "policy-terminal" => {
                        return Err(QueueError::Execution {
                            source: std::sync::Arc::new(HardPolicyError),
                        });
                    }
                    "throttle-terminal" => {
                        return Err(error(std::io::Error::other("hard throttle terminal")));
                    }
                    "sqs-failure"
                    | "beanstalk-failure"
                    | "callback-terminal"
                    | "callback-retry"
                    | "unique-retry"
                    | "unique-failure"
                    | "callback-error"
                    | "callback-sync"
                    | "callback-sync-error"
                    | "sync-fail"
                    | "sync-callback-error" => {
                        if kind == "callback-terminal" {
                            Context::add("callback_attempt_only", json!(true)).unwrap();
                        }
                        return Err(error(std::io::Error::other("original probe error")));
                    }
                    "deadline-refresh" | "deadline-clear" | "sync-success" | "sync-after-error" => {
                    }
                    "listener-first"
                    | "listener-second"
                    | "selection-default"
                    | "selection-priority"
                    | "maintenance-probe"
                    | "callback-follow-up"
                    | "runtime-next"
                    | "isolated-scope-probe"
                    | "bus-now"
                    | "bus-sync"
                    | "bus-after-response"
                    | "bus-queued"
                    | "bus-bulk"
                    | "driver-null"
                    | "driver-deferred"
                    | "driver-background"
                    | "driver-failover"
                    | "driver-primary"
                    | "driver-console"
                    | "driver-worker-deferred"
                    | "beanstalk-probe"
                    | "sqs-probe"
                    | "sqs-overflow"
                    | "external-chain-head"
                    | "external-chain-tail" => {}
                    "driver-detached" | "unique-lifecycle" => {
                        wait_for_file(&self.0, &format!("{kind}.release")).await;
                        std::fs::write(self.0.join(format!("{kind}.done")), []).map_err(error)?;
                    }
                    "driver-worker" => {
                        Queue::dispatch(
                            Payload::new("hard-timeout-probe", "driver-worker-deferred")?,
                            DispatchOptions {
                                connection: Some("deferred".into()),
                                ..Default::default()
                            },
                            None,
                        )
                        .await?;
                        assert!(!self.0.join("driver-worker-deferred.pid").exists());
                    }
                    "listener-timeout" => {
                        Process::run(format!(
                            r#"cd '{}' && printf '%s' "$$" > listener-descendant.pid && exec sleep 4"#,
                            self.0.display()
                        ))
                        .await
                        .map_err(|source| QueueError::Execution {
                            source: std::sync::Arc::new(source),
                        })?;
                    }
                    "runtime-memory" => {
                        static MEMORY: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
                        std::hint::black_box(MEMORY.get_or_init(|| vec![1; 160 * 1024 * 1024]));
                    }
                    "runtime-drain" => {
                        wait_for_file(&self.0, "runtime-job.release").await;
                        std::fs::write(self.0.join("runtime-job.complete"), []).map_err(error)?;
                    }
                    "unique-until-processing" => {
                        wait_for_file(&self.0, "unique.release").await;
                    }
                    "cpu" => loop {
                        std::hint::spin_loop();
                    },
                    "blocking" | "continue" => {
                        if kind == "blocking" {
                            std::fs::write(
                                self.0.join("blocking.reservation"),
                                context.job_id().expect("隔离任务缺少队列记录 ID"),
                            )
                            .map_err(error)?;
                        }
                        std::thread::sleep(BLOCKING_TIME);
                        std::fs::write(self.0.join(format!("{kind}.late")), []).map_err(error)?;
                    }
                    "external" => {
                        #[cfg(windows)]
                        Process::run([
                            std::env::current_exe().map_err(error)?.into_os_string(),
                            "external-fixture".into(),
                            self.0.as_os_str().into(),
                        ])
                        .await
                        .map_err(|source| QueueError::Execution {
                            source: std::sync::Arc::new(source),
                        })?;
                        #[cfg(unix)]
                        Process::run(format!(
                            r#"cd '{}' && printf '%s' "$$" > external-shell.pid; sleep 2 & child=$!; printf '%s' "$child" > external-sleep.pid; printf ready > external.started; wait "$child" && touch external.late"#,
                            self.0.display()
                        )).await.map_err(|source| QueueError::Execution { source: std::sync::Arc::new(source) })?;
                    }
                    _ => unreachable!(),
                }
                Ok(())
            })
        }

        fn retry_until(&self, payload: &Payload) -> QueueResult<Option<SystemTime>> {
            match payload.data().as_str() {
                Some("deadline-refresh") => Ok(Some(SystemTime::now() + Duration::from_secs(60))),
                Some("deadline-clear") => Ok(None),
                Some("deadline-error") => Err(QueueError::Execution {
                    source: std::sync::Arc::new(std::io::Error::other(
                        "retry deadline unavailable",
                    )),
                }),
                _ => Ok(payload.options().retry_until),
            }
        }

        fn failed<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            payload: &'a Payload,
            cause: &'a QueueError,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                use std::io::Write;
                let kind = payload.data().as_str().unwrap();
                if kind.starts_with("sync-") {
                    assert!(context.job_id().is_none());
                }
                if kind.starts_with("quota-") {
                    let QueueError::Execution { source } = cause else {
                        panic!("限流失败丢失执行错误：{cause:?}");
                    };
                    assert_eq!(source.to_string(), "Too Many Attempts.");
                }
                let error = |source: std::io::Error| QueueError::Execution {
                    source: std::sync::Arc::new(source),
                };
                let mut marker = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(self.0.join(format!("{kind}.failed")))
                    .map_err(error)?;
                writeln!(
                    marker,
                    "{}:{}:{}:{cause}",
                    context.connection(),
                    context.queue(),
                    context.attempts()
                )
                .map_err(error)?;
                if kind == "callback-terminal" {
                    assert_eq!(Context::get("callback_trace").unwrap(), Some(json!(kind)));
                    assert_eq!(Context::get("callback_attempt_only").unwrap(), None);
                }
                if kind == "blocking" {
                    std::fs::write(
                        self.0.join("blocking.failed-reservation"),
                        context.job_id().expect("失败回调缺少队列记录 ID"),
                    )
                    .map_err(error)?;
                }
                if matches!(
                    kind,
                    "callback-error" | "callback-sync-error" | "sync-callback-error"
                ) {
                    return Err(error(std::io::Error::other("failure callback error")));
                }
                Ok(())
            })
        }
    }

    struct FailedObserver(PathBuf);

    impl Listener for FailedObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event
                    .downcast_ref::<JobFailed>()
                    .ok_or(EventError::InvalidPayload)?;
                if let Some(kind @ ("callback-terminal" | "callback-error")) =
                    event.job.payload.data().as_str()
                {
                    assert!(self.0.join(format!("{kind}.failed")).is_file());
                    std::fs::write(self.0.join(format!("{kind}.event")), &event.exception).unwrap();
                }
                Ok(None)
            })
        }
    }

    struct TimeoutObserver(PathBuf);

    impl Listener for TimeoutObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event
                    .downcast_ref::<JobTimedOut>()
                    .ok_or(EventError::InvalidPayload)?;
                let kind = if event.job.payload.name() == "typed-timeout" {
                    "typed-timeout"
                } else {
                    event.job.payload.data().as_str().unwrap()
                };
                assert_eq!(event.timeout, TIMEOUT);
                assert_executor_reaped(&self.0, kind);
                #[cfg(windows)]
                if kind == "external" {
                    for member in ["external-shell.pid", "external-sleep.pid"] {
                        let pid = std::fs::read_to_string(self.0.join(member)).unwrap();
                        assert!(
                            !process_exists(&pid),
                            "Job Object member {pid} is still present"
                        );
                    }
                }
                std::fs::write(self.0.join(format!("{kind}.timed_out")), []).unwrap();
                Ok(None)
            })
        }
    }

    #[cfg(unix)]
    fn process_exists(pid: &str) -> bool {
        std::process::Command::new("kill")
            .args(["-0", pid])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    #[cfg(windows)]
    fn process_exists(pid: &str) -> bool {
        let result = std::process::Command::new("tasklist.exe")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .expect("run tasklist");
        assert!(result.status.success());
        String::from_utf8_lossy(&result.stdout).contains(&format!("\"{pid}\""))
    }

    #[cfg(windows)]
    fn external_fixture(mode: &str, root: &Path) -> ExitCode {
        if mode == "external-fixture" {
            std::fs::write(
                root.join("external-shell.pid"),
                std::process::id().to_string(),
            )
            .unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("external-descendant-fixture")
                .arg(root)
                .status()
                .unwrap();
            assert!(status.success());
        } else {
            std::fs::write(
                root.join("external-sleep.pid"),
                std::process::id().to_string(),
            )
            .unwrap();
            std::fs::write(root.join("external.started"), []).unwrap();
            std::thread::sleep(BLOCKING_TIME);
            std::fs::write(root.join("external.late"), []).unwrap();
        }
        ExitCode::SUCCESS
    }

    fn assert_executor_reaped(root: &Path, kind: &str) {
        let pid = std::fs::read_to_string(root.join(format!("{kind}.pid"))).unwrap();
        assert!(
            !process_exists(&pid),
            "{kind} executor {pid} is still present"
        );
    }

    async fn assert_external_processes_reaped(root: &Path) {
        let shell = std::fs::read_to_string(root.join("external-shell.pid")).unwrap();
        let sleep = std::fs::read_to_string(root.join("external-sleep.pid")).unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while process_exists(&shell) || process_exists(&sleep) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("external shell and sleep must be reaped before their natural completion");
    }

    struct RetryObserver(PathBuf);

    impl Listener for RetryObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event
                    .downcast_ref::<JobRetryRequested>()
                    .ok_or(EventError::InvalidPayload)?;
                let job = &event.job;
                let queue = Queue::connection(Some(&job.connection)).unwrap();
                let pending = queue.size(Some(&job.queue)).await.unwrap();
                std::fs::write(
                    self.0.join(format!("retry-{}.json", job.id)),
                    serde_json::to_vec(&json!({"pending":pending, "job":job})).unwrap(),
                )
                .unwrap();
                Ok(None)
            })
        }
    }

    struct BusyObserver(PathBuf);

    impl Listener for BusyObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event
                    .downcast_ref::<QueueBusy>()
                    .ok_or(EventError::InvalidPayload)?;
                std::fs::write(self.0.join("busy.json"), serde_json::to_vec(event).unwrap())
                    .unwrap();
                Ok(None)
            })
        }
    }

    struct SyncObserver(PathBuf);

    impl Listener for SyncObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                use std::io::Write;
                macro_rules! record {
                    ($ty:ty, $value:ident, $duration:expr, $exception:expr) => {
                        if let Some($value) = event.downcast_ref::<$ty>() {
                            let job = &$value.job;
                            if $value.connection_name != "sync" {
                                return Ok(None);
                            }
                            let Some(kind) = job.payload.data().as_str().filter(|kind| kind.starts_with("sync-")) else {
                                return Ok(None);
                            };
                            assert!(job.id.is_empty());
                            assert_eq!(job.queue, "sync");
                            assert_eq!(job.attempts, 1);
                            if event.name() == JobFailed::NAME {
                                assert!(self.0.join(format!("{kind}.failed")).is_file());
                            }
                            let mut journal = std::fs::OpenOptions::new().create(true).append(true)
                                .open(self.0.join(format!("{kind}.events"))).unwrap();
                            writeln!(journal, "{}", json!({
                                "name": event.name(), "duration": $duration, "exception": $exception
                            })).unwrap();
                            if matches!((kind, event.name()), ("sync-before-error", JobProcessing::NAME) | ("sync-after-error", JobProcessed::NAME)) {
                                return Err(EventError::Listener { source: Box::new(std::io::Error::other("sync observer failure")) });
                            }
                            return Ok(None);
                        }
                    };
                }
                record!(JobProcessing, e, Value::Null, Value::Null);
                record!(JobProcessed, e, e.duration, Value::Null);
                record!(JobExceptionOccurred, e, Value::Null, e.exception);
                record!(JobFailed, e, Value::Null, e.exception);
                record!(JobAttempted, e, e.duration, e.exception);
                Err(EventError::InvalidPayload)
            })
        }
    }

    struct WorkerObserver(PathBuf);

    impl Listener for WorkerObserver {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                if event.downcast_ref::<WorkerInterrupted>().is_some() {
                    std::fs::write(self.0.join("worker.interrupted"), []).unwrap();
                    return Ok(None);
                }
                let starting = event
                    .downcast_ref::<WorkerStarting>()
                    .ok_or(EventError::InvalidPayload)?;
                std::fs::write(
                    self.0.join(format!("worker-{}.pid", starting.queue)),
                    std::process::id().to_string(),
                )
                .unwrap();
                Ok(None)
            })
        }
    }

    struct Provider(PathBuf);
    impl ServiceProvider for Provider {
        fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(app.register_services(move |services| {
                services.instance(WorkerRoot(self.0.clone()));
            }))
        }

        fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                Queue::manager()?.register_deduplicator("chain-fifo", |body, url| {
                    let payload: Payload =
                        serde_json::from_str(body).map_err(QueueError::execution)?;
                    assert_eq!(payload.data(), "external-chain-tail");
                    assert!(url.ends_with(".fifo"));
                    let base = PathBuf::from(std::env::var_os("APP_BASE_PATH").unwrap());
                    std::fs::write(
                        base.join("fifo-deduplicator.pid"),
                        std::process::id().to_string(),
                    )
                    .map_err(QueueError::execution)?;
                    Ok(Some("external-chain-tail".into()))
                })?;
                if std::env::var_os("QUEUE_CLEAR_TEST_PROHIBITED").is_some() {
                    ClearCommand::prohibit(true)?;
                }
                if std::env::var_os("RUNNER_TEST_TRACE").is_some() {
                    let observer = Arc::new(WorkerObserver(self.0.clone()));
                    Event::listen(WorkerStarting::NAME, observer.clone(), Delivery::Sync)?;
                    Event::listen(WorkerInterrupted::NAME, observer, Delivery::Sync)?;
                }
                let sync_observer = Arc::new(SyncObserver(self.0.clone()));
                for name in [
                    JobProcessing::NAME,
                    JobProcessed::NAME,
                    JobExceptionOccurred::NAME,
                    JobFailed::NAME,
                    JobAttempted::NAME,
                ] {
                    Event::listen(name, sync_observer.clone(), Delivery::Sync)?;
                }
                Event::listen(
                    JobRetryRequested::NAME,
                    Arc::new(RetryObserver(self.0.clone())),
                    Delivery::Sync,
                )?;
                Event::listen(
                    QueueBusy::NAME,
                    Arc::new(BusyObserver(self.0.clone())),
                    Delivery::Sync,
                )?;
                Queue::pop_using(
                    "probe",
                    Some(Arc::new(|pop, queues| {
                        Box::pin(async move {
                            assert_eq!(queues, "listener-probe");
                            pop.pop(Some("listener-selected")).await
                        })
                    })),
                )?;
                Queue::pop_using(
                    "priority-worker",
                    Some(Arc::new(|pop, queues| {
                        Box::pin(async move {
                            assert_eq!(queues, "selection-default,selection-fallback");
                            pop.pop_now(Some("selection-priority")).await
                        })
                    })),
                )?;
                if std::env::var_os("QUEUE_REMOVE_POP_CALLBACK").is_some() {
                    Queue::pop_using("priority-worker", None)?;
                }
                Queue::register("hard-timeout-probe", Arc::new(Probe(self.0.clone(), false)))?;
                Bus::register_chain_callback("missing-row", |job, _| {
                    Box::pin(async move {
                        use std::io::Write as _;
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(std::env::temp_dir().join(format!("{}.catch", job.uuid())))
                            .unwrap()
                            .write_all(b"1")
                            .unwrap();
                        Ok(())
                    })
                })?;
                Queue::register("hard-throttle-probe", Arc::new(Probe(self.0.clone(), true)))?;
                Queue::register(
                    "fail-on-exception-probe",
                    Arc::new(FailProbe(Probe(self.0.clone(), false))),
                )?;
                Event::listen(
                    JobFailed::NAME,
                    Arc::new(FailedObserver(self.0.clone())),
                    Delivery::Sync,
                )?;
                Event::listen(
                    JobTimedOut::NAME,
                    Arc::new(TimeoutObserver(self.0.clone())),
                    Delivery::Sync,
                )?;
                Ok(())
            })
        }
    }

    fn dispatch_probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let kind = request.route("kind").unwrap();
            Context::add("callback_trace", json!(kind)).unwrap();
            let payload = Payload::new("hard-timeout-probe", kind)?.with_options(JobOptions {
                max_tries: Some(1),
                ..JobOptions::default()
            });
            Queue::dispatch(
                payload,
                DispatchOptions {
                    connection: kind.starts_with("sync-").then(|| "sync".into()),
                    queue: Some("callback-probe".into()),
                    ..DispatchOptions::default()
                },
                None,
            )
            .await?;
            Ok(Response::empty(axum::http::StatusCode::NO_CONTENT))
        })
    }

    fn runtime_probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::empty(axum::http::StatusCode::NO_CONTENT)) })
    }

    fn driver_probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let driver = request.route("driver").unwrap();
            let kind = request.route("kind").unwrap();
            let result = Queue::dispatch(
                Payload::new("hard-timeout-probe", kind)?,
                DispatchOptions {
                    connection: Some(driver.into()),
                    queue: Some("driver-probe".into()),
                    ..Default::default()
                },
                None,
            )
            .await?;
            let status = if result == DispatchResult::Duplicate {
                axum::http::StatusCode::CONFLICT
            } else if request.uri().query().is_some() {
                axum::http::StatusCode::BAD_REQUEST
            } else {
                axum::http::StatusCode::NO_CONTENT
            };
            Ok(Response::empty(status))
        })
    }

    fn bus_probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let payload = |kind| Payload::new("hard-timeout-probe", kind);
            assert!(Bus::has_command_handler("hard-timeout-probe")?);
            assert!(!Bus::has_command_handler("unregistered")?);
            Bus::dispatch_now(payload("bus-now")?).await?;
            assert_eq!(
                Bus::dispatch_sync(payload("bus-sync")?, DispatchOptions::default(), None).await?,
                DispatchResult::Completed,
            );
            Bus::dispatch_after_response(
                payload("bus-after-response")?,
                DispatchOptions::default(),
            )
            .await?;
            let options = || DispatchOptions {
                queue: Some("bus-probe".into()),
                ..Default::default()
            };
            assert!(matches!(
                Bus::dispatch(payload("bus-queued")?, options(), None).await?,
                DispatchResult::Queued(_)
            ));
            let results = Bus::bulk([(payload("bus-bulk")?, options())]).await?;
            assert!(matches!(results.as_slice(), [DispatchResult::Queued(_)]));
            Ok(Response::empty(axum::http::StatusCode::NO_CONTENT))
        })
    }

    fn external_chain(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let driver = request.route("driver").unwrap();
            let queue = match driver {
                "sqs" => std::env::var("TEST_SQS_URL").unwrap(),
                "sqs-fifo" => std::env::var("TEST_SQS_FIFO_CHAIN_URL").unwrap(),
                "sqs-recovery" => format!("{}-recovery", std::env::var("TEST_SQS_URL").unwrap()),
                "beanstalkd" => format!("openrust-chain-{}", std::process::id()),
                _ => unreachable!(),
            };
            let head = Payload::new("hard-timeout-probe", "external-chain-head")?;
            let tail = Payload::new("hard-timeout-probe", "external-chain-tail")?
                .on_connection(if matches!(driver, "sqs-recovery" | "sqs-fifo") {
                    "sqs"
                } else {
                    driver
                })
                .on_queue(queue)
                .delay(Delay::For(Duration::from_secs(4)));
            let tail = if driver == "sqs-fifo" {
                tail.with_deduplicator("chain-fifo").without_delay()
            } else {
                tail
            };
            Bus::chain([head, tail])
                .on_connection("database")
                .on_queue("external-chain")
                .dispatch()
                .await?;
            Ok(Response::empty(axum::http::StatusCode::NO_CONTENT))
        })
    }

    fn routes(_: &Application) -> Result<Router, RoutingError> {
        let mut router = Router::new();
        router.get("/callback/{kind}", dispatch_probe);
        router.get("/runtime", runtime_probe);
        router.get("/bus", bus_probe);
        router.get("/external-chain/{driver}", external_chain);
        router.get("/driver/{driver}/{kind}", driver_probe);
        Ok(router)
    }

    struct DeferredProbeCommand(CommandDefinition, &'static str, &'static str);

    impl Command for DeferredProbeCommand {
        fn definition(&self) -> &CommandDefinition {
            &self.0
        }

        fn handle<'a>(
            &'a self,
            app: &'a Application,
            _: &'a Input,
            _: &'a mut Output,
        ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
            Box::pin(async move {
                let payload = Payload::new("hard-timeout-probe", self.2)
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                Queue::dispatch(
                    payload,
                    DispatchOptions {
                        connection: Some(self.1.into()),
                        ..Default::default()
                    },
                    None,
                )
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
                assert!(!app.base_path().join(format!("{}.pid", self.2)).exists());
                Ok(0)
            })
        }
    }

    fn register_schedule(artisan: &mut Artisan) -> Result<(), ConsoleError> {
        for (command, connection, kind) in [
            ("probe:deferred", "deferred", "driver-console"),
            ("probe:background", "background", "driver-detached"),
        ] {
            artisan.add_command(Box::new(DeferredProbeCommand(
                CommandDefinition::new(clap::Command::new(command)),
                connection,
                kind,
            )))?;
        }
        if std::env::var_os("RUNNER_TEST_SCHEDULE").is_some() {
            Schedule::configure(|schedule| {
                schedule.use_clock(|| SystemTime::UNIX_EPOCH + Duration::from_millis(59_950));
                schedule.use_cache("file");
                let task = schedule.call_with_output(|app, _| {
                    Box::pin(async move {
                        let root = app.base_path();
                        std::fs::write(
                            root.join("runtime-schedule.pid"),
                            std::process::id().to_string(),
                        )
                        .unwrap();
                        std::fs::write(root.join("runtime-schedule.started"), []).unwrap();
                        wait_for_file(root, "runtime-schedule.release").await;
                        std::fs::write(root.join("runtime-schedule.complete"), []).unwrap();
                        Ok(())
                    })
                });
                task.name("runtime-schedule");
                task.without_overlapping();
                Ok(())
            })?;
        }
        Ok(())
    }

    // 这些专用库的 jobs、failed_jobs 会被重建，不能复用应用或其他测试的连接。
    const WORKER_DATABASES: [(&str, &str); 2] = [
        ("mysql", "TEST_WORKER_MYSQL_URL"),
        ("pgsql", "TEST_WORKER_POSTGRES_URL"),
    ];

    fn worker_database(backend: &str) -> (&'static str, Option<String>) {
        for (driver, key) in WORKER_DATABASES {
            if driver == backend {
                return (driver, Some(std::env::var(key).unwrap()));
            }
        }
        ("sqlite", None)
    }

    fn application(root: PathBuf) -> Result<Application, SetupError> {
        let report_root = root.clone();
        Ok(Application::configure_at(root.clone())
            .with_config(|base, env| {
                let name = base.file_name().unwrap().to_str().unwrap();
                let backend = name.rsplit('-').next().unwrap();
                let (database, url) = worker_database(backend);
                let queue = if backend == "redis" { "redis" } else { "database" };
                let mut connections = json!({"sqlite": {"driver": "sqlite", "database": base.join("queue.sqlite")}});
                if let Some(url) = url {
                    connections[database] = json!({"url": url});
                }
                let redis_port = std::env::var("TEST_REDIS_PORT")
                    .ok().and_then(|port| port.parse::<u16>().ok()).unwrap_or(6379);
                let queue_name = env.get_utf8("RUNNER_TEST_QUEUE")?.unwrap_or("default");
                let Value::Object(config) = json!({
                    "app": {"env": env.get_utf8("APP_ENV")?.unwrap_or("testing"),
                        "locale":"en", "fallback_locale":"en",
                        "host": "127.0.0.1",
                        "port": env.get_utf8("APP_PORT")?.unwrap_or("0").parse::<u16>().unwrap(),
                        "disabled_runners": env.get_utf8("APP_DISABLED_RUNNERS")?.unwrap_or_default()
                            .split(',').map(str::trim).filter(|pattern| !pattern.is_empty()).collect::<Vec<_>>(),
                        "maintenance": {"driver": if backend == "redis" { "cache" } else { "file" }, "store": "redis"}
                    },
                    "database": {"default": database, "connections": connections,
                        "redis": {"options": {"prefix": format!("{name}:")}, "default": {"port": redis_port}}
                    },
                    "cache": {"default": if std::env::var_os("TEST_OUTCOMES_ONLY").is_some() { "file" } else { "array" }, "stores": {
                        "array": {"driver": "array"}, "redis": {"driver": "redis", "connection": "default"},
                        "file": {"driver": "file", "path": base.join("runtime-cache")}
                    }},
                    "queue": {"default": env.get_utf8("QUEUE_CONNECTION")?.unwrap_or(queue), "timed_out_exit_code": 124,
                        "kill_on_timeout": std::env::var_os("QUEUE_HARD_TEST_KEEP_RUNNING").is_none(),
                        "connections": {
                            "database": {"driver": "database", "retry_after": RETRY_AFTER,
                                "queue": queue_name},
                            "redis": {"driver": "redis", "retry_after": RETRY_AFTER, "queue": queue_name},
                            "sync": {"driver": "sync"}, "inline": {"driver": "sync"},
                            "null": {"driver": "null"}, "deferred": {"driver": "deferred"},
                            "background": {"driver": "background"},
                            "sqs": {"driver":"sqs", "queue": env.get_utf8("TEST_SQS_URL")?.unwrap_or("http://127.0.0.1:9324/000000000000/default"),
                                "endpoint":env.get_utf8("TEST_SQS_ENDPOINT")?, "region":"us-east-1", "key":"local", "secret":"local",
                                "block_for":0, "visibility_timeout":2,
                                "overflow":{"enabled":std::env::var_os("TEST_SQS_OVERFLOW").is_some(),"store":"redis",
                                    "always":std::env::var("TEST_SQS_OVERFLOW").as_deref() == Ok("always"),
                                    "delete_after_processing":std::env::var("TEST_SQS_OVERFLOW").as_deref() != Ok("retain"),
                                    "ttl_seconds":if std::env::var("TEST_SQS_OVERFLOW").as_deref() == Ok("retain") { Some(60) } else { None },
                                    "flush_on_clear":std::env::var_os("TEST_SQS_OVERFLOW").is_some()}},
                            "beanstalkd": {"driver":"beanstalkd","host":"127.0.0.1",
                                "port": std::env::var("TEST_BEANSTALKD_PORT").ok().and_then(|port| port.parse::<u16>().ok()).unwrap_or(11300),
                                "retry_after":2,"block_for":1},
                            "failover": {"driver": "failover", "connections": ["database", "redis"]}
                        },
                        "failed": {
                            "driver": if std::env::var_os("QUEUE_PRUNE_TEST_NULL").is_some() { "null" } else { "database-uuids" },
                            "database": database,
                            "table": "failed_jobs"
                        }
                    }
                }) else { unreachable!() };
                Ok(config.into_iter().collect())
            })
            .with_providers(vec![Box::new(Provider(root))])
            .with_route_files(Routing::new(routes))
            .with_artisan_commands(register_schedule)
            .with_exceptions(move |exceptions| {
                exceptions.dont_retry::<HardPolicyError>();
                exceptions.report(move |error: &std::io::Error| {
                    if error.to_string() == "failure callback error" {
                        std::fs::write(report_root.join("callback-error.reported"), []).unwrap();
                        ReportDecision::Stop
                    } else {
                        ReportDecision::Continue
                    }
                });
            })
            .try_create()?)
    }

    struct TempRoot(PathBuf);
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn artisan(
        root: &Path,
        options: &[&str],
        keep_running: bool,
    ) -> (Option<i32>, Vec<Value>) {
        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "artisan",
                "queue:work",
                "--json",
                "--timeout=5",
                "--tries=2",
            ])
            .args(options)
            .env("APP_BASE_PATH", root)
            .kill_on_drop(true);
        if keep_running {
            command.env("QUEUE_HARD_TEST_KEEP_RUNNING", "1");
        }
        let result = tokio::time::timeout(Duration::from_secs(8), command.output())
            .await
            .unwrap()
            .unwrap();
        assert!(
            result.status.code().is_some_and(|code| code >= 0),
            "Worker exited abnormally with {}: {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        );
        let stdout = String::from_utf8(result.stdout).unwrap();
        let lines: Vec<Value> = stdout
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(
            result.status.code() != Some(101) && (!lines.is_empty() || result.status.success()),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        (result.status.code(), lines)
    }

    async fn verify_monitor(
        root: &Path,
        queue: &dyn openrust::contracts::queue::Queue,
        redis: Option<&Connection>,
    ) {
        let monitor = |args: &[&str]| {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["artisan", "queue:monitor"])
                .args(args)
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            async move {
                let output = tokio::time::timeout(Duration::from_secs(8), command.output())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
                String::from_utf8(output.stdout).unwrap()
            }
        };
        let busy = root.join("busy.json");
        let target = format!("{}:clear-one,clear-two", queue.get_connection_name());
        let output = monitor(&[&target, "--max=4", "--json"]).await;
        let rows: Vec<Value> = serde_json::from_str(&output).unwrap();
        assert_eq!(rows[0]["connection"], queue.get_connection_name());
        assert_eq!(rows[0]["queue"], "clear-one");
        assert_eq!(rows[0]["size"], 3);
        assert_eq!(rows[0]["pending"], 1);
        assert_eq!(rows[0]["delayed"], 1);
        assert_eq!(rows[0]["reserved"], 1);
        assert!(rows[0]["oldest_pending"].as_u64().unwrap() > 0);
        assert_eq!(rows[0]["status"], "OK");
        assert_eq!(rows[1]["size"], 1);
        assert!(!busy.exists());

        let output = monitor(&[&target, "--max=3", "--json"]).await;
        let rows: Vec<Value> = serde_json::from_str(&output).unwrap();
        assert_eq!(rows[0]["status"], "ALERT");
        assert_eq!(rows[1]["status"], "OK");
        let event: Value = serde_json::from_slice(&std::fs::read(&busy).unwrap()).unwrap();
        assert_eq!(
            event,
            json!({"connection_name": queue.get_connection_name(), "queue": "clear-one", "size": 3})
        );
        std::fs::remove_file(&busy).unwrap();

        let output = monitor(&["clear-one", "--max=4"]).await;
        assert!(output.contains("Pending jobs: 1"), "{output}");
        assert!(output.contains("Delayed jobs: 1"), "{output}");
        assert!(output.contains("Reserved jobs: 1"), "{output}");
        let output = monitor(&["monitor-empty,sync:default", "--json"]).await;
        let rows: Vec<Value> = serde_json::from_str(&output).unwrap();
        assert_eq!(rows[0]["pending"], 0);
        assert!(rows[0]["oldest_pending"].is_null());
        assert_eq!(rows[1]["size"], 0);
        assert_eq!(rows[1]["pending"], 0);
        assert_eq!(rows[1]["delayed"], 0);
        assert_eq!(rows[1]["reserved"], 0);
        assert!(rows[1]["oldest_pending"].is_null());

        if let Some(redis) = redis {
            let key = redis.key("queues:monitor-legacy");
            let raw = json!({"id":"legacy","payload":"{}","attempts":0}).to_string();
            redis
                .command("RPUSH", &[key.as_bytes(), raw.as_bytes()])
                .await
                .unwrap();
            let output = monitor(&["monitor-legacy", "--json"]).await;
            let rows: Vec<Value> = serde_json::from_str(&output).unwrap();
            assert_eq!(rows[0]["pending"], 1);
            assert!(rows[0]["oldest_pending"].is_null());
            queue
                .clearable()
                .unwrap()
                .clear("monitor-legacy")
                .await
                .unwrap();
        }
    }

    async fn verify_clear(
        root: &Path,
        queue: &dyn openrust::contracts::queue::Queue,
        redis: Option<&Connection>,
    ) {
        let clear = |args: &[&str], production: bool, prohibited: bool| {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["artisan", "queue:clear"])
                .args(args)
                .env("APP_BASE_PATH", root)
                .env("APP_ENV", if production { "production" } else { "testing" })
                .kill_on_drop(true);
            if prohibited {
                command.env("QUEUE_CLEAR_TEST_PROHIBITED", "1");
            }
            async move {
                let result = tokio::time::timeout(Duration::from_secs(8), command.output())
                    .await
                    .unwrap()
                    .unwrap();
                (
                    result.status.code(),
                    String::from_utf8(result.stdout).unwrap(),
                    String::from_utf8(result.stderr).unwrap(),
                )
            }
        };
        let payload = Payload::new("hard-timeout-probe", "cpu").unwrap();
        queue.push(&payload, Some("clear-one")).await.unwrap();
        let mut reserved = queue.pop(Some("clear-one")).await.unwrap().unwrap();
        queue.push(&payload, Some("clear-one")).await.unwrap();
        queue
            .later(
                Delay::For(Duration::from_secs(60)),
                &payload,
                Some("clear-one"),
            )
            .await
            .unwrap();
        queue.push(&payload, Some("clear-two")).await.unwrap();
        queue.push(&payload, Some("keep")).await.unwrap();
        assert_eq!(queue.size(Some("clear-one")).await.unwrap(), 3);
        if let Some(redis) = redis {
            let notify = redis.key("queues:clear-one:notify");
            assert_eq!(
                redis.command("EXISTS", &[notify.as_bytes()]).await.unwrap(),
                openrust::redis::Value::Int(1)
            );
        }

        verify_monitor(root, queue, redis).await;

        let selection = [
            "--queue=clear-one, , clear-two, clear-one",
            "--no-interaction",
        ];
        let (code, _, error) = clear(&selection, true, false).await;
        assert_eq!(code, Some(1), "{error}");
        assert!(error.contains("Command cancelled."), "{error}");
        assert_eq!(queue.size(Some("clear-one")).await.unwrap(), 3);
        assert_eq!(queue.size(Some("clear-two")).await.unwrap(), 1);

        let connection = queue.get_connection_name();
        let args = [connection.as_str(), selection[0], "--force"];
        let (code, _, error) = clear(&args, true, true).await;
        assert_eq!(code, Some(1), "{error}");
        assert!(error.contains("Queue clearing is prohibited."), "{error}");
        assert_eq!(queue.size(Some("clear-one")).await.unwrap(), 3);

        let (code, out, error) = clear(&args, true, false).await;
        assert_eq!(code, Some(0), "{error}");
        assert!(
            out.contains("Cleared 4 jobs from the [clear-one, clear-two] queues"),
            "{out}"
        );
        assert_eq!(queue.size(Some("clear-one")).await.unwrap(), 0);
        assert_eq!(queue.size(Some("clear-two")).await.unwrap(), 0);
        if let Some(redis) = redis {
            let notify = redis.key("queues:clear-one:notify");
            let keep_notify = redis.key("queues:keep:notify");
            assert_eq!(
                redis.command("EXISTS", &[notify.as_bytes()]).await.unwrap(),
                openrust::redis::Value::Int(0)
            );
            assert_eq!(
                redis
                    .command("EXISTS", &[keep_notify.as_bytes()])
                    .await
                    .unwrap(),
                openrust::redis::Value::Int(1)
            );
        }
        assert_eq!(queue.size(Some("keep")).await.unwrap(), 1);
        assert!(matches!(
            reserved.delete().await,
            Err(QueueError::LostReservation)
        ));

        let (code, _, error) = clear(&["sync"], false, false).await;
        assert_eq!(code, Some(1), "{error}");
        assert!(
            error.contains("Clearing queues is not supported"),
            "{error}"
        );

        queue.push(&payload, None).await.unwrap();
        let (code, out, error) = clear(&[], false, false).await;
        assert_eq!(code, Some(0), "{error}");
        assert!(
            out.contains("Cleared 1 job from the [default] queue"),
            "{out}"
        );
        assert_eq!(queue.size(None).await.unwrap(), 0);
        assert_eq!(queue.size(Some("keep")).await.unwrap(), 1);
        queue.clearable().unwrap().clear("keep").await.unwrap();
    }

    async fn seed_failures(db: &DatabaseConnection, prefix: &str, count: usize, failed_at: &str) {
        for start in (0..count).step_by(200) {
            let end = (start + 200).min(count);
            let values = vec!["(?, 'database', 'default', '{}', 'fixture error', ?)"; end - start]
                .join(", ");
            let sql = format!(
                "insert into failed_jobs (uuid, connection, queue, payload, exception, failed_at) values {values}"
            );
            let bindings: Vec<DatabaseValue> = (start..end)
                .flat_map(|index| [format!("{prefix}-{index}").into(), failed_at.into()])
                .collect();
            db.statement(&sql, &bindings).await.unwrap();
        }
    }

    async fn verify_prune_failed(root: &Path, app: &Application, db: &DatabaseConnection) {
        let provider = app
            .container()
            .get::<dyn FailedJobProviderInterface>("queue.failer")
            .unwrap();
        let prune = provider.prunable().unwrap();
        let count = |name: &'static str| async move {
            db.table("failed_jobs")
                .r#where("uuid", "=", name)
                .count_column("*")
                .await
                .unwrap()
        };
        seed_failures(db, "prune-before", 1, "1999-12-31 23:59:59").await;
        seed_failures(db, "prune-equal", 1, "2000-01-01 00:00:00").await;
        seed_failures(db, "prune-after", 1, "2000-01-01 00:00:01").await;
        let cutoff = jiff::Timestamp::new(946_684_800, 0).unwrap();
        assert_eq!(prune.prune(cutoff).await.unwrap(), 1);
        assert_eq!(count("prune-before-0").await, 0);
        assert_eq!(count("prune-equal-0").await, 1);
        assert_eq!(count("prune-after-0").await, 1);
        db.table("failed_jobs")
            .r#where("uuid", "like", "prune-%")
            .delete()
            .await
            .unwrap();

        let run = |args: &[&str], null: bool| {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["artisan", "queue:prune-failed"])
                .args(args)
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            if null {
                command.env("QUEUE_PRUNE_TEST_NULL", "1");
            }
            async move {
                tokio::time::timeout(Duration::from_secs(8), command.output())
                    .await
                    .unwrap()
                    .unwrap()
            }
        };
        let now = jiff::Timestamp::now();
        let timestamp = |age| {
            (now - jiff::SignedDuration::from_hours(age))
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        };
        seed_failures(db, "prune-old", 1001, &timestamp(25)).await;
        seed_failures(db, "prune-middle", 1, &timestamp(2)).await;
        seed_failures(db, "prune-fresh", 1, &timestamp(0)).await;

        let output = run(&[], true).await;
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("does not support pruning"));
        assert_eq!(count("prune-old-0").await, 1);
        let removed = |result: std::process::Output| {
            assert!(result.status.success(), "{result:?}");
            let out = String::from_utf8(result.stdout).unwrap();
            out.lines()
                .find_map(|line| line.split_once(" entries deleted."))
                .and_then(|(prefix, _)| prefix.split_whitespace().last())
                .and_then(|count| count.parse::<u64>().ok())
                .unwrap_or_else(|| panic!("{out}"))
        };
        assert_eq!(removed(run(&[], false).await), 1001);
        assert_eq!(count("prune-middle-0").await, 1);
        assert_eq!(removed(run(&[], false).await), 0);
        assert_eq!(removed(run(&["--hours=1"], false).await), 1);
        assert_eq!(count("prune-fresh-0").await, 1);

        seed_failures(db, "prune-concurrent", 31, &timestamp(25)).await;
        let (first, second) = tokio::join!(run(&[], false), run(&[], false));
        assert_eq!(removed(first) + removed(second), 31);
        assert_eq!(count("prune-fresh-0").await, 1);
    }

    async fn verify_queue_drivers(root: &Path, db: &DatabaseConnection) {
        let output = tokio::time::timeout(
            Duration::from_secs(4),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["artisan", "probe:background"])
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("Artisan must exit before the detached job finishes")
        .unwrap();
        assert!(output.status.success(), "{output:?}");
        wait_for_file(root, "driver-detached.pid").await;
        assert!(!root.join("driver-detached.done").exists());
        std::fs::write(root.join("driver-detached.release"), []).unwrap();
        wait_for_file(root, "driver-detached.done").await;

        let output = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["artisan", "probe:deferred"])
            .env("APP_BASE_PATH", root)
            .output()
            .await
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(root.join("driver-console.pid").is_file());
        let mut kernel = Kernel::new(application(root.to_owned()).unwrap());
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let send = |path: &'static str, status: &'static str| async move {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream.write_all(format!("GET /driver/{path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with(status), "{response}");
        };
        send("null/driver-null", "HTTP/1.1 204").await;
        send("deferred/driver-null?skip=1", "HTTP/1.1 400").await;
        send("deferred/driver-deferred", "HTTP/1.1 204").await;
        send("background/driver-background", "HTTP/1.1 204").await;
        for kind in ["driver-deferred", "driver-background"] {
            wait_for_file(root, &format!("{kind}.pid")).await;
        }
        assert!(!root.join("driver-null.pid").exists());
        let pid = |kind| std::fs::read_to_string(root.join(format!("{kind}.pid"))).unwrap();
        assert_eq!(pid("driver-deferred"), std::process::id().to_string());
        assert_ne!(pid("driver-background"), std::process::id().to_string());

        for (connection, skipped, accepted) in [
            (
                "deferred",
                "deferred/unique-lifecycle?skip=1",
                "deferred/unique-lifecycle",
            ),
            (
                "background",
                "background/unique-lifecycle?skip=1",
                "background/unique-lifecycle",
            ),
        ] {
            send(skipped, "HTTP/1.1 400").await;
            let mut manager_app = application(root.to_owned()).unwrap();
            manager_app.boot().await.unwrap();
            let manager = manager_app.container().make::<QueueManager>().unwrap();
            let retry = || {
                manager.dispatch(
                    Payload::new("hard-timeout-probe", "unique-lifecycle").unwrap(),
                    DispatchOptions {
                        connection: Some(connection.into()),
                        ..Default::default()
                    },
                    None,
                )
            };
            // Out-of-lifecycle dispatch errors after acquisition, so it also proves cleanup.
            let wait_until_released = || async {
                tokio::time::timeout(Duration::from_secs(4), async {
                    loop {
                        match retry().await {
                            Ok(DispatchResult::Duplicate) => {
                                tokio::time::sleep(Duration::from_millis(20)).await
                            }
                            Err(error) => {
                                assert!(
                                    std::error::Error::source(&error).is_some_and(|cause| {
                                        cause
                                            .downcast_ref::<openrust::concurrency::Error>()
                                            .is_some_and(|error| {
                                                matches!(
                                                    error,
                                                    openrust::concurrency::Error::OutsideRequest
                                                )
                                            })
                                    }),
                                    "{error:?}"
                                );
                                break;
                            }
                            Ok(result) => panic!("expected a lifecycle error, got {result:?}"),
                        }
                    }
                })
                .await
                .unwrap();
            };
            wait_until_released().await;
            assert!(!root.join("unique-lifecycle.pid").exists());
            send(accepted, "HTTP/1.1 204").await;
            wait_for_file(root, "unique-lifecycle.pid").await;
            send(accepted, "HTTP/1.1 409").await;
            std::fs::write(root.join("unique-lifecycle.release"), []).unwrap();
            wait_for_file(root, "unique-lifecycle.done").await;
            wait_until_released().await;
            for suffix in ["pid", "release", "done"] {
                std::fs::remove_file(root.join(format!("unique-lifecycle.{suffix}"))).unwrap();
            }
        }

        send("failover/driver-primary", "HTTP/1.1 204").await;
        let (status, _) =
            artisan(root, &["database", "--queue=driver-probe", "--once"], false).await;
        assert_eq!(status, Some(0));
        assert!(root.join("driver-primary.pid").exists());
        send("database/driver-worker", "HTTP/1.1 204").await;
        let (status, _) =
            artisan(root, &["database", "--queue=driver-probe", "--once"], false).await;
        assert_eq!(status, Some(0));
        assert!(root.join("driver-worker-deferred.pid").exists());
        db.statement("alter table jobs rename to jobs_unavailable", &[])
            .await
            .unwrap();
        send("failover/driver-failover", "HTTP/1.1 204").await;
        db.statement("alter table jobs_unavailable rename to jobs", &[])
            .await
            .unwrap();
        let (status, _) = artisan(root, &["redis", "--queue=driver-probe", "--once"], false).await;
        assert_eq!(status, Some(0));
        assert!(root.join("driver-failover.pid").exists());
        server.abort();
    }

    async fn verify_fail_on_exception(
        root: &Path,
        app: &Application,
        manager: &QueueManager,
        db: &DatabaseConnection,
    ) {
        let options = || DispatchOptions {
            queue: Some("fail-exception-probe".into()),
            ..Default::default()
        };
        let args = ["--queue=fail-exception-probe", "--once"];
        for isolated in [false, true] {
            let payload = Payload::new("fail-on-exception-probe", "fail-on-exception")
                .unwrap()
                .with_options(JobOptions {
                    hard_timeout: isolated,
                    max_tries: Some(3),
                    ..Default::default()
                });
            manager.dispatch(payload, options(), None).await.unwrap();
            let (status, lines) = artisan(root, &args, false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert_eq!(lines.last().unwrap()["status"], "failed");
            let marker = root.join("fail-on-exception.failed");
            assert!(std::fs::read_to_string(&marker).unwrap().contains(":1:"));
            std::fs::remove_file(marker).unwrap();
        }
        let mut schema = db.get_schema_builder();
        for isolated in [false, true] {
            // 模型表暂不可用时必须重试，不能当成行已删除而直接丢弃。
            schema.drop_if_exists("worker_restore_rows").await.unwrap();
            let payload = Payload::new("restore-isolated-row", json!({"row": 7}))
                .unwrap()
                .with_options(JobOptions {
                    hard_timeout: isolated,
                    max_tries: Some(3),
                    ..Default::default()
                })
                .delete_when_missing_models();
            manager.dispatch(payload, options(), None).await.unwrap();
            let (status, lines) = artisan(root, &args, false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert_eq!(
                lines.last().unwrap()["status"],
                "released_after_exception",
                "{lines:?}"
            );
            schema
                .create("worker_restore_rows", |table| {
                    table.id();
                })
                .await
                .unwrap();
            let (status, lines) = artisan(root, &args, false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert_eq!(
                lines.last().unwrap()["status"],
                "missing_models",
                "{lines:?}"
            );
        }
        for (isolated, typed, discard) in [false, true].into_iter().flat_map(|isolated| {
            [(false, false), (false, true), (true, false), (true, true)]
                .map(|(typed, discard)| (isolated, typed, discard))
        }) {
            let payload = if typed {
                Payload::new("restore-isolated-row", json!({"row": i64::MAX}))
            } else {
                Payload::new("fail-on-exception-probe", "missing-model")
            }
            .unwrap()
            .with_options(JobOptions {
                hard_timeout: isolated,
                max_tries: Some(3),
                ..Default::default()
            });
            let payload = if discard {
                payload.delete_when_missing_models()
            } else {
                payload
            };
            let uuid = payload.uuid().to_owned();
            manager.dispatch(payload, options(), None).await.unwrap();
            let (status, lines) = artisan(root, &args, false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert_eq!(
                lines.last().unwrap()["status"],
                if discard { "missing_models" } else { "failed" }
            );
            assert!(!root.join("missing-model.failed").exists());
            let failure = db
                .table("failed_jobs")
                .r#where("uuid", "=", uuid.as_str())
                .value::<String>("exception")
                .await
                .unwrap();
            if discard {
                assert!(failure.is_none(), "{failure:?}");
            } else {
                let message = failure.unwrap();
                let expected = if typed {
                    "no `IsolatedJobRow` has the key `9223372036854775807` any more"
                } else {
                    "queued model in \"users\" was not found"
                };
                assert!(message.contains(expected), "{message}");
            }
            if !discard {
                let output = tokio::process::Command::new(std::env::current_exe().unwrap())
                    .args(["artisan", "queue:forget", &uuid])
                    .env("APP_BASE_PATH", root)
                    .output()
                    .await
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
            }
        }
        for isolated in [false, true] {
            // 损坏的键不能按模型已删除处理，也不应耗尽重试预算才失败。
            let payload = Payload::new("restore-isolated-row", json!({"row": {"unexpected":true}}))
                .unwrap()
                .with_options(JobOptions {
                    hard_timeout: isolated,
                    max_tries: Some(3),
                    ..Default::default()
                })
                .delete_when_missing_models();
            let uuid = payload.uuid().to_owned();
            manager.dispatch(payload, options(), None).await.unwrap();
            let (status, lines) = artisan(root, &args, false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert_eq!(lines.last().unwrap()["status"], "failed", "{lines:?}");
            let record = db.table("failed_jobs").r#where("uuid", "=", uuid.as_str());
            let message = record.value::<String>("exception").await.unwrap().unwrap();
            assert!(!message.contains("unexpected"), "{message}");
            assert_eq!(record.delete().await.unwrap(), 1);
        }
        for (connection, hard_timeout) in [("sync", false), ("database", false), ("database", true)]
        {
            let head = Payload::new("restore-isolated-row", json!({"row": 7}))
                .unwrap()
                .with_options(JobOptions {
                    hard_timeout,
                    max_tries: Some(3),
                    ..Default::default()
                });
            let uuid = head.uuid().to_owned();
            let marker = std::env::temp_dir().join(format!("{uuid}.catch"));
            let result = app
                .scope(async {
                    Bus::chain([
                        head,
                        Payload::new("hard-timeout-probe", "blocked-tail").unwrap(),
                    ])
                    .on_connection(connection)
                    .on_queue("fail-exception-probe")
                    .catch("missing-row")
                    .dispatch()
                    .await
                })
                .await;
            if connection == "sync" {
                assert!(result.is_err());
            } else {
                result.unwrap();
                let (status, lines) = artisan(root, &[connection, args[0], args[1]], false).await;
                assert_eq!(status, Some(0), "{lines:?}");
                assert_eq!(lines.last().unwrap()["status"], "failed", "{lines:?}");
                assert_eq!(
                    db.table("failed_jobs")
                        .r#where("uuid", "=", uuid.as_str())
                        .delete()
                        .await
                        .unwrap(),
                    1
                );
                assert_eq!(
                    manager
                        .connection(Some("database"))
                        .unwrap()
                        .size(Some("fail-exception-probe"))
                        .await
                        .unwrap(),
                    0
                );
            }
            assert_eq!(std::fs::read(&marker).unwrap(), b"1");
            std::fs::remove_file(marker).unwrap();
        }
        schema.drop("worker_restore_rows").await.unwrap();
        let payload = Payload::new("fail-on-exception-probe", "callback-retry").unwrap();
        manager.dispatch(payload, options(), None).await.unwrap();
        assert_eq!(artisan(root, &args, false).await.0, Some(0));
        assert!(!root.join("callback-retry.failed").exists());
        let (status, lines) = artisan(root, &args, false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["status"], "success");
    }

    async fn request_probe(root: &Path, path: &str) {
        let mut kernel = Kernel::new(application(root.to_owned()).unwrap());
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 204 "), "{response}");
        server.abort();
    }

    async fn verify_bus_dispatch(root: &Path) {
        request_probe(root, "/bus").await;
        for kind in ["bus-now", "bus-sync", "bus-after-response"] {
            wait_for_file(root, &format!("{kind}.pid")).await;
        }
        assert!(!root.join("bus-queued.pid").exists());
        let (status, lines) =
            artisan(root, &["--queue=bus-probe", "--stop-when-empty"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 2);
        assert!(root.join("bus-queued.pid").exists());
        assert!(root.join("bus-bulk.pid").exists());
    }

    async fn verify_unique_jobs(root: &Path, manager: &QueueManager) {
        let publish = |kind, tries| async move {
            manager
                .dispatch(
                    Payload::new("hard-timeout-probe", kind)
                        .unwrap()
                        .with_options(JobOptions {
                            max_tries: Some(tries),
                            ..JobOptions::default()
                        }),
                    DispatchOptions {
                        queue: Some("unique-probe".into()),
                        ..DispatchOptions::default()
                    },
                    None,
                )
                .await
                .unwrap()
        };
        let args = ["--once", "--queue=unique-probe"];
        let (a, b) = tokio::join!(publish("unique-retry", 2), publish("unique-retry", 2));
        assert!(matches!(
            (a, b),
            (DispatchResult::Queued(_), DispatchResult::Duplicate)
                | (DispatchResult::Duplicate, DispatchResult::Queued(_))
        ));
        assert_eq!(artisan(root, &args, false).await.0, Some(0));
        assert_eq!(publish("unique-retry", 2).await, DispatchResult::Duplicate);
        assert_eq!(artisan(root, &args, false).await.0, Some(0));
        assert!(matches!(
            publish("unique-retry", 2).await,
            DispatchResult::Queued(_)
        ));
        for _ in 0..2 {
            assert_eq!(artisan(root, &args, false).await.0, Some(0));
        }
        for _ in 0..2 {
            assert!(matches!(
                publish("unique-failure", 1).await,
                DispatchResult::Queued(_)
            ));
            assert_eq!(
                publish("unique-failure", 1).await,
                DispatchResult::Duplicate
            );
            assert_eq!(artisan(root, &args, false).await.0, Some(0));
            assert!(root.join("unique-failure.failed").is_file());
            std::fs::remove_file(root.join("unique-failure.failed")).unwrap();
        }
        assert!(matches!(
            publish("unique-until-processing", 1).await,
            DispatchResult::Queued(_)
        ));
        assert_eq!(
            publish("unique-until-processing", 1).await,
            DispatchResult::Duplicate
        );
        let run = artisan(root, &args, false);
        let observe = async {
            wait_for_file(root, "unique-until-processing.pid").await;
            let result = publish("unique-until-processing", 1).await;
            std::fs::write(root.join("unique.release"), []).unwrap();
            assert!(matches!(result, DispatchResult::Queued(_)));
        };
        let ((status, _), ()) = tokio::join!(run, observe);
        assert_eq!(status, Some(0));
        assert_eq!(
            publish("unique-until-processing", 1).await,
            DispatchResult::Duplicate
        );
        assert_eq!(artisan(root, &args, false).await.0, Some(0));
    }

    async fn verify_failed_handler(
        root: &Path,
        app: &Application,
        manager: &QueueManager,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        let mut kernel = Kernel::new(application(root.to_owned()).unwrap());
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let named = Some("callback-probe");
        let retry = Payload::new("hard-timeout-probe", "callback-retry").unwrap();
        queue.push(&retry, named).await.unwrap();
        let once = ["--once", "--queue=callback-probe"];
        let (status, _) = artisan(root, &once, false).await;
        assert_eq!(status, Some(0));
        assert!(!root.join("callback-retry.failed").exists());
        assert_eq!(queue.size(named).await.unwrap(), 1);
        let (status, lines) = artisan(root, &once, false).await;
        assert_eq!(status, Some(0));
        assert_eq!(lines.last().unwrap()["status"], "success");
        assert!(!root.join("callback-retry.failed").exists());

        let request = |kind: &'static str| async move {
            tokio::time::timeout(Duration::from_secs(5), async {
                let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
                let request = format!(
                    "GET /callback/{kind} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(request.as_bytes()).await.unwrap();
                let mut response = String::new();
                stream.read_to_string(&mut response).await.unwrap();
                response
            })
            .await
            .unwrap()
        };
        let kinds = ["callback-terminal", "callback-error"];
        for kind in kinds {
            let response = request(kind).await;
            assert!(response.starts_with("HTTP/1.1 204 "), "{response}");
        }
        let next = Payload::new("hard-timeout-probe", "callback-follow-up").unwrap();
        queue.push(&next, named).await.unwrap();
        let (status, lines) = artisan(
            root,
            &["--queue=callback-probe", "--stop-when-empty"],
            false,
        )
        .await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 3);
        let outcomes = lines
            .iter()
            .filter(|line| matches!(line["status"].as_str(), Some("failed" | "success")))
            .collect::<Vec<_>>();
        assert_eq!(outcomes.len(), 3, "{lines:?}");
        assert_eq!(outcomes[2]["uuid"], next.uuid());
        assert_eq!(outcomes[2]["status"], "success");
        let provider = app
            .container()
            .get::<dyn FailedJobProviderInterface>("queue.failer")
            .unwrap();
        for (kind, outcome) in kinds.into_iter().zip(outcomes) {
            assert_eq!(outcome["status"], "failed");
            let uuid = outcome["uuid"].as_str().unwrap();
            let record = provider.find(uuid).await.unwrap().unwrap();
            assert_eq!(record.payload.data().as_str(), Some(kind));
            assert_eq!(
                record.exception,
                "queue job execution failed: original probe error"
            );
            let marker = std::fs::read_to_string(root.join(format!("{kind}.failed"))).unwrap();
            assert!(marker.starts_with(&format!(
                "{}:callback-probe:1:",
                queue.get_connection_name()
            )));
            let event = std::fs::read_to_string(root.join(format!("{kind}.event"))).unwrap();
            assert!(event.contains("original probe error"), "{event}");
        }
        assert_eq!(queue.size(named).await.unwrap(), 0);
        assert!(root.join("callback-error.reported").is_file());
        for kind in [
            "sync-success",
            "sync-fail",
            "sync-callback-error",
            "sync-before-error",
            "sync-after-error",
        ] {
            let response = request(kind).await;
            let status = if kind == "sync-success" { 204 } else { 500 };
            assert!(
                response.starts_with(&format!("HTTP/1.1 {status} ")),
                "{response}"
            );
            let events = std::fs::read_to_string(root.join(format!("{kind}.events"))).unwrap();
            let events = events
                .lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .collect::<Vec<_>>();
            let names = events
                .iter()
                .map(|event| event["name"].as_str().unwrap())
                .collect::<Vec<_>>();
            if kind == "sync-success" {
                assert_eq!(names, ["JobProcessing", "JobProcessed", "JobAttempted"]);
                assert_eq!(events[1]["duration"], events[2]["duration"]);
                assert!(events[2]["exception"].is_null());
            } else {
                let mut expected = vec!["JobProcessing"];
                if kind == "sync-after-error" {
                    expected.push("JobProcessed");
                }
                expected.extend(["JobExceptionOccurred", "JobFailed", "JobAttempted"]);
                assert_eq!(names, expected);
                let error = if matches!(kind, "sync-before-error" | "sync-after-error") {
                    "sync observer failure"
                } else {
                    "original probe error"
                };
                assert!(
                    events.last().unwrap()["exception"]
                        .as_str()
                        .unwrap()
                        .contains(error)
                );
            }
            assert_eq!(
                events.last().unwrap()["duration"].is_null(),
                kind == "sync-before-error"
            );
            assert_eq!(
                root.join(format!("{kind}.pid")).exists(),
                kind != "sync-before-error"
            );
        }
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());

        let sync = manager.connection(Some("sync")).unwrap();
        let payload = Payload::new("hard-timeout-probe", "callback-sync").unwrap();
        let cause = sync.push(&payload, named).await.unwrap_err();
        assert_eq!(
            Error::source(&cause).unwrap().to_string(),
            "original probe error"
        );
        let marker = std::fs::read_to_string(root.join("callback-sync.failed")).unwrap();
        assert!(marker.starts_with("sync:callback-probe:1:"));

        let other = TempRoot(root.with_file_name(format!(
            "openrust-callback-other-{}-sqlite",
            std::process::id()
        )));
        std::fs::create_dir(&other.0).unwrap();
        let mut other_app = application(other.0.clone()).unwrap();
        other_app.boot().await.unwrap();
        let other_sync = other_app
            .container()
            .make::<QueueManager>()
            .unwrap()
            .connection(Some("sync"))
            .unwrap();
        let payload = Payload::new("hard-timeout-probe", "callback-sync-error").unwrap();
        let cause = other_sync.push(&payload, named).await.unwrap_err();
        assert_eq!(
            Error::source(&cause).unwrap().to_string(),
            "failure callback error"
        );
        assert!(other.0.join("callback-sync-error.failed").is_file());
        assert!(!root.join("callback-sync-error.failed").exists());
    }

    async fn verify_retry_selection(
        root: &Path,
        app: &Application,
        db: &DatabaseConnection,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        db.table("failed_jobs").delete().await.unwrap();
        let provider = app
            .container()
            .get::<dyn FailedJobProviderInterface>("queue.failer")
            .unwrap();
        for (id, name) in [
            ("only", "retry-filter"),
            ("1", "retry-other"),
            ("2", "retry-other"),
            ("keep", "retry-other"),
        ] {
            let payload = Payload::new("hard-timeout-probe", id).unwrap();
            let mut stored = serde_json::to_value(&payload).unwrap();
            stored["options"]
                .as_object_mut()
                .unwrap()
                .remove("hard_timeout");
            provider
                .log(&FailedJob {
                    id: id.into(),
                    connection: queue.get_connection_name(),
                    queue: name.into(),
                    payload,
                    exception: "original failure".into(),
                    failed_at: jiff::Timestamp::now()
                        .strftime("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                })
                .await
                .unwrap();
            if id == "only" {
                db.statement(
                    "update failed_jobs set payload = ? where uuid = ?",
                    &[
                        serde_json::to_string_pretty(&stored).unwrap().into(),
                        id.into(),
                    ],
                )
                .await
                .unwrap();
            }
        }
        let retry = |args: &[&str]| {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["artisan", "queue:retry"])
                .args(args)
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            async move {
                let result = tokio::time::timeout(Duration::from_secs(8), command.output())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(result.status.success(), "{result:?}");
                (
                    String::from_utf8(result.stdout).unwrap(),
                    String::from_utf8(result.stderr).unwrap(),
                )
            }
        };
        let (stdout, stderr) = retry(&["--queue=retry-filter", "keep", "--range=1-2"]).await;
        assert!(stdout.contains("Queued failed job only."), "{stdout}");
        assert!(stderr.is_empty(), "{stderr}");
        assert_eq!(provider.ids(None).await.unwrap().len(), 3);
        assert_eq!(queue.size(Some("retry-filter")).await.unwrap(), 1);
        assert_eq!(queue.size(Some("retry-other")).await.unwrap(), 0);
        let event: Value =
            serde_json::from_slice(&std::fs::read(root.join("retry-only.json")).unwrap()).unwrap();
        assert_eq!(event["pending"], 0);
        assert_eq!(event["job"]["exception"], "original failure");

        let (stdout, stderr) =
            retry(&["missing", "--range=2-1", "--range=bad", "--range=2-2"]).await;
        assert!(
            stderr.contains("Unable to find failed job with ID [missing]."),
            "{stderr}"
        );
        assert_eq!(stdout.matches("Queued failed job").count(), 2, "{stdout}");
        assert!(stdout.find("Queued failed job 2.") < stdout.find("Queued failed job 1."));
        assert_eq!(queue.size(Some("retry-other")).await.unwrap(), 2);
        assert_eq!(provider.ids(None).await.unwrap(), ["keep"]);
        let (stdout, stderr) = retry(&["all", "--queue=absent"]).await;
        assert!(stdout.contains("Queued failed job keep."), "{stdout}");
        assert!(stderr.is_empty(), "{stderr}");
        assert_eq!(queue.size(Some("retry-other")).await.unwrap(), 3);
        let (stdout, stderr) = retry(&["--queue=absent"]).await;
        assert!(stdout.contains("No retryable jobs found."), "{stdout}");
        assert!(
            stderr.contains("Unable to find failed jobs for queue [absent]."),
            "{stderr}"
        );
        assert!(provider.ids(None).await.unwrap().is_empty());

        if queue.get_connection_name() == "database" {
            let payload = Payload::new("hard-timeout-probe", "race").unwrap();
            provider
                .log(&FailedJob {
                    id: payload.uuid().into(),
                    connection: "database".into(),
                    queue: "retry-race".into(),
                    payload,
                    exception: "original failure".into(),
                    failed_at: jiff::Timestamp::now()
                        .strftime("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                })
                .await
                .unwrap();
            let args = ["--queue=retry-race"];
            let ((first, _), (second, _)) = tokio::join!(retry(&args), retry(&args));
            assert_eq!(
                first.matches("Queued failed job").count()
                    + second.matches("Queued failed job").count(),
                1
            );
            assert_eq!(queue.size(Some("retry-race")).await.unwrap(), 1);
            assert!(provider.ids(None).await.unwrap().is_empty());
        }
    }

    async fn verify_typed_timeout(root: &Path, app: &Application, db: &DatabaseConnection) {
        use openrust::queue::IntoJobs;
        let uuid = app
            .scope(async {
                let job = TypedTimeoutProbe.into_jobs().unwrap().pop().unwrap();
                let mut options = job.options().clone();
                options.hard_timeout = true;
                options.fail_on_timeout = true;
                options.timeout = Some(TIMEOUT);
                let uuid = job.uuid().to_owned();
                Queue::dispatch(job.with_options(options), DispatchOptions::default(), None)
                    .await
                    .unwrap();
                uuid
            })
            .await;
        let (status, lines) = artisan(root, &["--stop-when-empty"], false).await;
        assert_eq!(status, Some(124), "{lines:?}");
        let stopped = lines.last().unwrap();
        assert_eq!(stopped["reason"], "timed_out");
        assert_eq!(stopped["exit_code"], 124);
        assert_executor_reaped(root, "typed-timeout");
        assert!(!root.join("typed-timeout.finished").exists());
        assert!(root.join("typed-timeout.timed_out").is_file());
        let executor = std::fs::read_to_string(root.join("typed-timeout.pid")).unwrap();
        let reporter = std::fs::read_to_string(root.join("typed-timeout.failed")).unwrap();
        assert_ne!(reporter, executor);
        assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
        let failures = db
            .select(
                "select exception from failed_jobs where uuid = ?",
                &[uuid.into()],
            )
            .await
            .unwrap();
        assert_eq!(failures.len(), 1);
        assert!(
            matches!(failures[0].get("exception"),Some(DatabaseValue::Text(message)) if message == "queued job timed out")
        );
        let (status, lines) = artisan(root, &["--once"], false).await;
        assert_eq!(status, Some(0));
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
    }

    async fn verify_outcomes(root: &Path, app: &Application, db: &DatabaseConnection) {
        use openrust::queue::IntoJobs;
        for hard_timeout in [false, true] {
            let probe = |label: &str| OutcomeProbe {
                marker: format!("{label}-{hard_timeout}"),
            };
            let payload = |label| {
                let job = probe(label).into_jobs().unwrap().pop().unwrap();
                let mut options = job.options().clone();
                options.hard_timeout = hard_timeout;
                job.with_options(options)
            };
            app.scope(async {
                Bus::chain([payload("old"), payload("blocked")])
                    .on_queue("outcomes")
                    .dispatch()
                    .await
                    .unwrap();
                probe("new")
                    .dispatch()
                    .on_queue("outcomes")
                    .delay(Duration::ZERO)
                    .await
                    .unwrap();
            })
            .await;
            let work = |expected: &'static str| async move {
                let (code, lines) = artisan(root, &["--queue=outcomes", "--once"], false).await;
                assert_eq!(code, Some(0), "{lines:?}");
                assert_eq!(lines.last().unwrap()["status"], expected, "{lines:?}");
            };
            work("debounced").await;
            work("deleted").await;
            assert!(!root.join(probe("old").marker).exists());
            assert!(!root.join(probe("blocked").marker).exists());
            assert!(root.join(probe("new").marker).exists());
            assert_eq!(db.table("jobs").count().await.unwrap(), 0);
            // 显式删除表示成功结束当前任务，已声明的后继仍需执行。
            let plain = |label| {
                Payload::new("worker-outcome", json!({"marker":probe(label).marker}))
                    .unwrap()
                    .with_options(JobOptions {
                        hard_timeout,
                        ..Default::default()
                    })
            };
            app.scope(async {
                Bus::chain([plain("head"), plain("tail")])
                    .on_queue("outcomes")
                    .dispatch()
                    .await
                    .unwrap();
            })
            .await;
            for label in ["head", "tail"] {
                work("deleted").await;
                assert!(root.join(probe(label).marker).exists());
            }
            assert_eq!(db.table("jobs").count().await.unwrap(), 0);
            assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
        }
    }

    async fn verify_quota(root: &Path, manager: &QueueManager, db: &DatabaseConnection) {
        for hard_timeout in [false, true] {
            for mode in ["wait", "deadline", "explicit"] {
                let kind = format!("quota-{hard_timeout}-{mode}");
                let payload = Payload::new("hard-timeout-probe", kind.clone())
                    .unwrap()
                    .with_options(JobOptions {
                        hard_timeout,
                        max_exceptions: Some(1),
                        retry_for: Some(Duration::from_secs(if mode == "deadline" {
                            20
                        } else {
                            180
                        })),
                        ..Default::default()
                    });
                manager
                    .dispatch(payload, DispatchOptions::default(), None)
                    .await
                    .unwrap();
                let work = || artisan(root, &["--once"], false);
                let (code, lines) = work().await;
                assert_eq!(code, Some(0), "{kind}: {lines:?}");
                let failed = root.join(format!("{kind}.failed"));
                if mode == "wait" {
                    assert!(
                        lines.iter().any(|line| line["result"] == "released"),
                        "{kind}: {lines:?}"
                    );
                    assert!(!failed.exists());
                    let available = db
                        .table("jobs")
                        .value::<i64>("available_at")
                        .await
                        .unwrap()
                        .unwrap();
                    let created = db
                        .table("jobs")
                        .value::<i64>("created_at")
                        .await
                        .unwrap()
                        .unwrap();
                    let delay = available - created;
                    assert!((59..=65).contains(&delay), "{kind}: {delay}");
                    db.statement("UPDATE jobs SET available_at = 0", &[])
                        .await
                        .unwrap();
                    let (_, retry) = work().await;
                    assert!(
                        retry.iter().any(|line| line["status"] == "success"),
                        "{retry:?}"
                    );
                } else {
                    assert!(
                        lines.iter().any(|line| line["status"] == "failed"),
                        "{kind}: {lines:?}"
                    );
                    let cause = std::fs::read_to_string(failed).unwrap();
                    assert!(cause.starts_with("database:default:1:"), "{kind}: {cause}");
                }
                assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 0);
            }
        }
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 4);
    }

    async fn verify_retry_deadline(
        root: &Path,
        app: &Application,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        let provider = app
            .container()
            .get::<dyn FailedJobProviderInterface>("queue.failer")
            .unwrap();
        let expired = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        for kind in [
            "deadline-refresh",
            "deadline-clear",
            "deadline-fixed",
            "deadline-error",
        ] {
            let payload = Payload::new("hard-timeout-probe", kind)
                .unwrap()
                .with_options(JobOptions {
                    retry_until: Some(expired),
                    ..JobOptions::default()
                });
            provider
                .log(&FailedJob {
                    id: kind.into(),
                    connection: queue.get_connection_name(),
                    queue: kind.into(),
                    payload,
                    exception: "original failure".into(),
                    failed_at: jiff::Timestamp::now()
                        .strftime("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                })
                .await
                .unwrap();
            let mut retry = tokio::process::Command::new(std::env::current_exe().unwrap());
            retry
                .args(["artisan", "queue:retry", kind])
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            let result = tokio::time::timeout(Duration::from_secs(8), retry.output())
                .await
                .unwrap()
                .unwrap();
            if kind == "deadline-error" {
                assert_eq!(result.status.code(), Some(1), "{result:?}");
                assert!(provider.find(kind).await.unwrap().is_some());
                assert_eq!(queue.size(Some(kind)).await.unwrap(), 0);
                continue;
            }
            assert!(result.status.success(), "{result:?}");
            assert!(provider.find(kind).await.unwrap().is_none());
            let mut queued = queue.pop(Some(kind)).await.unwrap().unwrap();
            let deadline = queued.options().retry_until;
            match kind {
                "deadline-refresh" => assert!(deadline.unwrap() > SystemTime::now()),
                "deadline-clear" => assert!(deadline.is_none()),
                "deadline-fixed" => assert_eq!(deadline, Some(expired)),
                _ => unreachable!(),
            }
            queued.release(Duration::ZERO).await.unwrap();
            let (status, lines) =
                artisan(root, &["--once", &format!("--queue={kind}")], false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            let expected = if kind == "deadline-fixed" {
                "failed"
            } else {
                "success"
            };
            assert_eq!(lines.last().unwrap()["status"], expected, "{lines:?}");
        }
    }

    async fn verify_listener(root: &Path, queue: &dyn openrust::contracts::queue::Queue) {
        let command = || {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "artisan",
                    "queue:listen",
                    "--name=probe",
                    "--queue=listener-probe",
                    "--sleep=1",
                    "--rest=0",
                    "--memory=0",
                    "--env=testing",
                ])
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            command
        };
        for kind in ["listener-first", "listener-second"] {
            let payload = Payload::new("hard-timeout-probe", kind).unwrap();
            queue
                .push(&payload, Some("listener-selected"))
                .await
                .unwrap();
        }
        let listener = command()
            .arg("--timeout=5")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if root.join("listener-first.pid").is_file()
                    && root.join("listener-second.pid").is_file()
                    && queue.size(Some("listener-selected")).await.unwrap() == 0
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let first = std::fs::read_to_string(root.join("listener-first.pid")).unwrap();
        let second = std::fs::read_to_string(root.join("listener-second.pid")).unwrap();
        assert_ne!(first, second);
        assert!(
            std::process::Command::new("kill")
                .args(["-TERM", &listener.id().unwrap().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let output = tokio::time::timeout(Duration::from_secs(8), listener.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            stdout.contains("Processing jobs from the [listener-probe] queue."),
            "{stdout}"
        );
        assert_eq!(stdout.matches("hard-timeout-probe").count(), 4, "{stdout}");
        assert_executor_reaped(root, "listener-first");
        assert_executor_reaped(root, "listener-second");

        let payload = Payload::new("hard-timeout-probe", "listener-timeout").unwrap();
        queue
            .push(&payload, Some("listener-selected"))
            .await
            .unwrap();
        let output = tokio::time::timeout(
            Duration::from_secs(8),
            command().arg("--timeout=1").output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("process exceeded its timeout"),
            "{output:?}"
        );
        assert_executor_reaped(root, "listener-timeout");
        assert_executor_reaped(root, "listener-descendant");
        assert_eq!(queue.size(Some("listener-selected")).await.unwrap(), 1);
    }

    async fn verify_named_pop(root: &Path, queue: &dyn openrust::contracts::queue::Queue) {
        for name in ["selection-default", "selection-priority"] {
            let payload = Payload::new("hard-timeout-probe", name).unwrap();
            queue.push(&payload, Some(name)).await.unwrap();
        }
        let args = [
            "--once",
            "--name=priority-worker",
            "--queue=selection-default,selection-fallback",
        ];
        let (status, lines) = artisan(root, &args, false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["queue"], "selection-priority");
        assert!(root.join("selection-priority.pid").is_file());
        assert!(!root.join("selection-default.pid").exists());
        assert_eq!(queue.size(Some("selection-default")).await.unwrap(), 1);
        let (status, lines) = artisan(root, &args, false).await;
        assert_eq!(status, Some(0));
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(queue.size(Some("selection-default")).await.unwrap(), 1);

        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["artisan", "queue:work", "--json"])
            .args(args)
            .env("APP_BASE_PATH", root)
            .env("QUEUE_REMOVE_POP_CALLBACK", "1")
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(8), command.output())
            .await
            .unwrap()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(root.join("selection-default.pid").is_file());
        assert_eq!(queue.size(Some("selection-default")).await.unwrap(), 0);

        for name in ["selection-default", "selection-priority"] {
            let payload = Payload::new("hard-timeout-probe", name).unwrap();
            queue.push(&payload, Some(name)).await.unwrap();
        }
        let mut first = application(root.to_owned()).unwrap();
        let mut second = application(root.to_owned()).unwrap();
        first.boot().await.unwrap();
        second.boot().await.unwrap();
        second
            .container()
            .make::<QueueManager>()
            .unwrap()
            .pop_using("priority-worker", None);
        let command: Vec<_> = std::iter::once("queue:work")
            .chain(args)
            .map(std::ffi::OsString::from)
            .collect();
        assert_eq!(second.handle_command(&command).await.unwrap(), 0);
        assert_eq!(queue.size(Some("selection-default")).await.unwrap(), 0);
        assert_eq!(queue.size(Some("selection-priority")).await.unwrap(), 1);
        assert_eq!(first.handle_command(&command).await.unwrap(), 0);
        assert_eq!(queue.size(Some("selection-priority")).await.unwrap(), 0);
    }

    async fn verify_maintenance(
        root: &Path,
        app: &Application,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        let mode = app.maintenance_mode().unwrap();
        assert!(!app.is_down_for_maintenance().await.unwrap());
        assert!(mode.data().await.unwrap().is_none());
        let state =
            serde_json::Map::from_iter([("status".into(), json!(503)), ("retry".into(), json!(5))]);
        mode.activate(&state).await.unwrap();
        assert!(app.is_down_for_maintenance().await.unwrap());
        assert_eq!(mode.data().await.unwrap(), Some(state));

        let payload = Payload::new("hard-timeout-probe", "maintenance-probe").unwrap();
        let name = Some("maintenance-jobs");
        queue.push(&payload, name).await.unwrap();
        let (status, lines) = artisan(
            root,
            &["--once", "--sleep=0", "--queue=maintenance-jobs"],
            false,
        )
        .await;
        assert_eq!(status, Some(0));
        assert!(lines.is_empty(), "{lines:?}");
        let (status, lines) = artisan(
            root,
            &["--max-time=1", "--sleep=0", "--queue=maintenance-jobs"],
            false,
        )
        .await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["reason"], "max_time");
        assert_eq!(queue.size(name).await.unwrap(), 1);
        assert!(!root.join("maintenance-probe.pid").exists());

        let listen = |force| {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "artisan",
                    "queue:listen",
                    "--queue=maintenance-jobs",
                    "--memory=1",
                    "--sleep=0",
                    "--timeout=5",
                ])
                .env("APP_BASE_PATH", root)
                .kill_on_drop(true);
            if force {
                command.arg("--force");
            }
            async move {
                let output = tokio::time::timeout(Duration::from_secs(8), command.output())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
            }
        };
        listen(false).await;
        assert_eq!(queue.size(name).await.unwrap(), 1);
        listen(true).await;
        assert_eq!(queue.size(name).await.unwrap(), 0);

        queue.push(&payload, name).await.unwrap();
        let (status, lines) = artisan(
            root,
            &["--max-jobs=1", "--force", "--queue=maintenance-jobs"],
            false,
        )
        .await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 1);
        assert_eq!(queue.size(name).await.unwrap(), 0);

        mode.deactivate().await.unwrap();
        mode.deactivate().await.unwrap();
        assert!(!app.is_down_for_maintenance().await.unwrap());
        assert!(mode.data().await.unwrap().is_none());
        queue.push(&payload, name).await.unwrap();
        let (status, lines) = artisan(root, &["--once", "--queue=maintenance-jobs"], false).await;
        assert_eq!(status, Some(0));
        assert_eq!(lines.last().unwrap()["status"], "success");
        assert_eq!(queue.size(name).await.unwrap(), 0);
    }

    async fn wait_for_file(root: &Path, name: &str) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !root.join(name).is_file() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("Missing {name}"));
    }

    fn runtime_process(root: &Path, address: SocketAddr) -> tokio::process::Command {
        runtime_binary(&std::env::current_exe().unwrap(), root, address)
    }

    fn runtime_binary(binary: &Path, root: &Path, address: SocketAddr) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(binary);
        command
            .env("APP_BASE_PATH", root)
            .env("APP_PORT", address.port().to_string())
            .env_remove("APP_DISABLED_RUNNERS")
            .env("RUNNER_TEST_TRACE", "1")
            .env_remove("QUEUE_CONNECTION")
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
        command
    }

    async fn runtime_output(command: &mut tokio::process::Command) -> std::process::Output {
        // 短命令只读取输出和退出码，不需要独立的交互控制台。
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        tokio::time::timeout(Duration::from_secs(10), command.output())
            .await
            .expect("application process did not exit")
            .unwrap()
    }

    #[cfg(windows)]
    fn send_console_ctrl_c() -> ExitCode {
        #[link(name = "Kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
            fn SetConsoleCtrlHandler(
                handler: Option<unsafe extern "system" fn(u32) -> i32>,
                add: i32,
            ) -> i32;
            fn GenerateConsoleCtrlEvent(event: u32, process_group: u32) -> i32;
        }
        let pid = std::env::args().nth(2).unwrap().parse().unwrap();
        let check = |result| assert_ne!(result, 0, "{}", std::io::Error::last_os_error());
        // The detached sender attaches to the test application and ignores the broadcast itself.
        unsafe {
            check(AttachConsole(pid));
            check(SetConsoleCtrlHandler(None, 1));
            check(GenerateConsoleCtrlEvent(0, 0));
        }
        ExitCode::SUCCESS
    }

    async fn interrupt_runtime(child: &tokio::process::Child) {
        let pid = child.id().unwrap().to_string();
        #[cfg(unix)]
        let mut signal = {
            let mut command = tokio::process::Command::new("kill");
            command.args(["-INT", &pid]);
            command
        };
        #[cfg(windows)]
        let mut signal = {
            let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["runtime-ctrl-c", &pid])
                .creation_flags(0x0000_0008); // DETACHED_PROCESS
            command
        };
        assert!(signal.status().await.unwrap().success());
    }

    #[cfg(unix)]
    async fn terminate_runtime(child: &tokio::process::Child) {
        let pid = child.id().unwrap().to_string();
        assert!(
            tokio::process::Command::new("kill")
                .args(["-TERM", &pid])
                .status()
                .await
                .unwrap()
                .success()
        );
    }

    #[cfg(windows)]
    async fn terminate_runtime(child: &tokio::process::Child) {
        interrupt_runtime(child).await;
    }

    async fn wait_for_http(address: SocketAddr) {
        expect_http(address, "/runtime", "HTTP/1.1 204 ").await;
    }

    async fn expect_http(address: SocketAddr, path: &str, status: &str) {
        let response = tokio::time::timeout(Duration::from_secs(10), async {
            let mut stream = loop {
                if let Ok(stream) = tokio::net::TcpStream::connect(address).await {
                    break stream;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            };
            let request =
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            response
        })
        .await
        .expect("HTTP listener became ready");
        assert!(response.starts_with(status), "{response}");
    }

    async fn verify_runtime(
        backend: &str,
        root: &Path,
        db: &DatabaseConnection,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        #[cfg(windows)]
        {
            // 子进程会继承启动器忽略 Ctrl+C 的设置，创建独立控制台前先恢复接收。
            #[link(name = "Kernel32")]
            unsafe extern "system" {
                fn SetConsoleCtrlHandler(
                    handler: Option<unsafe extern "system" fn(u32) -> i32>,
                    add: i32,
                ) -> i32;
            }
            assert_ne!(unsafe { SetConsoleCtrlHandler(None, 0) }, 0);
        }
        let address = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let drain = Payload::new("hard-timeout-probe", "runtime-drain")
            .unwrap()
            .with_options(JobOptions {
                hard_timeout: true,
                ..Default::default()
            });
        queue.push(&drain, None).await.unwrap();

        for patterns in ["queue,schedule", "q*,schedul?"] {
            let mut http = runtime_process(root, address)
                .env("APP_DISABLED_RUNNERS", patterns)
                .env("RUNNER_TEST_SCHEDULE", "1")
                .spawn()
                .unwrap();
            wait_for_http(address).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(queue.size(None).await.unwrap(), 1);
            assert!(!root.join("runtime-drain.pid").exists());
            assert!(!root.join("runtime-schedule.started").exists());
            interrupt_runtime(&http).await;
            assert!(
                tokio::time::timeout(Duration::from_secs(10), http.wait())
                    .await
                    .unwrap()
                    .unwrap()
                    .success()
            );
        }

        let mut unified = runtime_process(root, address)
            .env("RUNNER_TEST_SCHEDULE", "1")
            .spawn()
            .unwrap();
        wait_for_http(address).await;
        wait_for_file(root, "runtime-schedule.started").await;
        wait_for_file(root, "runtime-drain.pid").await;
        let worker_pid = std::fs::read_to_string(root.join("worker-default.pid")).unwrap();
        assert_eq!(worker_pid, unified.id().unwrap().to_string());
        assert_eq!(
            worker_pid,
            std::fs::read_to_string(root.join("runtime-schedule.pid")).unwrap()
        );
        assert_ne!(
            worker_pid,
            std::fs::read_to_string(root.join("runtime-drain.pid")).unwrap()
        );
        let mut competing = runtime_process(root, address);
        competing
            .env("RUNNER_TEST_SCHEDULE", "1")
            .args(["artisan", "schedule:run"]);
        let skipped = runtime_output(&mut competing).await;
        assert!(skipped.status.success(), "{skipped:?}");
        assert!(
            String::from_utf8_lossy(&skipped.stdout).contains("No scheduled commands are ready")
        );
        queue
            .push(
                &Payload::new("hard-timeout-probe", "runtime-next").unwrap(),
                None,
            )
            .await
            .unwrap();
        terminate_runtime(&unified).await;
        tokio::time::timeout(Duration::from_secs(5), async {
            while tokio::net::TcpStream::connect(address).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("HTTP listener closed after Ctrl+C");
        assert!(unified.try_wait().unwrap().is_none());
        std::fs::write(root.join("runtime-job.release"), []).unwrap();
        std::fs::write(root.join("runtime-schedule.release"), []).unwrap();
        assert!(
            tokio::time::timeout(Duration::from_secs(10), unified.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(root.join("runtime-job.complete").is_file());
        assert!(root.join("runtime-schedule.complete").is_file());
        assert_executor_reaped(root, "runtime-drain");
        assert!(!process_exists(&worker_pid));
        assert_eq!(queue.size(None).await.unwrap(), 1);
        assert!(!root.join("runtime-next.pid").exists());

        let mut command = runtime_process(root, address);
        command.args(["artisan", "queue:work", "--stop-when-empty"]);
        let independent = runtime_output(&mut command).await;
        assert!(independent.status.success(), "{independent:?}");
        assert!(root.join("runtime-next.pid").is_file());
        assert!(!String::from_utf8_lossy(&independent.stdout).contains("listening on"));
        verify_artisan_drain(root, address, queue).await;
        std::fs::remove_file(root.join("runtime-schedule.complete")).unwrap();
        let mut command = runtime_process(root, address);
        command
            .env("RUNNER_TEST_SCHEDULE", "1")
            .args(["artisan", "schedule:run"]);
        let independent = runtime_output(&mut command).await;
        assert!(independent.status.success(), "{independent:?}");
        assert!(root.join("runtime-schedule.complete").is_file());

        std::fs::remove_file(root.join("runtime-schedule.complete")).unwrap();
        let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut schedule = runtime_process(root, occupied.local_addr().unwrap())
            .env("APP_DISABLED_RUNNERS", "http,queue")
            .env("RUNNER_TEST_SCHEDULE", "1")
            .spawn()
            .unwrap();
        wait_for_file(root, "runtime-schedule.complete").await;
        interrupt_runtime(&schedule).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(10), schedule.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        drop(occupied);

        for connection in ["inline", ""] {
            let mut command = runtime_process(root, address);
            command
                .env("APP_DISABLED_RUNNERS", "http")
                .env("QUEUE_CONNECTION", connection);
            let empty = runtime_output(&mut command).await;
            if connection.is_empty() {
                assert_eq!(empty.status.code(), Some(1), "{empty:?}");
                assert!(
                    String::from_utf8_lossy(&empty.stderr).contains("queue.default"),
                    "{empty:?}"
                );
            } else {
                assert!(empty.status.success(), "{empty:?}");
            }
            assert!(empty.stdout.is_empty(), "{empty:?}");
        }

        for (managed, name) in [(false, "artisan-parity"), (true, "runtime-parity")] {
            for (kind, fail_on_timeout) in [("external", true), ("cpu", false)] {
                let payload = Payload::new("hard-timeout-probe", kind)
                    .unwrap()
                    .with_options(JobOptions {
                        timeout: Some(TIMEOUT),
                        max_tries: Some(2),
                        fail_on_timeout,
                        hard_timeout: true,
                        ..Default::default()
                    });
                let uuid = payload.uuid().to_owned();
                for suffix in ["pid", "started", "failed", "timed_out"] {
                    let artifact = root.join(format!("{kind}.{suffix}"));
                    if artifact.is_file() {
                        std::fs::remove_file(artifact).unwrap();
                    }
                }
                let mut command = runtime_process(root, address);
                command.env("RUNNER_TEST_QUEUE", name);
                if !managed {
                    command.args(["artisan", "queue:work"]);
                }
                let child = command
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                if managed {
                    wait_for_http(address).await;
                }
                queue.push(&payload, Some(name)).await.unwrap();
                let output =
                    tokio::time::timeout(Duration::from_secs(15), child.wait_with_output())
                        .await
                        .unwrap()
                        .unwrap();
                assert_eq!(output.status.code(), Some(124), "{output:?}");
                assert!(tokio::net::TcpStream::connect(address).await.is_err());
                assert_executor_reaped(root, kind);
                let worker_pid =
                    std::fs::read_to_string(root.join(format!("worker-{name}.pid"))).unwrap();
                assert!(!process_exists(&worker_pid));
                assert!(root.join(format!("{kind}.timed_out")).is_file());
                assert_eq!(
                    root.join(format!("{kind}.failed")).is_file(),
                    fail_on_timeout
                );
                let failures = db
                    .select(
                        "select exception from failed_jobs where uuid = ?",
                        &[uuid.into()],
                    )
                    .await
                    .unwrap();
                if fail_on_timeout {
                    assert!(root.join("external.started").is_file());
                    assert_external_processes_reaped(root).await;
                    assert!(!root.join("external.late").exists());
                    assert_eq!(failures.len(), 1);
                    assert!(matches!(
                        failures[0].get("exception"),
                        Some(DatabaseValue::Text(message)) if message == "queued job timed out"
                    ));
                    assert_eq!(queue.size(Some(name)).await.unwrap(), 0);
                } else {
                    assert!(failures.is_empty());
                    assert_eq!(queue.size(Some(name)).await.unwrap(), 1);
                }
            }
            let retried = root.join("retried");
            if retried.is_file() {
                std::fs::remove_file(&retried).unwrap();
            }
            let mut command = runtime_process(root, address);
            command.env("RUNNER_TEST_QUEUE", name);
            if !managed {
                command.args(["artisan", "queue:work"]);
            }
            let mut child = command.spawn().unwrap();
            wait_for_file(root, "retried").await;
            tokio::time::timeout(Duration::from_secs(5), async {
                while queue.size(Some(name)).await.unwrap() != 0 {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("retry completed and left the queue");
            interrupt_runtime(&child).await;
            assert!(
                tokio::time::timeout(Duration::from_secs(10), child.wait())
                    .await
                    .unwrap()
                    .unwrap()
                    .success()
            );
        }
        verify_runtime_memory(root, address, queue).await;
        assert_eq!(queue.size(None).await.unwrap(), 0);
        verify_main_binary(backend, root, address, db, queue).await;
        println!("Unified application runtime acceptance passed on {backend}");
    }

    async fn verify_artisan_drain(
        root: &Path,
        address: SocketAddr,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        let name = "artisan-drain";
        for marker in [
            "runtime-drain.pid",
            "runtime-job.complete",
            "runtime-job.release",
            "runtime-next.pid",
        ] {
            std::fs::remove_file(root.join(marker)).unwrap();
        }
        let active = Payload::new("hard-timeout-probe", "runtime-drain")
            .unwrap()
            .with_options(JobOptions {
                hard_timeout: true,
                ..Default::default()
            });
        let pending = Payload::new("hard-timeout-probe", "runtime-next").unwrap();
        queue.push(&active, Some(name)).await.unwrap();
        let mut command = runtime_process(root, address);
        command
            .env("RUNNER_TEST_QUEUE", name)
            .args(["artisan", "queue:work"]);
        let mut child = command.spawn().unwrap();
        wait_for_file(root, "runtime-drain.pid").await;
        queue.push(&pending, Some(name)).await.unwrap();
        let signal = root.join("worker.interrupted");
        if signal.is_file() {
            std::fs::remove_file(signal).unwrap();
        }
        terminate_runtime(&child).await;
        wait_for_file(root, "worker.interrupted").await;
        assert!(child.try_wait().unwrap().is_none());
        std::fs::write(root.join("runtime-job.release"), []).unwrap();
        assert!(
            tokio::time::timeout(Duration::from_secs(10), child.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(root.join("runtime-job.complete").is_file());
        assert_executor_reaped(root, "runtime-drain");
        assert_eq!(queue.size(Some(name)).await.unwrap(), 1);
        assert!(!root.join("runtime-next.pid").exists());
        let output = runtime_output(command.arg("--stop-when-empty")).await;
        assert!(output.status.success(), "{output:?}");
        assert!(root.join("runtime-next.pid").is_file());
        assert_eq!(queue.size(Some(name)).await.unwrap(), 0);
    }

    async fn verify_main_binary(
        backend: &str,
        root: &Path,
        address: SocketAddr,
        db: &DatabaseConnection,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        let payload = Payload::new("runtime-unregistered-job", ()).unwrap();
        let uuid = payload.uuid().to_owned();
        queue.push(&payload, Some("main-runtime")).await.unwrap();
        for enabled in [false, true] {
            let mut command = runtime_binary(Path::new(env!("CARGO_BIN_EXE_main")), root, address);
            let (database, url) = worker_database(backend);
            command
                .env("APP_ENV", "testing")
                .env("APP_HOST", "127.0.0.1")
                .env("APP_KEY", "01234567890123456789012345678901")
                .env("CACHE_STORE", "array")
                .env("SESSION_DRIVER", "array")
                .env("DB_CONNECTION", database)
                .env("DB_DATABASE", root.join("queue.sqlite"))
                .env(
                    "QUEUE_CONNECTION",
                    if backend == "redis" {
                        "redis"
                    } else {
                        "database"
                    },
                )
                .env("DB_QUEUE", "main-runtime")
                .env_remove("DB_URL")
                .env("QUEUE_FAILED_DRIVER", "database-uuids");
            if let Some(url) = url {
                command.env("DB_URL", url);
            }
            if backend == "redis" {
                let prefix = format!("{}:", root.file_name().unwrap().to_str().unwrap());
                command
                    .env("REDIS_PREFIX", prefix)
                    .env_remove("REDIS_URL")
                    .env("REDIS_HOST", "127.0.0.1")
                    .env("REDIS_PORT", std::env::var_os("TEST_REDIS_PORT").unwrap())
                    .env("REDIS_QUEUE", "main-runtime");
            }
            if !enabled {
                command.env("APP_DISABLED_RUNNERS", "queue");
            }
            let mut child = command.spawn().unwrap();
            expect_http(address, "/up", "HTTP/1.1 200 ").await;
            if enabled {
                tokio::time::timeout(Duration::from_secs(10), async {
                    while db
                        .select(
                            "select uuid from failed_jobs where uuid = ?",
                            &[uuid.clone().into()],
                        )
                        .await
                        .unwrap()
                        .is_empty()
                    {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await
                .expect("default main did not start the database Worker");
            } else {
                assert_eq!(queue.size(Some("main-runtime")).await.unwrap(), 1);
            }
            terminate_runtime(&child).await;
            assert!(
                tokio::time::timeout(Duration::from_secs(10), child.wait())
                    .await
                    .unwrap()
                    .unwrap()
                    .success()
            );
        }
        assert_eq!(queue.size(Some("main-runtime")).await.unwrap(), 0);
        println!("Stock main default runtime and explicit opt-out acceptance passed on {backend}");
    }

    async fn verify_runtime_memory(
        root: &Path,
        address: SocketAddr,
        queue: &dyn openrust::contracts::queue::Queue,
    ) {
        for (managed, name) in [(false, "artisan-memory"), (true, "runtime-memory")] {
            let pending = Payload::new("hard-timeout-probe", "runtime-next").unwrap();
            let heavy = Payload::new("hard-timeout-probe", "runtime-memory").unwrap();
            let next = root.join("runtime-next.pid");
            if next.is_file() {
                std::fs::remove_file(&next).unwrap();
            }
            queue.push(&heavy, Some(name)).await.unwrap();
            queue.push(&pending, Some(name)).await.unwrap();
            let mut command = runtime_process(root, address);
            command.env("RUNNER_TEST_QUEUE", name);
            if managed {
                let mut child = command.spawn().unwrap();
                wait_for_http(address).await;
                wait_for_file(root, "runtime-next.pid").await;
                assert!(child.try_wait().unwrap().is_none());
                assert_eq!(
                    std::fs::read_to_string(root.join("runtime-memory.pid")).unwrap(),
                    child.id().unwrap().to_string()
                );
                terminate_runtime(&child).await;
                assert!(
                    tokio::time::timeout(Duration::from_secs(10), child.wait())
                        .await
                        .unwrap()
                        .unwrap()
                        .success()
                );
                assert_eq!(queue.size(Some(name)).await.unwrap(), 0);
                continue;
            }
            command.args(["artisan", "queue:work"]);
            let result = runtime_output(&mut command).await;
            assert!(!String::from_utf8_lossy(&result.stdout).contains("listening on"));
            assert_eq!(result.status.code(), Some(12), "{result:?}");
            assert!(
                String::from_utf8_lossy(&result.stdout).contains("STOPPED Memory limit exceeded"),
                "{result:?}"
            );
            assert_eq!(queue.size(Some(name)).await.unwrap(), 1);
            assert!(!next.exists());
            let pid = std::fs::read_to_string(root.join(format!("worker-{name}.pid"))).unwrap();
            assert_eq!(
                std::fs::read_to_string(root.join("runtime-memory.pid")).unwrap(),
                pid
            );
            assert!(!process_exists(&pid));
            let mut command = runtime_process(root, address);
            command.env("RUNNER_TEST_QUEUE", name).args([
                "artisan",
                "queue:work",
                "--stop-when-empty",
            ]);
            let result = runtime_output(&mut command).await;
            assert!(result.status.success(), "{result:?}");
            assert!(next.is_file());
            assert_eq!(queue.size(Some(name)).await.unwrap(), 0);
        }
        println!("Shared and standalone Worker memory policy acceptance passed");
    }

    async fn verify_external_chain(
        root: &Path,
        manager: &QueueManager,
        driver: &str,
        destination: &str,
    ) {
        request_probe(root, &format!("/external-chain/{driver}")).await;
        let source = ["database", "--queue=external-chain", "--stop-when-empty"];
        let (status, lines) = artisan(root, &source, false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert!(root.join("external-chain-head.pid").is_file());
        assert!(!root.join("external-chain-tail.pid").exists());
        let queue = manager.connection(Some(driver)).unwrap();
        assert_eq!(
            queue.delayed_size(Some(destination)).await.unwrap(),
            Some(1)
        );
        assert!(queue.pop_now(Some(destination)).await.unwrap().is_none());
        let queue_arg = format!("--queue={destination}");
        tokio::time::sleep(Duration::from_secs(5)).await;
        let (status, lines) = artisan(root, &[driver, &queue_arg, "--once"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert!(root.join("external-chain-tail.pid").is_file());
        assert_eq!(queue.size(Some(destination)).await.unwrap(), 0);
    }

    async fn verify_sqs_chain_recovery(root: &Path, manager: &QueueManager) {
        let destination = format!("{}-recovery", std::env::var("TEST_SQS_URL").unwrap());
        let queue_name = destination.rsplit('/').next().unwrap();
        let address = std::env::var("TEST_SQS_ENDPOINT").unwrap();
        let address = address.strip_prefix("http://").unwrap();
        let tail = root.join("external-chain-tail.pid");
        std::fs::remove_file(&tail).unwrap();
        request_probe(root, "/external-chain/sqs-recovery").await;
        let source = ["database", "--queue=external-chain", "--once"];
        let (status, lines) = artisan(root, &source, false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert!(
            lines.iter().any(|line| {
                line["status"] == "released_after_exception" && line["result"] == "released"
            }),
            "failed chain publication must release its source for retry: {lines:?}"
        );
        let queue = manager.connection(Some("database")).unwrap();
        assert_eq!(queue.size(Some("external-chain")).await.unwrap(), 1);

        let body = json!({"QueueName": queue_name}).to_string();
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream.write_all(format!(
            "POST / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/x-amz-json-1.0\r\nX-Amz-Target: AmazonSQS.CreateQueue\r\nContent-Length: {}\r\n\r\n{body}",
            body.len(),
        ).as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200 "), "{response}");

        tokio::time::sleep(Duration::from_secs(2)).await;
        let (status, lines) = artisan(root, &source, false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(queue.size(Some("external-chain")).await.unwrap(), 0);
        tokio::time::sleep(Duration::from_secs(4)).await;
        let queue_arg = format!("--queue={destination}");
        let (status, lines) = artisan(root, &["sqs", &queue_arg, "--once"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert!(tail.is_file());
        assert_eq!(
            manager
                .connection(Some("sqs"))
                .unwrap()
                .size(Some(&destination))
                .await
                .unwrap(),
            0
        );
    }

    async fn verify_sqs(
        root: &Path,
        manager: &QueueManager,
        db: &DatabaseConnection,
        redis: &Connection,
    ) {
        let queue = manager.connection(Some("sqs")).unwrap();
        let standard = std::env::var("TEST_SQS_URL").unwrap();
        let fifo = std::env::var("TEST_SQS_FIFO_URL").unwrap();
        let payload = Payload::new("hard-timeout-probe", "sqs-probe").unwrap();
        queue
            .later(Delay::For(Duration::from_secs(1)), &payload, None)
            .await
            .unwrap();
        assert_eq!(queue.delayed_size(None).await.unwrap(), Some(1));
        assert!(queue.pop_now(None).await.unwrap().is_none());
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let mut first = queue.pop_now(None).await.unwrap().unwrap();
        assert_eq!(first.attempts(), 1);
        assert_eq!(first.get_queue(), standard);
        assert!(queue.pop_now(None).await.unwrap().is_none());
        first.release(Duration::ZERO).await.unwrap();
        let second = queue.pop_now(None).await.unwrap().unwrap();
        assert_eq!(second.attempts(), 2);
        tokio::time::sleep(Duration::from_millis(2100)).await;
        let mut third = queue.pop_now(None).await.unwrap().unwrap();
        assert_eq!(third.attempts(), 3);
        third.delete().await.unwrap();

        for value in ["first", "duplicate", "second"] {
            let dedup = if value == "second" { "second" } else { "first" };
            let payload = Payload::new("hard-timeout-probe", value)
                .unwrap()
                .on_group("ordered")
                .with_deduplication_id(dedup);
            queue.push(&payload, Some(&fifo)).await.unwrap();
        }
        let mut job = queue.pop_now(Some(&fifo)).await.unwrap().unwrap();
        assert_eq!(job.payload().data(), "first");
        assert!(queue.pop_now(Some(&fifo)).await.unwrap().is_none());
        job.delete().await.unwrap();
        let mut job = queue.pop_now(Some(&fifo)).await.unwrap().unwrap();
        assert_eq!(job.payload().data(), "second");
        job.delete().await.unwrap();
        assert!(queue.pop_now(Some(&fifo)).await.unwrap().is_none());

        let terminal = Payload::new("hard-timeout-probe", "sqs-failure")
            .unwrap()
            .with_options(JobOptions {
                max_tries: Some(1),
                ..Default::default()
            });
        queue.push(&terminal, None).await.unwrap();
        queue.push(&payload, None).await.unwrap();
        let (status, lines) = artisan(root, &["sqs", "--stop-when-empty"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 2);
        assert!(root.join("sqs-probe.pid").exists());
        assert!(root.join("sqs-failure.failed").exists());
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
        let large = Payload::new(
            "hard-timeout-probe",
            json!({"body":"x".repeat(1024 * 1024)}),
        )
        .unwrap();
        // Overflow acceptance purges the configured Redis database. Use a dedicated instance.
        if let Ok(mode) = std::env::var("TEST_SQS_OVERFLOW") {
            let count = || async {
                let pattern = redis.key("*queue:sqs-payloads:*");
                let openrust::redis::Value::Array(keys) =
                    redis.command("KEYS", &[pattern.as_bytes()]).await.unwrap()
                else {
                    panic!("expected Redis keys");
                };
                keys.len()
            };
            // In always mode, the FIFO duplicate left one unused pointer in the cache.
            let retained = usize::from(mode == "always");
            assert_eq!(count().await, retained);
            queue.push(&payload, None).await.unwrap();
            assert_eq!(count().await, retained * 2);
            queue
                .pop_now(None)
                .await
                .unwrap()
                .unwrap()
                .delete()
                .await
                .unwrap();
            assert_eq!(count().await, retained);
            queue.push(&large, None).await.unwrap();
            assert_eq!(count().await, retained + 1);
            let mut job = queue.pop_now(None).await.unwrap().unwrap();
            assert_eq!(job.payload().data(), large.data());
            job.release(Duration::ZERO).await.unwrap();
            assert_eq!(count().await, retained + 1);
            let mut job = queue.pop_now(None).await.unwrap().unwrap();
            assert_eq!(job.attempts(), 2);
            job.delete().await.unwrap();
            let retained = retained + usize::from(mode == "retain");
            assert_eq!(count().await, retained);
            queue.push(&large, None).await.unwrap();
            let (status, lines) = artisan(root, &["sqs", "--once"], false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert!(root.join("sqs-overflow.pid").exists());
            let retained = retained + usize::from(mode == "retain");
            assert_eq!(count().await, retained);
            if mode == "retain" {
                let pattern = redis.key("*queue:sqs-payloads:*");
                let openrust::redis::Value::Array(keys) =
                    redis.command("KEYS", &[pattern.as_bytes()]).await.unwrap()
                else {
                    panic!("expected Redis keys");
                };
                for key in keys {
                    let openrust::redis::Value::BulkString(key) = key else {
                        panic!("expected Redis key");
                    };
                    let openrust::redis::Value::Int(ttl) =
                        redis.command("TTL", &[&key]).await.unwrap()
                    else {
                        panic!("expected Redis TTL");
                    };
                    assert!((1..=60).contains(&ttl));
                }
            }
            queue.push(&large, None).await.unwrap();
            assert_eq!(count().await, retained + 1);
            assert_eq!(
                queue.clearable().unwrap().clear(&standard).await.unwrap(),
                1
            );
            assert_eq!(count().await, 0);
            return;
        }
        assert!(matches!(
            queue.push(&large, None).await,
            Err(QueueError::InvalidPayload)
        ));
        queue.push(&payload, None).await.unwrap();
        assert_eq!(
            queue.clearable().unwrap().clear(&standard).await.unwrap(),
            1
        );
        assert_eq!(queue.size(None).await.unwrap(), 0);
    }

    async fn verify_beanstalkd(root: &Path, manager: &QueueManager, db: &DatabaseConnection) {
        let queue = manager.connection(Some("beanstalkd")).unwrap();
        let tube = format!("openrust-probe-{}", std::process::id());
        let payload = Payload::new("hard-timeout-probe", "beanstalk-probe").unwrap();
        queue
            .later(
                openrust::queue::Delay::For(Duration::from_secs(1)),
                &payload,
                Some(&tube),
            )
            .await
            .unwrap();
        assert_eq!(queue.delayed_size(Some(&tube)).await.unwrap(), Some(1));
        assert!(queue.pop_now(Some(&tube)).await.unwrap().is_none());
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let mut first = queue.pop_now(Some(&tube)).await.unwrap().unwrap();
        assert_eq!(first.attempts(), 1);
        assert!(queue.pop_now(Some(&tube)).await.unwrap().is_none());
        first.release(Duration::ZERO).await.unwrap();
        let mut stale = queue.pop_now(Some(&tube)).await.unwrap().unwrap();
        assert_eq!(stale.attempts(), 2);
        tokio::time::sleep(Duration::from_millis(2100)).await;
        let mut current = queue.pop_now(Some(&tube)).await.unwrap().unwrap();
        assert_eq!(current.attempts(), 3);
        assert!(matches!(
            stale.delete().await,
            Err(QueueError::LostReservation)
        ));
        current.delete().await.unwrap();
        assert_eq!(queue.size(Some(&tube)).await.unwrap(), 0);

        let (reserved, published) = tokio::join!(queue.pop(Some(&tube)), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            queue.push(&payload, Some(&tube)).await
        });
        let published = published.unwrap().unwrap();
        let mut reserved = reserved.unwrap().unwrap();
        assert_eq!(reserved.get_job_id(), published);
        reserved.delete().await.unwrap();

        let pending = Payload::new("hard-timeout-probe", "beanstalk-probe").unwrap();
        queue.push(&pending, Some(&tube)).await.unwrap();
        let terminal = Payload::new("hard-timeout-probe", "beanstalk-failure")
            .unwrap()
            .with_options(JobOptions {
                max_tries: Some(1),
                ..Default::default()
            });
        queue.push(&terminal, Some(&tube)).await.unwrap();
        let argument = format!("--queue={tube}");
        let (status, lines) =
            artisan(root, &["beanstalkd", &argument, "--stop-when-empty"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 2);
        assert!(root.join("beanstalk-probe.pid").exists());
        assert!(root.join("beanstalk-failure.failed").exists());
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
        assert_eq!(queue.size(Some(&tube)).await.unwrap(), 0);

        let retry = Payload::new("hard-timeout-probe", "callback-retry").unwrap();
        queue.push(&retry, Some(&tube)).await.unwrap();
        assert_eq!(
            artisan(root, &["beanstalkd", &argument, "--once"], false)
                .await
                .0,
            Some(0)
        );
        assert_eq!(queue.pending_size(Some(&tube)).await.unwrap(), Some(1));
        assert_eq!(
            artisan(root, &["beanstalkd", &argument, "--once"], false)
                .await
                .0,
            Some(0)
        );
        assert!(root.join("retried").exists());
        assert_eq!(queue.size(Some(&tube)).await.unwrap(), 0);
    }

    async fn exercise(backend: &str) {
        let root = TempRoot(std::env::temp_dir().join(format!(
            "openrust-hard-timeout-{}-{backend}",
            std::process::id()
        )));
        std::fs::create_dir(&root.0).unwrap();
        std::fs::File::create(root.0.join("queue.sqlite")).unwrap();
        let mut app = application(root.0.clone()).unwrap();
        app.boot().await.unwrap();
        let db = app
            .container()
            .make::<DatabaseManager>()
            .unwrap()
            .connection(None)
            .unwrap();
        let mut schema = db.get_schema_builder();
        for table in ["jobs", "failed_jobs"] {
            schema.drop_if_exists(table).await.unwrap();
        }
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
        let manager = app.container().make::<QueueManager>().unwrap();
        let queue = manager.connection(None).unwrap();
        if std::env::var_os("TEST_TYPED_TIMEOUT_ONLY").is_some() {
            verify_typed_timeout(&root.0, &app, &db).await;
            eprintln!("类型化任务硬超时与重启验收通过 {backend}");
            return;
        }
        if std::env::var_os("TEST_OUTCOMES_ONLY").is_some() {
            assert_eq!(backend, "sqlite");
            verify_outcomes(&root.0, &app, &db).await;
            return;
        }
        if std::env::var_os("TEST_QUOTA_ONLY").is_some() {
            assert_eq!(backend, "sqlite");
            verify_quota(&root.0, &manager, &db).await;
            return;
        }
        if std::env::var_os("TEST_CONTAINER_SCOPE_ONLY").is_some() {
            verify_bus_dispatch(&root.0).await;
            manager
                .dispatch(
                    Payload::new("hard-timeout-probe", "isolated-scope-probe")
                        .unwrap()
                        .with_options(JobOptions {
                            hard_timeout: true,
                            timeout: Some(Duration::from_secs(10)),
                            ..Default::default()
                        }),
                    DispatchOptions::default(),
                    None,
                )
                .await
                .unwrap();
            let (status, lines) = artisan(&root.0, &["--once"], false).await;
            assert_eq!(status, Some(0), "{lines:?}");
            assert!(
                lines.iter().any(|line| line["status"] == "success"),
                "{lines:?}"
            );
            assert!(root.0.join("isolated-scope-probe.pid").is_file());
            eprintln!("Worker and isolated worker container resolution passed on {backend}");
            return;
        }
        if let Ok(destination) = std::env::var("TEST_SQS_FIFO_CHAIN_URL") {
            if backend == "sqlite" {
                request_probe(&root.0, "/external-chain/sqs-fifo").await;
                let marker = root.0.join("fifo-deduplicator.pid");
                assert!(!marker.exists());
                let (status, lines) = artisan(
                    &root.0,
                    &["database", "--queue=external-chain", "--stop-when-empty"],
                    false,
                )
                .await;
                assert_eq!(status, Some(0), "{lines:?}");
                let callback_pid = std::fs::read_to_string(marker).unwrap();
                let head_pid =
                    std::fs::read_to_string(root.0.join("external-chain-head.pid")).unwrap();
                assert_eq!(callback_pid, head_pid);
                assert_ne!(callback_pid, std::process::id().to_string());
                let sqs = manager.connection(Some("sqs")).unwrap();
                assert_eq!(sqs.size(Some(&destination)).await.unwrap(), 1);
                let (status, lines) = artisan(
                    &root.0,
                    &["sqs", &format!("--queue={destination}"), "--once"],
                    false,
                )
                .await;
                assert_eq!(status, Some(0), "{lines:?}");
                let tail_pid =
                    std::fs::read_to_string(root.0.join("external-chain-tail.pid")).unwrap();
                assert_ne!(tail_pid, callback_pid);
                assert_eq!(sqs.size(Some(&destination)).await.unwrap(), 0);
                eprintln!("SQS FIFO chain deduplicator ran in an independent Artisan worker");
            }
            return;
        }
        if std::env::var_os("TEST_SQS_URL").is_some() {
            if backend == "mysql" {
                let redis = app
                    .container()
                    .make::<RedisManager>()
                    .unwrap()
                    .raw_connection(None)
                    .unwrap();
                verify_sqs(&root.0, &manager, &db, &redis).await;
                let destination = std::env::var("TEST_SQS_URL").unwrap();
                verify_external_chain(&root.0, &manager, "sqs", &destination).await;
                verify_sqs_chain_recovery(&root.0, &manager).await;
                assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 1);
                eprintln!("SQS process acceptance passed with MySQL failure storage");
            }
            return;
        }
        if std::env::var_os("TEST_BEANSTALKD_PORT").is_some() {
            if backend != "redis" {
                verify_beanstalkd(&root.0, &manager, &db).await;
                let destination = format!("openrust-chain-{}", std::process::id());
                verify_external_chain(&root.0, &manager, "beanstalkd", &destination).await;
                eprintln!("Beanstalkd process acceptance passed with {backend} failure storage");
            }
            return;
        }
        if std::env::var_os("TEST_QUEUE_DRIVERS_ONLY").is_some() {
            if backend != "sqlite" && std::env::var_os("TEST_REDIS_PORT").is_some() {
                verify_queue_drivers(&root.0, &db).await;
                eprintln!("Queue driver process acceptance passed on {backend}");
            }
            return;
        }
        if std::env::var_os("TEST_FAIL_EXCEPTION_ONLY").is_some() {
            verify_fail_on_exception(&root.0, &app, &manager, &db).await;
            assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 2);
            eprintln!("FailOnException process acceptance passed on {backend}");
            return;
        }
        if std::env::var_os("TEST_BUS_ONLY").is_some() {
            verify_bus_dispatch(&root.0).await;
            eprintln!("Bus dispatch process acceptance passed on {backend}");
            return;
        }
        if std::env::var_os("TEST_UNIQUE_ONLY").is_some() {
            if backend != "sqlite" {
                verify_unique_jobs(&root.0, &manager).await;
                assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 2);
                eprintln!("Unique job process acceptance passed on {backend}");
            }
            return;
        }
        for (kind, fail_on_timeout) in [("cpu", false), ("blocking", true), ("external", true)] {
            let payload = Payload::new("hard-timeout-probe", kind)
                .unwrap()
                .with_options(JobOptions {
                    timeout: Some(TIMEOUT),
                    fail_on_timeout: fail_on_timeout && kind != "external",
                    max_exceptions: (kind == "external").then_some(1),
                    hard_timeout: true,
                    ..Default::default()
                });
            let uuid = payload.uuid().to_owned();
            manager
                .dispatch(payload, DispatchOptions::default(), None)
                .await
                .unwrap();
            let (status, lines) = artisan(&root.0, &["--stop-when-empty"], false).await;
            assert_eq!(status, Some(124), "{lines:?}");
            let stopped = lines.last().unwrap();
            assert_eq!(stopped["reason"], "timed_out");
            assert_eq!(stopped["exit_code"], 124);
            assert_executor_reaped(&root.0, kind);
            if kind == "external" {
                assert_external_processes_reaped(&root.0).await;
            }
            assert!(root.0.join(format!("{kind}.timed_out")).is_file());
            let failures = db
                .select(
                    "select exception from failed_jobs where uuid = ?",
                    &[uuid.into()],
                )
                .await
                .unwrap();
            if fail_on_timeout {
                assert_eq!(queue.size(None).await.unwrap(), 0);
                assert_eq!(failures.len(), 1);
                assert!(matches!(
                    failures[0].get("exception"),
                    Some(DatabaseValue::Text(message)) if message == "queued job timed out"
                ));
            } else {
                assert!(failures.is_empty());
                assert_eq!(queue.size(None).await.unwrap(), 1);
                let (status, lines) = artisan(&root.0, &["--once"], false).await;
                assert_eq!(status, Some(0));
                assert!(lines.is_empty(), "{lines:?}");
                tokio::time::sleep(Duration::from_secs(RETRY_AFTER)).await;
                let (status, lines) = artisan(&root.0, &["--once"], false).await;
                assert_eq!(status, Some(0));
                assert_eq!(lines.last().unwrap()["status"], "success");
                assert!(root.0.join("retried").is_file());
                assert_eq!(queue.size(None).await.unwrap(), 0);
            }
        }
        let payload = Payload::new("hard-timeout-probe", "continue")
            .unwrap()
            .with_options(JobOptions {
                timeout: Some(TIMEOUT),
                hard_timeout: true,
                ..Default::default()
            });
        std::fs::remove_file(root.0.join("retried")).unwrap();
        manager
            .dispatch(payload, DispatchOptions::default(), None)
            .await
            .unwrap();
        let (status, lines) = artisan(&root.0, &["--stop-when-empty"], true).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["reason"], "empty");
        assert_eq!(lines.last().unwrap()["jobs_processed"], 2);
        assert!(root.0.join("continue.timed_out").is_file());
        assert!(root.0.join("retried").is_file());

        manager
            .dispatch(
                Payload::new("hard-throttle-probe", "throttle-terminal")
                    .unwrap()
                    .with_options(JobOptions {
                        hard_timeout: true,
                        ..Default::default()
                    }),
                DispatchOptions::default(),
                None,
            )
            .await
            .unwrap();
        let (status, lines) = artisan(&root.0, &["--once"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["status"], "failed");
        assert_eq!(queue.size(None).await.unwrap(), 0);

        manager
            .dispatch(
                Payload::new("hard-timeout-probe", "policy-terminal")
                    .unwrap()
                    .with_options(JobOptions {
                        hard_timeout: true,
                        ..Default::default()
                    }),
                DispatchOptions::default(),
                None,
            )
            .await
            .unwrap();
        let (status, lines) = artisan(&root.0, &["--once"], false).await;
        assert_eq!(status, Some(0), "{lines:?}");
        assert_eq!(lines.last().unwrap()["status"], "failed");
        assert_eq!(queue.size(None).await.unwrap(), 0);

        assert!(root.0.join("external.started").is_file());
        tokio::time::sleep(BLOCKING_TIME).await;
        assert!(!root.0.join("blocking.late").exists());
        assert!(!root.0.join("external.late").exists());
        assert!(!root.0.join("continue.late").exists());
        let redis = (backend == "redis").then(|| {
            app.container()
                .make::<RedisManager>()
                .unwrap()
                .raw_connection(None)
                .unwrap()
        });
        verify_bus_dispatch(&root.0).await;
        verify_fail_on_exception(&root.0, &app, &manager, &db).await;
        db.statement(
            "delete from failed_jobs where queue = 'fail-exception-probe'",
            &[],
        )
        .await
        .unwrap();
        verify_clear(&root.0, &*queue, redis.as_deref()).await;
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 4);
        assert!(!root.0.join("cpu.failed").exists());
        assert!(root.0.join("blocking.failed").is_file());
        let reservation = std::fs::read_to_string(root.0.join("blocking.reservation")).unwrap();
        assert!(!reservation.is_empty());
        assert_eq!(
            reservation,
            std::fs::read_to_string(root.0.join("blocking.failed-reservation")).unwrap()
        );
        assert!(root.0.join("external.failed").is_file());
        assert!(!root.0.join("continue.failed").exists());
        verify_failed_handler(&root.0, &app, &manager, &*queue).await;
        assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 6);
        if backend != "sqlite" && std::env::var_os("TEST_REDIS_PORT").is_some() {
            verify_unique_jobs(&root.0, &manager).await;
            assert_eq!(db.table("failed_jobs").count_column("*").await.unwrap(), 8);
            db.statement("delete from failed_jobs where queue = 'unique-probe'", &[])
                .await
                .unwrap();
            eprintln!("Unique job process acceptance passed on {backend}");
        }
        if cfg!(unix) {
            if backend != "redis" {
                verify_prune_failed(&root.0, &app, &db).await;
            }
            verify_retry_selection(&root.0, &app, &db, &*queue).await;
            verify_retry_deadline(&root.0, &app, &*queue).await;
            verify_listener(&root.0, &*queue).await;
            verify_named_pop(&root.0, &*queue).await;
            verify_maintenance(&root.0, &app, &*queue).await;
        }
        verify_runtime(backend, &root.0, &db, &*queue).await;
        for table in ["jobs", "failed_jobs"] {
            schema.drop_if_exists(table).await.unwrap();
        }
        println!("queue hard timeout process acceptance passed on {backend}");
    }

    pub fn run() -> ExitCode {
        #[cfg(windows)]
        if std::env::args().nth(1).as_deref() == Some("runtime-ctrl-c") {
            return send_console_ctrl_c();
        }
        #[cfg(windows)]
        if let Some(mode) = std::env::args().nth(1)
            && matches!(
                mode.as_str(),
                "external-fixture" | "external-descendant-fixture"
            )
        {
            return external_fixture(&mode, Path::new(&std::env::args_os().nth(2).unwrap()));
        }
        // 此测试同时充当 Artisan 子进程，栈大小与 build.rs 中的 Windows 主程序一致。
        #[cfg(windows)]
        {
            std::thread::Builder::new()
                .name("queue-acceptance".into())
                .stack_size(16 * 1024 * 1024)
                .spawn(entry)
                .expect("无法启动队列验收线程")
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        }
        #[cfg(unix)]
        entry()
    }

    #[tokio::main(flavor = "current_thread")]
    async fn entry() -> ExitCode {
        if std::env::var_os("APP_BASE_PATH").is_some()
            || std::env::args_os()
                .nth(1)
                .is_some_and(|argument| argument == "artisan")
        {
            run_artisan().await
        } else {
            run_acceptance().await
        }
    }

    async fn run_artisan() -> ExitCode {
        Box::pin(run_application(|| {
            application(PathBuf::from(std::env::var_os("APP_BASE_PATH").unwrap()))
        }))
        .await
    }

    async fn run_acceptance() -> ExitCode {
        #[cfg(windows)]
        {
            assert!(process_exists(&std::process::id().to_string()));
            let unassigned = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["artisan", "__queue-execute-reservation"])
                .env_remove("APP_BASE_PATH")
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert_eq!(unassigned.status.code(), Some(1));
            assert!(
                String::from_utf8_lossy(&unassigned.stderr)
                    .contains("Queue job execution process failed:")
            );
        }
        // 大型异步场景的轮询状态放在堆上，避免叠加占用入口栈。
        if let Ok(backend) = std::env::var("TEST_WORKER_BACKEND") {
            match backend.as_str() {
                "sqlite" => (),
                "redis" => assert!(std::env::var_os("TEST_REDIS_PORT").is_some()),
                _ => assert!(
                    WORKER_DATABASES.iter().any(|(driver, key)| {
                        *driver == backend && std::env::var_os(key).is_some()
                    }),
                    "未配置队列测试后端：{backend}"
                ),
            }
            Box::pin(exercise(&backend)).await;
            return ExitCode::SUCCESS;
        }
        Box::pin(exercise("sqlite")).await;
        for (backend, key) in WORKER_DATABASES {
            if std::env::var_os(key).is_some() {
                Box::pin(exercise(backend)).await;
            }
        }
        if std::env::var_os("TEST_REDIS_PORT").is_some() {
            Box::pin(exercise("redis")).await;
        }
        ExitCode::SUCCESS
    }
}

#[cfg(any(unix, windows))]
fn main() -> std::process::ExitCode {
    acceptance::run()
}
