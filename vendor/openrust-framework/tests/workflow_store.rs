use std::time::Duration;

use openrust::{
    container::Inject,
    contracts::foundation::Application as _,
    database::migrations::MigrationEntry,
    foundation::configuration::Routing,
    support::facades::Route,
    testing::TestApp,
    time::Timestamp,
    workflow::{
        RunId, Status,
        store::{
            Claim, Created, Delivery, Entry, EntryStatus, Filter, Kind, MemoryStore, NewRun,
            Outcome, Store, Waited,
        },
    },
};
use serde_json::json;

#[path = "workflow_store/acknowledgement.rs"]
mod acknowledgement;

#[derive(openrust::queue::Queueable)]
struct ReplayWorkflow;

#[openrust::workflow::workflow(name = "test.workflow.replay", queue = "workflow")]
impl ReplayWorkflow {
    async fn handle(
        self,
        run: &openrust::workflow::Run,
        settings: openrust::config::Section<openrust::config::workflow::Workflow>,
        _manager: Inject<openrust::workflow::StoreManager>,
    ) -> openrust::Result<u32> {
        assert!(!settings.default.is_empty());
        let initial = run
            .step("calculate", async {
                assert_eq!(openrust::workflow::current_step().attempt(), 1);
                Ok(40u32)
            })
            .await?;
        let result = run.wait_for::<u32>("replay-approval").await?;
        run.set_attribute("phase", "completed");
        Ok(initial + result)
    }
}

mod workflow_migration {
    openrust::workflow::tables!();
}
mod queue_migration {
    openrust::queue::tables!();
}

#[tokio::test]
async fn workflow_signed_resume_link_delivers_to_waiting_run() {
    verify_signed_resume_links::<false>().await;
}

#[tokio::test]
async fn database_workflow_signed_resume_links_deliver_to_waiting_runs() {
    verify_signed_resume_links::<true>().await;
}

async fn verify_resume_origin_over_http(app: &TestApp) {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;

    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();

    for (target, accepted) in [("link", 202), ("custom", 200)] {
        let started: serde_json::Value = client
            .get(format!("{base}/start-link"))
            .header("host", "resume.example")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let link: http::Uri = started[target].as_str().unwrap().parse().unwrap();
        assert_eq!(link.host(), Some("resume.example"));
        let url = format!("{base}{}", link.path_and_query().unwrap());
        let request = |host| client.get(&url).header("host", host).send();
        for host in ["other.example", "resume.example:8080"] {
            assert_eq!(request(host).await.unwrap().status(), 403);
        }
        let response = request("RESUME.Example:80").await.unwrap();
        assert_eq!(response.status(), accepted);
        let repeated = request("resume.example").await.unwrap();
        if target == "custom" {
            assert_eq!(response.text().await.unwrap(), "2:Delivered");
            assert_eq!(repeated.text().await.unwrap(), "2:NotFound");
        } else {
            assert_eq!(repeated.status(), 404);
        }
    }
    server.abort();
}

async fn verify_signed_resume_links<const DATABASE: bool>() {
    use openrust::{
        database::migrations::MigrationEntry,
        support::{Date, DateTimezone},
        workflow,
    };
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    fn deadline() -> Timestamp {
        Timestamp::from_second(1_800_000_000).unwrap()
    }
    async fn confirmation(resume: workflow::Resume<u32>) -> openrust::Result<String> {
        Ok(format!("{}:{:?}", resume.value, resume.outcome))
    }
    async fn text_confirmation(resume: workflow::Resume<String>) -> openrust::Result<String> {
        Ok(format!("{}:{:?}", resume.value, resume.outcome))
    }
    struct ConfirmationDetails(String, String);
    impl openrust::http::FromRequestParts for ConfirmationDetails {
        async fn from_request_parts(
            parts: &mut openrust::http::RequestParts,
        ) -> Result<Self, openrust::http::HttpError> {
            let order = parts
                .uri
                .path()
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            let query: std::collections::HashMap<String, String> =
                serde_urlencoded::from_str(parts.uri.query().unwrap_or_default())
                    .map_err(|_| openrust::http::HttpError::InvalidRequest)?;
            Ok(Self(
                order,
                query.get("source").cloned().unwrap_or_default(),
            ))
        }
    }
    async fn confirmation_details(
        ConfirmationDetails(order, source): ConfirmationDetails,
        resume: workflow::Resume<u32>,
    ) -> openrust::Result<String> {
        Ok(format!(
            "{order}:{source}:{}:{:?}",
            resume.value, resume.outcome
        ))
    }
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = if DATABASE {
                    workflow_worker_config(root, env)?
                } else {
                    Default::default()
                };
                config.insert("app".into(), json!({
                    "locale":"en",
                    "key":"fixture-key-only-for-testing-32a",
                    "signed_url_ignore":["tracking", "workflow_token", "workflow_value"]
                }));
                if !DATABASE {
                    config.insert(
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    );
                }
                config.insert("queue".into(), json!({"default":"sync"}));
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
            .with_route_files(Routing::default().web(|| {
                Route::get("/start-link", || async {
                    let id = ReplayWorkflow.start().await?;
                    let link = workflow::resume_url("replay-approval", 2u32)?.to_string();
                    let webhook = workflow::webhook_url("replay-approval")?.to_string();
                    let custom = workflow::resume_url("replay-approval", 2u32)?.respond(confirmation, ())?.to_string();
                    let details = workflow::webhook_url("replay-approval")?.respond(confirmation_details, [("order", "42"), ("source", "portal")])?.to_string();
                    let expired = workflow::resume_url("replay-approval", 2u32)?.expires(Timestamp::UNIX_EPOCH).to_string();
                    let text = workflow::resume_url("unknown-text", "a b+c&d".to_owned())?
                        .respond(text_confirmation, [("source", "mail box")])?
                        .to_string();
                    let timed = workflow::resume_url("unknown-text", "clock".to_owned())?
                        .respond(text_confirmation, ())?.expires(deadline()).to_string();
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        json!({"id":id,"link":link,"webhook":webhook,"custom":custom,"details":details,"expired":expired,"text":text,"timed":timed}),
                    )?)
                })?;
                Route::get("/workflow-confirmation", confirmation)?;
                Route::get("/workflow-text", text_confirmation)?;
                Route::post("/workflow-confirmation/{order}", confirmation_details)?;
                Ok(())
            }))
    })
    .unwrap();
    if DATABASE {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    }
    verify_resume_origin_over_http(&app).await;
    app.travel_to(Date::from_utc(deadline(), DateTimezone::UTC));
    let started: serde_json::Value = app.get("/start-link").await.unwrap().try_json().unwrap();
    let link = started["link"].as_str().unwrap();
    let text = started["text"].as_str().unwrap();
    let timed = started["timed"].as_str().unwrap();
    app.get(timed)
        .await
        .unwrap()
        .assert_status(200)
        .assert_content("clock:NotFound");
    app.travel(1).second().await.unwrap();
    app.get(timed).await.unwrap().assert_status(403);
    app.travel(-1).second().await.unwrap();
    assert!(
        text.contains("workflow_token=unknown-text&workflow_value=%22a+b%2Bc%26d%22&signature=")
    );
    app.get(text)
        .await
        .unwrap()
        .assert_status(200)
        .assert_content("a b+c&d:NotFound");
    for invalid in [
        link.replacen("workflow_token=replay-approval", "workflow_token=other", 1),
        link.replacen("workflow_value=2", "workflow_value=3", 1),
        link.replacen("signature=", "signature=invalid&signature=", 1),
        format!("{link}&expires=1&expires=2"),
    ] {
        app.get(invalid.as_str()).await.unwrap().assert_status(403);
    }
    app.get(started["expired"].as_str().unwrap())
        .await
        .unwrap()
        .assert_status(403);
    app.call(
        http::Request::head(link)
            .body(openrust::http::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(405);
    app.get(format!("{link}&tracking=mail").as_str())
        .await
        .unwrap()
        .assert_status(202);
    app.get(link).await.unwrap().assert_status(404);
    let id: RunId = serde_json::from_value(started["id"].clone()).unwrap();
    let store = app
        .app()
        .make::<workflow::StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    assert_eq!(
        store.find(id).await.unwrap().unwrap().output.as_deref(),
        Some("42")
    );
    let started: serde_json::Value = app.get("/start-link").await.unwrap().try_json().unwrap();
    let webhook = started["webhook"].as_str().unwrap();
    app.call(
        http::Request::post(format!("{webhook}&workflow_value=3"))
            .header("content-type", "application/json")
            .body(openrust::http::Body::from("2"))
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(403);
    app.call(
        http::Request::post(webhook)
            .header("content-type", "application/json")
            .body(openrust::http::Body::from("2"))
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(202);
    let id: RunId = serde_json::from_value(started["id"].clone()).unwrap();
    assert_eq!(
        store.find(id).await.unwrap().unwrap().output.as_deref(),
        Some("42")
    );
    let started: serde_json::Value = app.get("/start-link").await.unwrap().try_json().unwrap();
    let custom = started["custom"].as_str().unwrap();
    app.get(custom)
        .await
        .unwrap()
        .assert_status(200)
        .assert_content("2:Delivered");

    let started: serde_json::Value = app.get("/start-link").await.unwrap().try_json().unwrap();
    let details = started["details"].as_str().unwrap();
    let post_details = |body: &'static str| {
        http::Request::post(details)
            .header("content-type", "application/json")
            .body(openrust::http::Body::from(body))
            .unwrap()
    };
    let id: RunId = serde_json::from_value(started["id"].clone()).unwrap();
    app.call(post_details("\"pending\""))
        .await
        .unwrap()
        .assert_status(400);
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Waiting
    );
    app.call(post_details("2"))
        .await
        .unwrap()
        .assert_status(200)
        .assert_content("42:portal:2:Delivered");
    assert_eq!(
        store.find(id).await.unwrap().unwrap().output.as_deref(),
        Some("42")
    );
    if DATABASE {
        app.app()
            .scope(async {
                let direct = workflow::DatabaseStore::new(
                    openrust::database::Db::connection(None).unwrap(),
                    openrust::config::workflow::DatabaseStore::new(),
                )
                .unwrap();
                assert_eq!(
                    direct.find(id).await.unwrap().unwrap().output.as_deref(),
                    Some("42")
                );
            })
            .await;
        app.artisan(["migrate:rollback", "--force"])
            .await
            .assert_successful();
    }
}

fn workflow_worker_config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let connection = match std::env::var("TEST_WORKFLOW_WORKER_URL") {
        Ok(url) => json!({"url": url, "prefix": "workflow_worker_"}),
        Err(_) => {
            let path = root.join("workflow.sqlite");
            if !path.exists() {
                std::fs::write(&path, []).unwrap();
            }
            json!({"driver": "sqlite", "database": path})
        }
    };
    Ok([
        ("app".into(), json!({"locale":"en"})),
        ("database".into(), json!({"default":"test","connections":{"test":connection},"migrations":{"table":"history"}})),
        ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","retry_after":30}}})),
        ("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":"control-cache"}}})),
    ].into())
}

fn register_archive(services: &mut openrust::container::Registrar<'_>) {
    use openrust::contracts::container::Container as _;
    services
        .workflow()
        .extend("archive", |container, definition| async move {
            assert_eq!(definition.name(), "primary");
            assert!(definition.settings::<String>().is_err());
            assert!(definition.json_settings::<u32>().is_err());
            let connection = definition.json_settings::<String>()?;
            if let Some(marker) = std::env::var_os("WORKFLOW_CACHED_ARCHIVE") {
                std::fs::write(marker, &connection)?;
            }
            let database = container.make::<openrust::database::DatabaseManager>()?;
            openrust::workflow::DatabaseStore::new(
                database.connection(connection.as_str())?,
                openrust::config::workflow::DatabaseStore::new(),
            )
        });
}

#[tokio::test]
#[ignore = "由工作流独立 Worker 集成测试启动"]
async fn workflow_worker_artisan_fixture() {
    use std::{ffi::OsString, path::PathBuf};

    let root = PathBuf::from(std::env::var_os("WORKFLOW_WORKER_FIXTURE").unwrap());
    let acknowledgement_fixture =
        std::env::var_os("WORKFLOW_WAKEUP_ACKNOWLEDGEMENT_FIXTURE").is_some();
    let builder = openrust::Application::configure_at(root);
    let app = if std::env::var_os("WORKFLOW_CACHED_ARCHIVE").is_some() {
        builder
            .with_config(|_, _| panic!("应读取已缓存的工作流存储配置"))
            .with_services(register_archive)
    } else if acknowledgement_fixture {
        builder
            .with_config(acknowledgement::config)
            .with_services(|services| acknowledgement::register(services, false))
    } else {
        builder.with_config(workflow_worker_config)
    }
    .create();
    let arguments = [
        "queue:work",
        if acknowledgement_fixture {
            acknowledgement::CONNECTION
        } else {
            "database"
        },
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ]
    .map(OsString::from);
    assert_eq!(app.handle_command(&arguments).await.unwrap(), 0);
}

fn worker_process(root: &std::path::Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "workflow_worker_artisan_fixture",
            "--ignored",
            "--nocapture",
        ])
        .env("WORKFLOW_WORKER_FIXTURE", root)
        .kill_on_drop(true);
    command
}

async fn independent_worker(root: &std::path::Path) {
    let mut command = worker_process(root);
    run_worker(&mut command).await;
}

async fn run_worker(command: &mut tokio::process::Command) {
    let output = tokio::time::timeout(Duration::from_secs(15), command.output())
        .await
        .unwrap()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[derive(openrust::queue::Queueable)]
struct CrashWorkflow;

#[openrust::workflow::workflow(name = "test.workflow.crash", queue = "workflow")]
impl CrashWorkflow {
    async fn handle(self, run: &openrust::workflow::Run) -> openrust::Result<u32> {
        let first = run
            .step("persist-before-crash", async {
                Ok(
                    if std::env::var_os("WORKFLOW_CRASH_MARKER").is_some()
                        || std::env::var_os("WORKFLOW_STORAGE_OUTAGE").is_some()
                    {
                        41u32
                    } else {
                        99
                    },
                )
            })
            .await?;
        let next = run
            .step("interrupted", async {
                if let Some(marker) = std::env::var_os("WORKFLOW_CRASH_MARKER") {
                    std::fs::write(marker, b"running")?;
                    std::future::pending::<()>().await;
                }
                if std::env::var_os("WORKFLOW_STORAGE_OUTAGE").is_some() {
                    // 让写入第二步和随后归还租约都访问不到运行表，队列表仍可用。
                    openrust::database::Db::connection(None)?
                        .get_schema_builder()
                        .rename("workflow_runs", "unavailable_runs")
                        .await?;
                }
                Ok(1u32)
            })
            .await?;
        Ok(first + next)
    }
}

#[derive(openrust::queue::Queueable)]
struct TimedWorkflow;

#[derive(openrust::queue::Queueable)]
struct DelayedWorkflow;

#[openrust::workflow::workflow(name = "test.workflow.delayed", queue = "workflow")]
impl DelayedWorkflow {
    async fn handle(self, run: &openrust::workflow::Run) -> openrust::Result<u32> {
        use openrust::time::ToSpan;
        run.sleep(2.seconds()).named("cooldown").await?;
        Ok(42)
    }
}

#[openrust::workflow::workflow(name = "test.workflow.timed")]
impl TimedWorkflow {
    async fn handle(
        self,
        run: &openrust::workflow::Run,
    ) -> openrust::Result<(Option<u32>, u32, u32)> {
        use openrust::time::ToSpan;
        run.sleep(10.seconds()).named("cooldown").await?;
        let timeout = run
            .wait_for::<u32>("timed-approval")
            .timeout(5.seconds())
            .await?;
        let mut inbox = run.inbox_for::<u32>("timed-inbox");
        let first = inbox.next().await?;
        let second = inbox.next().await?;
        Ok((timeout, first, second))
    }
}

#[test]
fn tick_queue_and_workflow_spans_expose_sentry_names() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "workflow_span_subscriber_fixture"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn workflow_span_subscriber_fixture() {
    use openrust::{
        contracts::queue::JobHandler,
        database::migrations::MigrationEntry,
        queue::{DispatchOptions, JobContext, Payload, QueueError, QueueFuture},
        support::facades::Queue,
        time::ToSpan,
        workflow,
        workflow::Workflow,
    };
    use std::{
        collections::BTreeMap,
        fmt::Debug,
        sync::{Arc, Mutex},
    };
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    struct TracedJob(bool);

    impl JobHandler for TracedJob {
        fn handle<'a>(
            &'a self,
            _: &'a mut JobContext<'_>,
            payload: &'a Payload,
        ) -> QueueFuture<'a, openrust::queue::QueueResult<()>> {
            Box::pin(async move {
                assert_eq!(payload.data()["value"], "private-argument");
                if self.0 {
                    return Err(QueueError::execution(std::io::Error::other(
                        "private-error",
                    )));
                }
                Ok(())
            })
        }
    }

    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    fn redis_port() -> Option<u16> {
        std::env::var("TEST_JOB_SPAN_REDIS_PORT")
            .ok()
            .map(|port| port.parse().unwrap())
    }
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = workflow_worker_config(root, env)?;
                config.get_mut("queue").unwrap()["connections"]["sync"] = json!({"driver":"sync"});
                if let Some(port) = redis_port() {
                    config.get_mut("database").unwrap()["redis"] =
                        json!({"default":{"port":port},"options":{"prefix":"job-span:"}});
                    config.get_mut("queue").unwrap()["connections"]["redis"] =
                        json!({"driver":"redis","block_for":1});
                }
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
            .with_ticks(|ticks, _| {
                ticks.every(1.minutes(), || async {}).name("heartbeat");
                ticks
                    .every(1.minutes(), || async {
                        Err(openrust::fail("tick declined"))
                    })
                    .name("broken-heartbeat");
            })
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let capture = Collector::default();
    tracing::subscriber::set_global_default(capture.clone()).unwrap();
    {
        app.app().tick("heartbeat").await.unwrap();
        let error = app.app().tick("broken-heartbeat").await.unwrap_err();
        assert!(error.to_string().contains("tick declined"));

        let (replay, failure) = app
            .app()
            .scope(async {
                (
                    ReplayWorkflow.start().await.unwrap(),
                    FailingWorkflow.start().on_queue("workflow").await.unwrap(),
                )
            })
            .await;
        for _ in 0..2 {
            app.artisan([
                "queue:work",
                "database",
                "--queue=workflow",
                "--once",
                "--force",
            ])
            .await
            .assert_successful();
        }
        app.app()
            .scope(async {
                let store = workflow::store().await.unwrap();
                assert_eq!(
                    store.find(replay).await.unwrap().unwrap().status,
                    Status::Waiting
                );
                assert_eq!(
                    store.find(failure).await.unwrap().unwrap().status,
                    Status::Failed
                );
            })
            .await;
    }

    let mut connections = vec!["sync", "database"];
    if redis_port().is_some() {
        connections.push("redis");
    }
    app.app()
        .scope(async {
            Queue::register("span-job.ok", Arc::new(TracedJob(false))).unwrap();
            Queue::register("span-job.fail", Arc::new(TracedJob(true))).unwrap();
            for &connection in &connections {
                for name in ["span-job.ok", "span-job.fail"] {
                    let result = Queue::dispatch(
                        Payload::new(name, json!({"value":"private-argument"})).unwrap(),
                        DispatchOptions {
                            connection: Some(connection.into()),
                            queue: Some("span-test".into()),
                            ..DispatchOptions::default()
                        },
                        None,
                    )
                    .await;
                    assert_eq!(
                        result.is_err(),
                        connection == "sync" && name == "span-job.fail"
                    );
                }
            }
        })
        .await;
    for &connection in &connections[1..] {
        app.artisan([
            "queue:work",
            connection,
            "--queue=span-test",
            "--max-jobs=2",
            "--stop-when-empty",
            "--force",
        ])
        .await
        .assert_successful();
    }

    let spans = capture.0.lock().unwrap();
    let names: Vec<_> = spans
        .iter()
        .filter_map(|fields| Some((fields.0.get("sentry.name")?, fields.0.get("sentry.op")?)))
        .collect();
    for (name, operation) in [
        ("heartbeat", "tick"),
        ("broken-heartbeat", "tick"),
        ("workflow test.workflow.replay", "workflow"),
        ("workflow test.workflow.failure", "workflow"),
        ("step calculate", "workflow.step"),
        ("step decline", "workflow.step"),
    ] {
        assert!(
            names
                .iter()
                .any(|&(recorded_name, recorded_op)| recorded_name == name
                    && recorded_op == operation),
            "缺少 {operation} {name}: {names:?}",
        );
    }
    let job_spans: Vec<_> = spans
        .iter()
        .map(|span| &span.0)
        .filter(|fields| {
            fields
                .get("queue")
                .is_some_and(|queue| queue == "span-test")
                && fields
                    .get("sentry.op")
                    .is_some_and(|op| op == "queue.process")
        })
        .collect();
    assert_eq!(job_spans.len(), connections.len() * 2);
    for connection in connections {
        for (name, status) in [("span-job.ok", None), ("span-job.fail", Some("ERROR"))] {
            let fields = job_spans
                .iter()
                .find(|fields| fields["connection"] == connection && fields["sentry.name"] == name)
                .unwrap();
            assert_eq!(fields["attempt"], "1");
            assert_eq!(fields.get("otel.status_code").map(String::as_str), status);
            assert!(fields.values().all(|value| !value.contains("private-")));
        }
    }
}

#[tokio::test]
async fn workflow_recovery_pages_skip_broken_routes_and_preview_without_writes() {
    use openrust::{
        database::{Db, migrations::MigrationEntry},
        workflow::StoreManager,
    };
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let store = app
        .app()
        .make::<StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    let now = Timestamp::now()
        .checked_sub(Duration::from_secs(10))
        .unwrap();
    let [bad, good, expired, notified] = std::array::from_fn(|_| RunId::generate());
    for id in [bad, good, expired, notified] {
        let mut input = run(id, now);
        input.input = "private-input".into();
        if id == bad {
            input.connection = "removed-connection".into();
        }
        store.create(input).await.unwrap();
    }
    assert!(matches!(
        store.claim(expired, Duration::ZERO).await.unwrap(),
        Claim::Claimed { .. }
    ));
    let Claim::Claimed { lease, .. } = store
        .claim(notified, Duration::from_secs(60))
        .await
        .unwrap()
    else {
        panic!("等待运行应可领取")
    };
    store.wait(notified, &lease, "wake", 1).await.unwrap();
    store
        .release(
            notified,
            &lease,
            Outcome::Waiting { wake_at: Some(now) },
            now,
        )
        .await
        .unwrap();
    store.resume("wake", "1".into()).await.unwrap();
    let db = app
        .app()
        .scope(async { Db::connection(None).unwrap() })
        .await;
    let preview = app
        .artisan(["workflow:recover", "--dry-run", "--limit=2", "--json"])
        .await;
    preview.assert_successful();
    assert!(!preview.stdout.contains("private-input"));
    let row: serde_json::Value = serde_json::from_str(&preview.stdout).unwrap();
    assert_eq!(row["preview_ids"], json!([bad, good]));
    assert_eq!(row["next_cursor"], json!(good));
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    let first = app
        .artisan(["workflow:recover", "--limit=2", "--json"])
        .await;
    first.assert_exit_code(1);
    let row: serde_json::Value = serde_json::from_str(&first.stdout).unwrap();
    assert_eq!(row["failed_ids"], json!([bad]));
    assert_eq!(row["scheduled"], 1);
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    let second = app
        .artisan([
            "workflow:recover",
            &format!("--after={good}"),
            "--limit=2",
            "--json",
        ])
        .await;
    second.assert_successful();
    let row: serde_json::Value = serde_json::from_str(&second.stdout).unwrap();
    assert_eq!(row["scheduled"], 2);
    assert!(row["next_cursor"].is_null());
    assert_eq!(db.table("jobs").count().await.unwrap(), 3);
    let tail = store
        .overdue_page(Timestamp::now(), Some(expired), 2)
        .await
        .unwrap();
    assert_eq!(
        tail.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![notified]
    );
    let [broken, healthy] = std::array::from_fn(|_| RunId::generate());
    for id in [broken, healthy] {
        let mut input = run(id, now);
        if id == broken {
            input.connection = "removed-connection".into();
        }
        store.create(input).await.unwrap();
        let Claim::Claimed { lease, .. } = store.claim(id, Duration::from_secs(60)).await.unwrap()
        else {
            panic!("无法领取")
        };
        let mut step = Entry::pending(Kind::Step, "private-step", now);
        step.status = EntryStatus::Failed;
        assert!(store.record(id, &lease, step).await.unwrap());
        store
            .release(
                id,
                &lease,
                Outcome::Failed {
                    error: "private-error".into(),
                },
                now,
            )
            .await
            .unwrap();
    }
    let ids = [
        broken.to_string(),
        healthy.to_string(),
        healthy.to_string(),
        good.to_string(),
    ];
    let preview = app
        .artisan([
            "workflow:retry",
            "--json",
            "--dry-run",
            &ids[0],
            &ids[1],
            &ids[2],
            &ids[3],
            "private-invalid",
        ])
        .await;
    preview.assert_exit_code(1);
    assert!(!preview.stdout.contains("private"));
    let row: serde_json::Value = serde_json::from_str(&preview.stdout).unwrap();
    assert_eq!(row["accepted_ids"], json!([broken, healthy]));
    assert_eq!(row["invalid_count"], 1);
    assert_eq!(row["rejected_ids"], json!([good]));
    assert_eq!(store.entries(healthy).await.unwrap().len(), 1);
    assert_eq!(db.table("jobs").count().await.unwrap(), 3);
    let result = app
        .artisan(["workflow:retry", "--json", &ids[0], &ids[1], &ids[2]])
        .await;
    result.assert_exit_code(1);
    let row: serde_json::Value = serde_json::from_str(&result.stdout).unwrap();
    assert_eq!(row["accepted_ids"], json!([healthy]));
    assert_eq!(row["pending_ids"], json!([broken]));
    assert_eq!(
        store.find(broken).await.unwrap().unwrap().status,
        Status::Pending
    );
    assert!(store.entries(healthy).await.unwrap().is_empty());
    assert_eq!(db.table("jobs").count().await.unwrap(), 4);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_worker_reschedules_an_early_wakeup() {
    use openrust::time::ToSpan;
    use openrust::{database::migrations::MigrationEntry, support::facades::Db, workflow};
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = workflow_worker_config(root, env)?;
                config.get_mut("queue").unwrap()["failed"] =
                    json!({"driver":"database-uuids","database":"test"});
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.freeze_time().await.unwrap();
    let id = app
        .app()
        .scope(async { DelayedWorkflow.start().delay(2.seconds()).await.unwrap() })
        .await;
    let worker = [
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--force",
    ];
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();
    app.app()
        .scope(async {
            let store = workflow::store().await.unwrap();
            let run = store.find(id).await.unwrap().unwrap();
            assert_eq!(run.status, Status::Pending);
            assert!(store.entries(id).await.unwrap().is_empty());
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
    app.travel(3).seconds().await.unwrap();
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();

    async fn waiting(app: &TestApp, id: RunId) -> Timestamp {
        app.app()
            .scope(async {
                let run = workflow::store()
                    .await
                    .unwrap()
                    .find(id)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(run.status, Status::Waiting);
                assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 1);
                run.wake_at.unwrap()
            })
            .await
    }
    async fn expose_one_job() {
        let updated = Db::table("jobs")
            .unwrap()
            .update(std::collections::BTreeMap::from([(
                "available_at".into(),
                0.into(),
            )]))
            .await
            .unwrap();
        assert_eq!(updated, 1);
    }
    let deadline = waiting(&app, id).await;
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();
    assert_eq!(waiting(&app, id).await, deadline);

    app.travel(3).seconds().await.unwrap();
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();
    app.app()
        .scope(async {
            let run = workflow::store()
                .await
                .unwrap()
                .find(id)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(run.status, Status::Completed);
            assert_eq!(run.output.as_deref(), Some("42"));
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
        })
        .await;
    let (broken, uuid) = app
        .app()
        .scope(async {
            let id = DelayedWorkflow.start().await.unwrap();
            let encoded = Db::table("jobs")
                .unwrap()
                .value::<String>("payload")
                .await
                .unwrap()
                .unwrap();
            let mut payload: serde_json::Value = serde_json::from_str(&encoded).unwrap();
            assert_eq!(payload["data"]["run_id"], json!(id));
            payload["data"]["wake_at"] = json!(false);
            Db::table("jobs")
                .unwrap()
                .update(std::collections::BTreeMap::from([(
                    "payload".into(),
                    payload.to_string().into(),
                )]))
                .await
                .unwrap();
            expose_one_job().await;
            (id, payload["uuid"].as_str().unwrap().to_owned())
        })
        .await;
    app.artisan(worker).await.assert_successful();
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            let failed = Db::table("failed_jobs").unwrap().r#where("uuid", "=", uuid);
            assert_eq!(failed.count().await.unwrap(), 1);
            let store = workflow::store().await.unwrap();
            assert_eq!(
                store.find(broken).await.unwrap().unwrap().status,
                Status::Pending
            );
            assert!(store.entries(broken).await.unwrap().is_empty());
        })
        .await;
    app.artisan(["workflow:recover"]).await.assert_successful();
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();
    waiting(&app, broken).await;
    app.travel(3).seconds().await.unwrap();
    app.app().scope(expose_one_job()).await;
    app.artisan(worker).await.assert_successful();
    app.app()
        .scope(async {
            let run = workflow::store()
                .await
                .unwrap()
                .find(broken)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(run.status, Status::Completed);
            assert_eq!(run.output.as_deref(), Some("42"));
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
        })
        .await;
    Box::pin(verify_held_wakeup(&mut app, worker)).await;
    Box::pin(verify_immediate_resume_after_expiry(&mut app, worker)).await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();

    async fn verify_immediate_resume_after_expiry(app: &mut TestApp, worker: [&str; 5]) {
        let id = app
            .app()
            .scope(async { ReplayWorkflow.start().await.unwrap() })
            .await;
        app.app().scope(expose_one_job()).await;
        app.artisan(worker).await.assert_successful();
        app.app()
            .scope(async {
                let store = workflow::store().await.unwrap();
                assert_eq!(
                    store.find(id).await.unwrap().unwrap().status,
                    Status::Waiting
                );
                let Claim::Claimed { lease, .. } = store.claim(id, Duration::ZERO).await.unwrap()
                else {
                    panic!("无法模拟恢复前刚失去租约的 Worker");
                };
                assert_eq!(
                    store.wait(id, &lease, "replay-approval", 1).await.unwrap(),
                    Waited::Waiting
                );
                assert_eq!(
                    workflow::resume("replay-approval", 2u32).await.unwrap(),
                    workflow::Resumed::Delivered
                );
                expose_one_job().await;
            })
            .await;
        // 只消费恢复值派发的即时通知，不运行恢复扫描。
        app.artisan(worker).await.assert_successful();
        app.app()
            .scope(async {
                let store = workflow::store().await.unwrap();
                let finished = store.find(id).await.unwrap().unwrap();
                assert_eq!(finished.status, Status::Completed);
                assert_eq!(finished.output.as_deref(), Some("42"));
                assert_eq!(store.entries(id).await.unwrap().len(), 2);
                assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
                assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
            })
            .await;
    }

    async fn verify_held_wakeup(app: &mut TestApp, worker: [&str; 5]) {
        for cancel in [false, true] {
            let (id, lease) = app
                .app()
                .scope(async {
                    let id = DelayedWorkflow.start().await.unwrap();
                    let store = workflow::store().await.unwrap();
                    let Claim::Claimed { lease, .. } =
                        store.claim(id, Duration::from_secs(60)).await.unwrap()
                    else {
                        panic!("首个 Worker 无法取得工作流租约");
                    };
                    expose_one_job().await;
                    (id, lease)
                })
                .await;
            app.artisan(worker).await.assert_successful();
            let deadline = app
                .app()
                .scope(async {
                    let store = workflow::store().await.unwrap();
                    assert_eq!(
                        store.find(id).await.unwrap().unwrap().status,
                        Status::Running
                    );
                    assert!(store.entries(id).await.unwrap().is_empty());
                    let now = workflow::now();
                    let deadline = now.checked_add(Duration::from_secs(300)).unwrap();
                    if cancel {
                        assert!(store.cancel(id, None, now).await.unwrap());
                    } else {
                        assert!(
                            store
                                .release(
                                    id,
                                    &lease,
                                    Outcome::Waiting {
                                        wake_at: Some(deadline)
                                    },
                                    now
                                )
                                .await
                                .unwrap()
                        );
                    }
                    // 租约冲突只产生一条重试。让它提前到达，验证原排期已经失效。
                    expose_one_job().await;
                    deadline
                })
                .await;
            app.artisan(worker).await.assert_successful();
            app.app()
                .scope(async {
                    let store = workflow::store().await.unwrap();
                    let run = store.find(id).await.unwrap().unwrap();
                    if cancel {
                        assert_eq!(run.status, Status::Cancelled);
                    } else {
                        assert_eq!(run.status, Status::Waiting);
                        assert_eq!(run.wake_at, Some(deadline));
                    }
                    assert!(store.entries(id).await.unwrap().is_empty());
                    assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
                    assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 1);
                })
                .await;
        }
    }
}

static WORKFLOW_QUEUE_MIGRATIONS: &[MigrationEntry] = &[
    MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue_migration::Definition,
    ),
    MigrationEntry::new(
        "database/migrations/0002_workflow.rs",
        &workflow_migration::Definition,
    ),
];

async fn migrated_workflow_queue_app() -> TestApp {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(WORKFLOW_QUEUE_MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app
}

async fn recovery_preview(app: &mut TestApp) -> Vec<RunId> {
    let result = app
        .artisan(["workflow:recover", "--dry-run", "--json"])
        .await;
    result.assert_successful();
    let row: serde_json::Value = serde_json::from_str(&result.stdout).unwrap();
    assert_eq!(row["scheduled"], 0);
    serde_json::from_value(row["preview_ids"].clone()).unwrap()
}

async fn only_queued_advance(db: &openrust::database::Connection) -> openrust::queue::Payload {
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    let encoded = db
        .table("jobs")
        .value::<String>("payload")
        .await
        .unwrap()
        .unwrap();
    let payload: openrust::queue::Payload = serde_json::from_str(&encoded).unwrap();
    assert_eq!(payload.name(), "workflow.advance.v1");
    payload
}

#[tokio::test]
async fn workflow_reclaims_after_store_outage_prevents_lease_release() {
    use openrust::{database::Db, workflow};
    let mut app = migrated_workflow_queue_app().await;
    let (id, db, store) = app
        .app()
        .scope(async {
            (
                CrashWorkflow.start().await.unwrap(),
                Db::connection(None).unwrap(),
                workflow::store().await.unwrap(),
            )
        })
        .await;
    let mut first = worker_process(app.root());
    first.env("WORKFLOW_STORAGE_OUTAGE", "1");
    run_worker(&mut first).await;
    db.get_schema_builder()
        .rename("unavailable_runs", "workflow_runs")
        .await
        .unwrap();
    let run = store.find(id).await.unwrap().unwrap();
    assert_eq!(run.status, Status::Running);
    let journal = store.entries(id).await.unwrap();
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].output.as_deref(), Some("41"));
    let retry = only_queued_advance(&db).await;
    assert_eq!(retry.data()["run_id"], json!(id));
    assert_eq!(retry.data()["wake_at"], json!(run.wake_at.unwrap()));
    assert!(recovery_preview(&mut app).await.is_empty());

    // 原通知重试时租约仍有效，只能延后领取，不能执行下一步。
    tokio::time::sleep(Duration::from_millis(1100)).await;
    independent_worker(app.root()).await;
    assert_eq!(store.entries(id).await.unwrap(), journal);
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Running
    );
    let deferred = only_queued_advance(&db).await;
    assert_ne!(deferred.uuid(), retry.uuid());
    assert_eq!(deferred.data(), retry.data());
    assert!(recovery_preview(&mut app).await.is_empty());

    // 实时等待数据库租约到期。预演不派发，接管只依赖原队列的延后通知。
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(recovery_preview(&mut app).await, [id]);
    assert_eq!(only_queued_advance(&db).await.uuid(), deferred.uuid());
    independent_worker(app.root()).await;
    let recovered = store.find(id).await.unwrap().unwrap();
    assert_eq!(recovered.status, Status::Completed);
    assert_eq!(recovered.output.as_deref(), Some("42"));
    let finished = store.entries(id).await.unwrap();
    assert_eq!(finished.len(), 2);
    assert_eq!(finished[0], journal[0]);
    assert!(recovery_preview(&mut app).await.is_empty());
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_recover_requeues_only_due_runs_after_wakeup_dispatch_fails() {
    use openrust::{
        contracts::events::{Dispatcher as _, Event, Listener},
        database::Db,
        events::{
            Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult,
            ListenerResponse,
        },
        queue::events::JobQueueing,
        workflow,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct RejectFirstWakeup(Mutex<Option<Timestamp>>);
    impl Listener for RejectFirstWakeup {
        fn handle<'a>(
            &'a self,
            event: &'a dyn Event,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event.downcast_ref::<JobQueueing>().unwrap();
                let mut rejected = self.0.lock().unwrap();
                if event.job.name() == "workflow.advance.v1" && rejected.is_none() {
                    *rejected =
                        Some(serde_json::from_value(event.job.data()["wake_at"].clone()).unwrap());
                    return Err(EventError::InvalidPayload);
                }
                Ok(None)
            })
        }
    }

    let mut app = migrated_workflow_queue_app().await;
    app.freeze_time().await.unwrap();
    let (id, db, store) = app
        .app()
        .scope(async {
            (
                DelayedWorkflow.start().await.unwrap(),
                Db::connection(None).unwrap(),
                workflow::store().await.unwrap(),
            )
        })
        .await;
    let rejected = Arc::new(RejectFirstWakeup::default());
    let original = only_queued_advance(&db).await;
    app.app()
        .make::<Dispatcher>()
        .await
        .unwrap()
        .listen(JobQueueing::NAME, rejected.clone(), Delivery::Sync)
        .unwrap();
    let worker = [
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--force",
        "--json",
    ];
    let first = app.artisan(worker).await;
    first.assert_successful();
    assert!(
        first.stdout.contains("released_after_exception"),
        "{}",
        first.stdout
    );
    let waiting = store.find(id).await.unwrap().unwrap();
    assert_eq!(waiting.status, Status::Waiting);
    assert_eq!(
        waiting.wake_at.unwrap(),
        rejected.0.lock().unwrap().unwrap()
    );
    let journal = store.entries(id).await.unwrap();
    assert_eq!(journal.len(), 1);
    let retry = only_queued_advance(&db).await;
    assert_eq!(retry.uuid(), original.uuid());
    assert_eq!(retry.data(), original.data());

    // 原通知携带旧排期，重试时不得提前执行或覆盖新的定时点。
    tokio::time::sleep(Duration::from_millis(1100)).await;
    app.artisan(worker).await.assert_successful();
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(store.entries(id).await.unwrap(), journal);
    assert_eq!(
        store.find(id).await.unwrap().unwrap().wake_at,
        waiting.wake_at
    );
    app.travel(1).second().await.unwrap();
    assert!(recovery_preview(&mut app).await.is_empty());
    app.travel(1).second().await.unwrap();
    assert_eq!(recovery_preview(&mut app).await, [id]);
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    app.artisan(["workflow:recover"]).await.assert_successful();
    let recovered = only_queued_advance(&db).await;
    assert_eq!(recovered.data()["run_id"], json!(id));
    assert_eq!(recovered.data()["wake_at"], json!(waiting.wake_at.unwrap()));
    assert_ne!(recovered.uuid(), original.uuid());
    app.artisan(worker).await.assert_successful();
    let finished = store.find(id).await.unwrap().unwrap();
    assert_eq!(finished.status, Status::Completed);
    assert_eq!(finished.output.as_deref(), Some("42"));
    assert!(recovery_preview(&mut app).await.is_empty());
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn scheduled_workflow_retries_after_losing_wait_storage_during_replay() {
    use openrust::{database::Db, workflow};
    let mut app = migrated_workflow_queue_app().await;
    let (id, db, store) = app
        .app()
        .scope(async {
            (
                ReplayWorkflow.start().await.unwrap(),
                Db::connection(None).unwrap(),
                workflow::store().await.unwrap(),
            )
        })
        .await;
    let scheduled = store.find(id).await.unwrap().unwrap().wake_at.unwrap();
    // 领取及首步骤写入正常，只让等待登记失败。恢复表后不运行恢复扫描。
    let mut schema = db.get_schema_builder();
    schema
        .rename("workflow_waits", "unavailable_waits")
        .await
        .unwrap();
    let first = app
        .artisan([
            "queue:work",
            "database",
            "--queue=workflow",
            "--once",
            "--force",
            "--json",
        ])
        .await;
    schema
        .rename("unavailable_waits", "workflow_waits")
        .await
        .unwrap();
    first.assert_successful();
    assert!(
        first.stdout.contains("released_after_exception"),
        "{}",
        first.stdout
    );
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    let entries = store.entries(id).await.unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].status, EntryStatus::Completed);
    assert_eq!(entries[1].status, EntryStatus::Pending);
    let released = store.find(id).await.unwrap().unwrap();
    assert_eq!(released.status, Status::Waiting);

    // 等待真实队列退避，由另一个进程直接领取原重试。
    tokio::time::sleep(Duration::from_millis(1100)).await;
    independent_worker(app.root()).await;
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    app.app()
        .scope(async {
            assert!(
                workflow::waiting_for("replay-approval")
                    .await
                    .unwrap()
                    .is_some(),
                "重试未恢复等待，原排期 {scheduled}，释放后排期 {:?}",
                released.wake_at
            );
            assert_eq!(
                workflow::resume("replay-approval", 2u32).await.unwrap(),
                workflow::Resumed::Delivered
            );
        })
        .await;
    assert_eq!(released.wake_at, Some(scheduled));
    // 恢复通知和扫描各派发一次，第二次消费不能重放已完成的步骤。
    app.artisan(["workflow:recover"]).await.assert_successful();
    assert_eq!(db.table("jobs").count().await.unwrap(), 2);
    independent_worker(app.root()).await;
    let completed = store.find(id).await.unwrap().unwrap();
    assert_eq!(completed.status, Status::Completed);
    assert_eq!(completed.output.as_deref(), Some("42"));
    let finished = store.entries(id).await.unwrap();
    assert_eq!(finished.len(), 2);
    assert_eq!(finished[0], entries[0]);
    assert_eq!(finished[1].status, EntryStatus::Completed);
    independent_worker(app.root()).await;
    assert_eq!(store.entries(id).await.unwrap(), finished);
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_worker_retries_store_errors_but_reports_a_settled_failure_once() {
    use openrust::{
        database::{Db, migrations::MigrationEntry},
        workflow::{self, Workflow as _},
    };
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = workflow_worker_config(root, env)?;
                config.get_mut("queue").unwrap()["failed"] =
                    json!({"driver":"database-uuids","database":"test"});
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let worker = [
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--force",
        "--json",
    ];
    let (id, db) = app
        .app()
        .scope(async {
            let id = FailingWorkflow.start().on_queue("workflow").await.unwrap();
            (id, Db::connection(None).unwrap())
        })
        .await;
    let mut schema = db.get_schema_builder();
    schema
        .rename("workflow_runs", "unavailable_runs")
        .await
        .unwrap();
    let retry = app.artisan(worker).await;
    schema
        .rename("unavailable_runs", "workflow_runs")
        .await
        .unwrap();
    retry.assert_successful();
    assert!(
        retry.stdout.contains("released_after_exception"),
        "{}",
        retry.stdout
    );
    assert_eq!(db.table("jobs").count().await.unwrap(), 1);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    db.table("jobs")
        .update(std::collections::BTreeMap::from([(
            "available_at".into(),
            0.into(),
        )]))
        .await
        .unwrap();
    let reports = app.fake_exceptions(&[]).await.unwrap();
    let result = app.artisan(worker).await;
    result.assert_successful();
    let row: serde_json::Value =
        serde_json::from_str(result.stdout.lines().last().unwrap()).unwrap();
    assert_eq!(row["status"], "failed", "{row}");
    reports.assert_reported_count(1);
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.app()
        .scope(async {
            let store = workflow::store().await.unwrap();
            assert_eq!(
                store.find(id).await.unwrap().unwrap().status,
                Status::Failed
            );
            assert_eq!(store.entries(id).await.unwrap().len(), 1);
        })
        .await;
    // 将第二次启动的推进任务作为批次链首，确认业务失败不会继续派发链尾。
    let batch_id = app
        .app()
        .scope(async {
            use openrust::{queue::Payload, support::facades::Bus};
            let id = FailingWorkflow.start().on_queue("workflow").await.unwrap();
            assert_eq!(db.table("jobs").delete().await.unwrap(), 1);
            Bus::batch([])
                .add_chain([
                    Payload::new("workflow.advance.v1", id).unwrap(),
                    Payload::new("workflow.advance.v1", RunId::generate()).unwrap(),
                ])
                .on_connection("database")
                .on_queue("workflow")
                .dispatch()
                .await
                .unwrap()
                .id()
        })
        .await;
    let result = app.artisan(worker).await;
    result.assert_successful();
    let row: serde_json::Value =
        serde_json::from_str(result.stdout.lines().last().unwrap()).unwrap();
    assert_eq!(row["status"], "failed", "{row}");
    reports.assert_reported_count(2);
    let batch = app
        .app()
        .scope(openrust::queue::find_batch(batch_id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(batch.failed_jobs(), 1);
    assert!(batch.is_cancelled() && batch.is_finished());
    assert_eq!(db.table("jobs").count().await.unwrap(), 0);
    assert_eq!(db.table("failed_jobs").count().await.unwrap(), 0);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn timed_workflow_recovers_sleep_timeout_and_ordered_inbox() {
    use openrust::workflow::{self, Resumed};
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    ),
                    ("queue".into(), json!({"default":"sync"})),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                ]
                .into())
            })
            .with_schedule_fallible(|schedule| {
                schedule.command_args("workflow:recover", []).every_minute();
                Ok(())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/timed-start", || async {
                    let id = TimedWorkflow.start().claim("timed-inbox").await?;
                    assert_eq!(
                        workflow::resume("timed-inbox", 4u32).await?,
                        Resumed::Delivered
                    );
                    assert_eq!(
                        workflow::resume("timed-inbox", 9u32).await?,
                        Resumed::Delivered
                    );
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.freeze_time().await.unwrap();
    let id: RunId = app.get("/timed-start").await.unwrap().try_json().unwrap();
    let store = app
        .app()
        .make::<workflow::StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Waiting
    );
    assert_eq!(store.entries(id).await.unwrap()[0].kind, Kind::Sleep);
    app.travel(9).seconds().await.unwrap();
    app.artisan(["schedule:run"]).await.assert_successful();
    assert_eq!(store.entries(id).await.unwrap().len(), 1);
    app.travel(1).second().await.unwrap();
    app.artisan(["schedule:run"]).await.assert_successful();
    assert_eq!(store.entries(id).await.unwrap().len(), 2);
    app.travel(5).seconds().await.unwrap();
    app.artisan(["schedule:run"]).await.assert_successful();
    let record = store.find(id).await.unwrap().unwrap();
    assert_eq!(record.status, Status::Completed);
    assert_eq!(record.output.as_deref(), Some("[null,4,9]"));
    let entries = store.entries(id).await.unwrap();
    assert_eq!(entries.len(), 4);
    assert!(
        entries
            .iter()
            .all(|entry| entry.status == EntryStatus::Completed)
    );
}

#[derive(openrust::queue::Queueable)]
struct ContextWorkflow;

#[openrust::workflow::workflow(name = "test.workflow.context", queue = "workflow")]
impl ContextWorkflow {
    async fn handle(self, run: &openrust::workflow::Run) -> openrust::Result<serde_json::Value> {
        use openrust::log::context::Context;
        assert_eq!(Context::get("workflow-origin")?, Some(json!("initial")));
        assert_eq!(Context::get_hidden("workflow-hidden")?, Some(json!(7)));
        assert!(Context::get("resume-only")?.is_none());
        let initial = run
            .step("initial-context", async {
                Ok(Context::get("workflow-origin")?)
            })
            .await?;
        let _: u32 = run.wait_for("context-approval").await?;
        Ok(
            json!({"initial": initial, "current": Context::get("workflow-origin")?, "hidden": Context::get_hidden("workflow-hidden")?}),
        )
    }
}

#[tokio::test]
async fn cached_workflow_store_is_rebuilt_by_independent_workers() {
    use openrust::{database::migrations::MigrationEntry, workflow};
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
        .with_config(|root, env| {
            let mut config = workflow_worker_config(root, env)?;
            let path = root.join("archive.sqlite");
            std::fs::write(&path, []).unwrap();
            config.insert("database".into(), json!({
                "default":"archive_db",
                "connections":{"archive_db":{"driver":"sqlite","database":path}},
                "migrations":{"table":"history"}
            }));
            config.insert("workflow".into(), json!({
                "default":"primary",
                "stores":{"primary":{"driver":"custom","driver_name":"archive","settings":"archive_db"}}
            }));
            Ok(config)
        })
        .with_services(register_archive)
        .with_migrations(MIGRATIONS)
        .with_route_files(Routing::default().web(|| {
            Route::get("/archive", || async {
                let id = ReplayWorkflow.start().await?;
                Ok::<_, openrust::Error>(openrust::http::Response::json(
                    openrust::http::StatusCode::OK, id,
                )?)
            })?;
            Ok(())
        }))
    }).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let cache = app.root().join("archive-config.json");
    std::fs::write(
        &cache,
        serde_json::to_vec(&app.app().config().unwrap().all()).unwrap(),
    )
    .unwrap();
    let id: RunId =
        serde_json::from_value(app.get("/archive").await.unwrap().try_json().unwrap()).unwrap();
    let store = app
        .app()
        .make::<workflow::StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    for status in [Status::Waiting, Status::Completed] {
        let marker = app.root().join(format!("factory-{status:?}"));
        run_worker(
            worker_process(app.root())
                .env("WORKFLOW_CACHED_ARCHIVE", &marker)
                .env("APP_CONFIG_CACHE", &cache),
        )
        .await;
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "archive_db");
        let record = store.find(id).await.unwrap().unwrap();
        assert_eq!(record.status, status);
        if status == Status::Waiting {
            assert_eq!(
                app.app()
                    .scope(workflow::resume("replay-approval", 2u32))
                    .await
                    .unwrap(),
                workflow::Resumed::Delivered
            );
        } else {
            assert_eq!(record.output.as_deref(), Some("42"));
        }
    }
}

#[tokio::test]
async fn database_workflow_is_advanced_by_artisan_worker() {
    use openrust::{
        database::migrations::MigrationEntry,
        workflow::{self, Workflow},
    };
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(MIGRATIONS)
            .with_route_files(Routing::default().web(|| {
                Route::get("/start-worker", || async {
                    let id = ReplayWorkflow.start().on_queue("workflow").await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Route::get("/start-crash", || async {
                    let id = CrashWorkflow.start().await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Route::get("/start-delayed", || async {
                    use openrust::time::ToSpan;
                    let id = DelayedWorkflow.start().delay(2.seconds()).await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Route::get("/resume-worker", || async {
                    assert_eq!(
                        workflow::resume("replay-approval", 2u32).await?,
                        workflow::Resumed::Delivered
                    );
                    Ok::<_, openrust::Error>("ok")
                })?;
                Route::get("/start-context", || async {
                    use openrust::log::context::Context;
                    Context::add("workflow-origin", json!("initial"))?;
                    Context::add_hidden("workflow-hidden", json!(7))?;
                    let id = ContextWorkflow.start().await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Route::get("/resume-context", || async {
                    use openrust::log::context::Context;
                    Context::add("workflow-origin", json!("changed"))?;
                    Context::add("resume-only", json!(true))?;
                    assert_eq!(
                        workflow::resume("context-approval", 1u32).await?,
                        workflow::Resumed::Delivered
                    );
                    assert_eq!(Context::get("workflow-origin")?, Some(json!("changed")));
                    Ok::<_, openrust::Error>("ok")
                })?;
                Route::get("/transaction-start", || async {
                    use openrust::database::Db;
                    let mut transaction = Db::begin_transaction().await?;
                    let rolled_back = transaction
                        .scope_boxed(|_| {
                            Box::pin(async {
                                let started = ReplayWorkflow
                                    .start()
                                    .on_queue("workflow")
                                    .unique("transaction-key")
                                    .await
                                    .unwrap();
                                assert!(matches!(started, workflow::Started::Pending(_)));
                                assert!(workflow::find(started.id()).await.unwrap().is_none());
                                Ok(started.id())
                            })
                        })
                        .await?;
                    transaction.roll_back(None).await?;
                    assert!(workflow::find(rolled_back).await?.is_none());

                    let mut transaction = Db::begin_transaction().await?;
                    let committed = transaction
                        .scope_boxed(|_| {
                            Box::pin(async {
                                let started = ReplayWorkflow
                                    .start()
                                    .on_queue("workflow")
                                    .unique("transaction-key")
                                    .await
                                    .unwrap();
                                assert!(matches!(started, workflow::Started::Pending(_)));
                                assert!(workflow::find(started.id()).await.unwrap().is_none());
                                Ok(started.id())
                            })
                        })
                        .await?;
                    transaction.commit().await?;
                    assert_eq!(
                        workflow::find(committed).await?.unwrap().status(),
                        Status::Pending
                    );
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        committed,
                    )?)
                })?;
                Route::get("/transaction-resume", || async {
                    use openrust::database::Db;
                    let mut transaction = Db::begin_transaction().await?;
                    transaction
                        .scope_boxed(|_| {
                            Box::pin(async {
                                assert_eq!(
                                    workflow::resume("replay-approval", 99u32).await.unwrap(),
                                    workflow::Resumed::Pending
                                );
                                Ok(())
                            })
                        })
                        .await?;
                    transaction.roll_back(None).await?;
                    assert!(workflow::waiting_for("replay-approval").await?.is_some());

                    let mut transaction = Db::begin_transaction().await?;
                    transaction
                        .scope_boxed(|_| {
                            Box::pin(async {
                                assert_eq!(
                                    workflow::resume("replay-approval", 2u32).await.unwrap(),
                                    workflow::Resumed::Pending
                                );
                                Ok(())
                            })
                        })
                        .await?;
                    transaction.commit().await?;
                    Ok::<_, openrust::Error>("ok")
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let response = app.get("/start-worker").await.unwrap();
    let id: RunId = serde_json::from_value(response.try_json().unwrap()).unwrap();
    let stored = app
        .app()
        .make::<workflow::StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    assert_eq!(
        stored.find(id).await.unwrap().unwrap().status,
        Status::Pending
    );
    independent_worker(app.root()).await;
    assert_eq!(
        stored.find(id).await.unwrap().unwrap().status,
        Status::Waiting
    );
    app.get("/resume-worker").await.unwrap().assert_status(200);
    independent_worker(app.root()).await;
    let run = stored.find(id).await.unwrap().unwrap();
    assert_eq!(run.status, Status::Completed);
    assert_eq!(run.output.as_deref(), Some("42"));

    app.artisan(["workflow:retry", &id.to_string()])
        .await
        .assert_exit_code(1);
    let missing_wakeup = RunId::generate();
    let mut pending = NewRun::__starting(
        missing_wakeup,
        ReplayWorkflow::NAME.into(),
        openrust::queue::Queueable::__store(&ReplayWorkflow, &mut Default::default())
            .unwrap()
            .to_string(),
        "{}".into(),
        ("database".into(), "workflow".into()),
        Timestamp::now(),
    );
    pending.wake_at = Timestamp::now()
        .checked_sub(Duration::from_secs(300))
        .unwrap();
    assert_eq!(stored.create(pending).await.unwrap(), Created::Saved);
    app.artisan(["workflow:recover"]).await.assert_successful();
    // 模拟另一名 Worker 在恢复扫描结束后改期。
    let future = Timestamp::now()
        .checked_add(Duration::from_secs(300))
        .unwrap();
    for deadline in [future, Timestamp::now()] {
        let Claim::Claimed { lease, .. } = stored
            .claim(missing_wakeup, Duration::from_secs(60))
            .await
            .unwrap()
        else {
            panic!("无法领取待改期的运行");
        };
        assert!(
            stored
                .release(
                    missing_wakeup,
                    &lease,
                    Outcome::Waiting {
                        wake_at: Some(deadline)
                    },
                    Timestamp::now(),
                )
                .await
                .unwrap()
        );
        if deadline == future {
            app.artisan([
                "queue:work",
                "database",
                "--queue=workflow",
                "--once",
                "--sleep=0",
                "--force",
            ])
            .await
            .assert_successful();
            let run = stored.find(missing_wakeup).await.unwrap().unwrap();
            assert_eq!(run.status, Status::Waiting);
            assert_eq!(run.wake_at, Some(future));
            assert!(stored.entries(missing_wakeup).await.unwrap().is_empty());
        }
    }
    for _ in 0..2 {
        app.artisan(["workflow:recover"]).await.assert_successful();
    }
    for _ in 0..2 {
        app.artisan([
            "queue:work",
            "database",
            "--queue=workflow",
            "--once",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
    }
    assert_eq!(
        stored.find(missing_wakeup).await.unwrap().unwrap().status,
        Status::Waiting
    );
    assert_eq!(stored.entries(missing_wakeup).await.unwrap().len(), 2);
    app.get("/resume-worker").await.unwrap().assert_status(200);
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored
            .find(missing_wakeup)
            .await
            .unwrap()
            .unwrap()
            .output
            .as_deref(),
        Some("42")
    );

    let failed_id = RunId::generate();
    let failed = NewRun::__starting(
        failed_id,
        FailingWorkflow::NAME.into(),
        openrust::queue::Queueable::__store(&FailingWorkflow, &mut Default::default())
            .unwrap()
            .to_string(),
        "{}".into(),
        ("database".into(), "workflow".into()),
        Timestamp::now()
            .checked_sub(Duration::from_secs(300))
            .unwrap(),
    );
    assert_eq!(stored.create(failed).await.unwrap(), Created::Saved);
    app.artisan(["workflow:recover"]).await.assert_successful();
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored.find(failed_id).await.unwrap().unwrap().status,
        Status::Failed
    );
    app.artisan(["workflow:retry", &failed_id.to_string()])
        .await
        .assert_successful();
    assert_eq!(
        stored.find(failed_id).await.unwrap().unwrap().status,
        Status::Pending
    );
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored.find(failed_id).await.unwrap().unwrap().status,
        Status::Failed
    );

    let response = app.get("/transaction-start").await.unwrap();
    response.assert_status(200);
    let committed: RunId = response.try_json().unwrap();
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored.find(committed).await.unwrap().unwrap().status,
        Status::Waiting
    );
    app.get("/transaction-resume")
        .await
        .unwrap()
        .assert_status(200);
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    let finished = stored.find(committed).await.unwrap().unwrap();
    assert_eq!(finished.status, Status::Completed);
    assert_eq!(finished.output.as_deref(), Some("42"));

    let response = app.get("/start-context").await.unwrap();
    response.assert_status(200);
    let context_id: RunId = response.try_json().unwrap();
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored.find(context_id).await.unwrap().unwrap().status,
        Status::Waiting
    );
    app.get("/resume-context").await.unwrap().assert_status(200);
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    let finished = stored.find(context_id).await.unwrap().unwrap();
    assert_eq!(finished.status, Status::Completed);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(finished.output.as_deref().unwrap()).unwrap(),
        json!({"initial":"initial","current":"initial","hidden":7})
    );

    let delayed: RunId = app.get("/start-delayed").await.unwrap().try_json().unwrap();
    assert_eq!(
        stored.find(delayed).await.unwrap().unwrap().status,
        Status::Pending
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    assert_eq!(
        stored.find(delayed).await.unwrap().unwrap().status,
        Status::Waiting
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--sleep=0",
        "--force",
    ])
    .await
    .assert_successful();
    let finished = stored.find(delayed).await.unwrap().unwrap();
    assert_eq!(finished.status, Status::Completed);
    assert_eq!(finished.output.as_deref(), Some("42"));

    let crashed: RunId = app.get("/start-crash").await.unwrap().try_json().unwrap();
    let marker = app.root().join("workflow-crash-ready");
    let mut worker = worker_process(app.root());
    worker.env("WORKFLOW_CRASH_MARKER", &marker);
    let mut worker = worker.spawn().unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !marker.exists() {
            assert!(worker.try_wait().unwrap().is_none());
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        stored.find(crashed).await.unwrap().unwrap().status,
        Status::Running
    );
    assert_eq!(stored.entries(crashed).await.unwrap().len(), 1);
    worker.kill().await.unwrap();
    assert!(!worker.wait().await.unwrap().success());
    assert!(matches!(
        stored
            .claim(crashed, Duration::from_secs(60))
            .await
            .unwrap(),
        Claim::Held
    ));

    // 等待真实租约过期，让两个新 Worker 同时消费恢复任务与原有队列任务。
    tokio::time::sleep(Duration::from_secs(61)).await;
    app.artisan(["workflow:recover"]).await.assert_successful();
    tokio::join!(
        independent_worker(app.root()),
        independent_worker(app.root())
    );
    let recovered = stored.find(crashed).await.unwrap().unwrap();
    assert_eq!(recovered.status, Status::Completed);
    assert_eq!(recovered.output.as_deref(), Some("42"));
    assert_eq!(stored.entries(crashed).await.unwrap().len(), 2);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_default_registration_and_failed_hook_resolve_services() {
    use openrust::{
        config::Section,
        workflow::{self, Workflow},
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct Cleanup(Mutex<Vec<(u32, String, String)>>);

    #[derive(openrust::queue::Queueable)]
    struct CleanupWorkflow {
        order: u32,
    }

    #[openrust::workflow::workflow]
    impl CleanupWorkflow {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<()> {
            run.step("decline", async {
                Err(workflow::fatal(openrust::fail("order declined")))
            })
            .await
        }

        async fn failed(
            self,
            settings: Section<openrust::config::workflow::Workflow>,
            error: &openrust::Error,
            cleanup: Inject<Cleanup>,
        ) {
            cleanup.0.lock().unwrap().push((
                self.order,
                settings.default.clone(),
                error.to_string(),
            ));
        }
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    ),
                    ("queue".into(), json!({"default":"sync"})),
                ]
                .into())
            })
            .with_services(|services| {
                services.instance(Cleanup::default());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/workflow-cleanup", || async {
                    let id = CleanupWorkflow { order: 42 }.start().await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        id,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let id: RunId = app
        .get("/workflow-cleanup")
        .await
        .unwrap()
        .try_json()
        .unwrap();
    let cleanup = app.app().make::<Cleanup>().await.unwrap();
    assert_eq!(
        CleanupWorkflow::NAME,
        concat!(module_path!(), "::CleanupWorkflow")
    );
    assert_eq!(CleanupWorkflow::queue(), None);
    app.app()
        .scope(async {
            let info = workflow::find(id).await.unwrap().unwrap();
            assert_eq!(info.workflow(), CleanupWorkflow::NAME);
            assert_eq!(info.status(), Status::Failed);
            assert!(matches!(
                workflow::advance(id, Default::default()).await.unwrap(),
                workflow::Advanced::Ended
            ));
        })
        .await;
    let calls = cleanup.0.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].0, calls[0].1.as_str()), (42, "memory"));
    assert!(calls[0].2.contains("order declined"));
}

#[tokio::test]
async fn workflow_queueable_restores_models_and_fake_snapshots() {
    use openrust::{
        database::Db, model::Model as _, queue::Queueable, testing::RunsWorkflows, workflow,
    };

    #[openrust::model::model(table = "workflow_people")]
    struct Person {
        id: i64,
        name: String,
        #[has_many(foreign_key = "person_id")]
        notes: openrust::model::HasMany<Note>,
    }

    #[openrust::model::model(table = "workflow_notes")]
    struct Note {
        id: String,
        person_id: i64,
    }

    #[derive(openrust::queue::Queueable)]
    struct ModelWorkflow {
        person: Person,
        optional: Option<Person>,
        people: Vec<Person>,
        #[serde(rename = "reference")]
        note: Option<Note>,
        #[serde(default, rename = "note", alias = "description")]
        message: String,
    }

    #[openrust::workflow::workflow(name = "test.workflow.models")]
    impl ModelWorkflow {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<serde_json::Value> {
            assert!(!self.person.relation_loaded("notes"));
            run.wait_for::<bool>("models-ready").await?;
            Ok(json!([
                self.person.name,
                self.optional.map(|person| person.name),
                self.people
                    .into_iter()
                    .map(|person| person.name)
                    .collect::<Vec<_>>(),
                self.message
            ]))
        }
    }

    let mut app = TestApp::create(|builder| {
        builder.with_config(|root, env| {
            let mut config = workflow_worker_config(root, env)?;
            config.get_mut("database").unwrap()["connections"]["test"]
                .as_object_mut()
                .unwrap()
                .remove("prefix");
            config.insert(
                "workflow".into(),
                json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
            );
            config.insert("queue".into(), json!({"default":"sync"}));
            Ok(config)
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let application = app.app();
    application.scope(async {
        let connection = Db::connection(None).unwrap();
        connection.unprepared("CREATE TABLE workflow_people (id BIGINT PRIMARY KEY, name VARCHAR(32) NOT NULL)").await.unwrap();
        connection.unprepared("CREATE TABLE workflow_notes (id VARCHAR(32) PRIMARY KEY, person_id BIGINT NOT NULL)").await.unwrap();
        connection.unprepared("INSERT INTO workflow_people (id, name) VALUES (1, 'before'), (2, 'other'), (3, 'deleted')").await.unwrap();
        connection.unprepared("INSERT INTO workflow_notes (id, person_id) VALUES ('note-a', 1)").await.unwrap();
        let mut person = Person::query().find_or_fail(1i64).await.unwrap();
        person.load_paths(&["notes"]).await.unwrap();
        assert!(person.relation_loaded("notes"));
        let note = Note::query().find_or_fail("note-a".to_owned()).await.unwrap();
        let other = Person::query().find_or_fail(2i64).await.unwrap();
        let deleted = Person::query().find_or_fail(3i64).await.unwrap();
        let fake = workflow::fake();
        let input = ModelWorkflow { person: person.clone(), optional: Some(other.clone()), people: vec![deleted.clone(), person.clone(), other.clone()], note: Some(note.clone()), message: "hello".into() };
        let id = input.start().await.unwrap();
        assert!(workflow::find(id).await.unwrap().is_none());
        connection.unprepared("UPDATE workflow_people SET name = 'after' WHERE id = 1").await.unwrap();
        fake.assert_started_where::<ModelWorkflow>(|input| input.person.name == "before" && !input.person.relation_loaded("notes") && input.people.len() == 3 && input.note.as_ref().is_some_and(|note| note.id == "note-a"));
        drop(fake);
        let run = application.workflow(ModelWorkflow { person: person.clone(), optional: Some(other.clone()), people: vec![deleted, other.clone()], note: Some(note.clone()), message: "hello".into() }).await;
        run.assert_waiting_for("models-ready");
        connection.unprepared("DELETE FROM workflow_people WHERE id = 3").await.unwrap();
        run.resume("models-ready", true).await.assert_completed_with(json!(["after", "other", ["other"], "hello"]));
        let id = ModelWorkflow { person: person.clone(), optional: Some(other.clone()), people: vec![], note: Some(note.clone()), message: "real".into() }.start().await.unwrap();
        let saved = workflow::store().await.unwrap().find(id).await.unwrap().unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&saved.input).unwrap(), json!({"person":1,"optional":2,"people":[],"note":"real","reference":"note-a"}));
        connection.unprepared("UPDATE workflow_people SET name = 'latest' WHERE id = 1").await.unwrap();
        workflow::resume("models-ready", true).await.unwrap();
        assert_eq!(workflow::find(id).await.unwrap().unwrap().output::<serde_json::Value>().unwrap(), Some(json!(["latest", "other", [], "real"])));

        let missing = application.workflow(ModelWorkflow { person, optional: Some(other), people: vec![], note: Some(note), message: String::new() }).await;
        missing.assert_waiting_for("models-ready");
        connection.unprepared("DELETE FROM workflow_people WHERE id = 2").await.unwrap();
        missing.resume("models-ready", true).await.assert_failed();
        connection.unprepared("DELETE FROM workflow_notes WHERE id = 'note-a'").await.unwrap();
        let error = ModelWorkflow::__restore(json!({"person":1,"optional":null,"people":[],"reference":"note-a"})).await.err().unwrap();
        assert_eq!(error.downcast_ref::<openrust::queue::MissingModels>().unwrap().keys(), &["note-a"]);
        connection.unprepared("DROP TABLE workflow_notes").await.unwrap();
        connection.unprepared("DROP TABLE workflow_people").await.unwrap();
    }).await;
}

#[tokio::test]
async fn application_workflow_test_runner_advances_without_queue() {
    use openrust::{
        testing::RunsWorkflows,
        time::ToSpan,
        workflow::{self, Token},
    };

    #[derive(openrust::queue::Queueable)]
    struct TestRunnerWorkflow;

    #[openrust::workflow::workflow(name = "test.workflow.runner")]
    impl TestRunnerWorkflow {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<u32> {
            let initial = run
                .step("external", async {
                    panic!("替换步骤不应执行业务操作");
                    #[allow(unreachable_code)]
                    Ok(0u32)
                })
                .await?;
            run.sleep(10.seconds()).named("pause").await?;
            let value = run.wait_for::<u32>("runner-confirmation").await?;
            let extra = run
                .step("retry", async {
                    let step = workflow::current_step();
                    assert_eq!(step.name(), "retry");
                    assert_eq!(step.key(), format!("{}:retry", run.id()));
                    if step.attempt() == 1 {
                        return Err(workflow::retry_after(
                            5.seconds(),
                            openrust::fail("temporary failure"),
                        ));
                    }
                    Ok(2u32)
                })
                .tries(2)
                .backoff([1.seconds()])
                .await?;
            Ok(initial + value + extra)
        }
    }

    let app = TestApp::create(|builder| {
        builder.with_config(|root, env| {
            let mut config = workflow_worker_config(root, env)?;
            config.insert(
                "workflow".into(),
                json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
            );
            Ok(config)
        })
    })
    .unwrap();
    let application = app.app();
    application.freeze_time();
    let token = Token::<u32>::new("runner-confirmation");
    let run = application
        .workflow(TestRunnerWorkflow)
        .with_step("external", 40u32)
        .claim(&token)
        .await;
    run.assert_sleeping()
        .assert_step_ran("external")
        .assert_step_not_ran("retry");
    assert_eq!(run.info().unwrap().id(), run.id());
    run.resume(&token, 1).await.assert_sleeping();
    application.travel(10.seconds());
    run.advance()
        .await
        .assert_retrying("retry")
        .assert_step_tries("retry", 1);
    application.travel(2.seconds());
    run.advance()
        .await
        .assert_retrying("retry")
        .assert_step_tries("retry", 1);
    application.travel(3.seconds());
    run.advance()
        .await
        .assert_step_tries("retry", 2)
        .assert_completed_with(43u32);

    let waiting = application
        .workflow(TestRunnerWorkflow)
        .with_step("external", 40u32)
        .await;
    application.travel(10.seconds());
    waiting.advance().await.assert_waiting_for(&token);
    waiting.resume(&token, 3).await.assert_retrying("retry");
    application.travel(5.seconds());
    waiting
        .advance()
        .await
        .assert_completed()
        .assert_completed_with(45u32);

    let failed = application.workflow(FailingWorkflow).await;
    failed
        .assert_failed()
        .assert_failed_with("declined")
        .assert_step_tries("decline", 1);
}

#[tokio::test]
async fn workflow_unique_start_automatic_tokens_and_purge() {
    verify_workflow_unique_start_automatic_tokens_and_purge::<false>().await;
}

#[tokio::test]
async fn database_workflow_unique_start_automatic_tokens_and_purge() {
    verify_workflow_unique_start_automatic_tokens_and_purge::<true>().await;
}

async fn verify_workflow_unique_start_automatic_tokens_and_purge<const DATABASE: bool>() {
    use openrust::{
        database::migrations::MigrationEntry,
        time::ToSpan,
        workflow::{self, Resumed, Started},
    };

    #[derive(openrust::queue::Queueable)]
    struct ReviewWorkflow {
        label: String,
    }

    #[openrust::workflow::workflow(name = "test.workflow.review")]
    impl ReviewWorkflow {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<String> {
            let label = run.step("prepare", async { Ok(self.label) }).await?;
            let decision = run.wait::<u32>();
            assert_eq!(decision.token().as_str(), format!("{}.1", run.id()));
            let value = decision.await?;
            let mut inbox = run.inbox::<u32>();
            assert_eq!(inbox.token().as_str(), format!("{}.2", run.id()));
            let extra = inbox.next().await?;
            let last = inbox.next().timeout(2.seconds()).await?;
            Ok(format!("{label}:{value}:{extra}:{last:?}"))
        }
    }

    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = workflow_worker_config(root, env)?;
                if !DATABASE {
                    config.insert(
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    );
                }
                config.insert("queue".into(), json!({"default":"sync"}));
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    if DATABASE {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    }
    app.boot().await.unwrap();
    let application = app.app();
    application.freeze_time();
    let first = application
        .scope(async {
            let start = || {
                ReviewWorkflow {
                    label: "private-fixture".into(),
                }
                .start()
                .unique("review-key")
                .purge_when_finished()
            };
            let (a, b) = tokio::join!(start(), start());
            let (a, b) = (a.unwrap(), b.unwrap());
            let first = match (a, b) {
                (Started::New(id), Started::Existing(other))
                | (Started::Existing(other), Started::New(id)) => {
                    assert_eq!(id, other);
                    id
                }
                result => panic!("unexpected unique start: {result:?}"),
            };
            let wait = format!("{first}.1");
            let inbox = format!("{first}.2");
            assert_eq!(
                workflow::waiting_for(&wait).await.unwrap().unwrap().id(),
                first
            );
            workflow::advance(first, Default::default()).await.unwrap();
            assert_eq!(
                workflow::waiting_for(&wait).await.unwrap().unwrap().id(),
                first
            );
            assert_eq!(
                workflow::resume(wait.as_str(), 2u32).await.unwrap(),
                Resumed::Delivered
            );
            assert_eq!(
                workflow::resume(inbox.as_str(), 3u32).await.unwrap(),
                Resumed::Delivered
            );
            assert_eq!(
                workflow::resume(inbox.as_str(), 4u32).await.unwrap(),
                Resumed::Delivered
            );
            let info = workflow::find(first).await.unwrap().unwrap();
            assert_eq!(info.status(), Status::Completed);
            assert!(info.purged());
            assert_eq!(info.output::<String>().unwrap(), None);
            assert_eq!(info.steps()[0].name(), "prepare");
            let store = workflow::store().await.unwrap();
            let record = store.find(first).await.unwrap().unwrap();
            assert_eq!(record.input, "null");
            assert!(
                store
                    .entries(first)
                    .await
                    .unwrap()
                    .iter()
                    .all(|entry| entry.output.is_none())
            );
            let Started::New(next) = start().await.unwrap() else {
                panic!("expected a new run after completion")
            };
            assert_ne!(first, next);
            assert_eq!(
                workflow::resume(wait.as_str(), 9u32).await.unwrap(),
                Resumed::NotFound
            );
            assert_eq!(
                workflow::find(next).await.unwrap().unwrap().status(),
                Status::Waiting
            );
            first
        })
        .await;
    let shown = app.artisan(["workflow:show", &first.to_string()]).await;
    shown.assert_successful();
    assert!(shown.stdout.contains("<数据已清除>"));
    assert!(!shown.stdout.contains("private-fixture"));
    if DATABASE {
        app.artisan(["migrate:rollback", "--force"])
            .await
            .assert_successful();
    }
}

#[tokio::test]
async fn workflow_compensation_survives_retries_without_repeating_forward_effects() {
    use openrust::{
        database::migrations::MigrationEntry, testing::RunsWorkflows, time::ToSpan, workflow,
    };
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    static FORWARD: AtomicUsize = AtomicUsize::new(0);
    static UNDO: AtomicUsize = AtomicUsize::new(0);
    #[derive(openrust::queue::Queueable)]
    struct Purchase;
    #[openrust::workflow::workflow(name = "test.workflow.compensate")]
    impl Purchase {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<()> {
            run.definition_version(1, 1).await?;
            run.compensate_on_failure(
                async {
                    run.step("charge", async { Ok(123u32) }).await?;
                    run.step("ship", async {
                        FORWARD.fetch_add(1, SeqCst);
                        Err(openrust::fail("shipping failed"))
                    })
                    .tries(1)
                    .await
                },
                async {
                    assert_eq!(run.completed_step::<u32>("charge")?, Some(123));
                    assert_eq!(run.completed_step::<()>("ship")?, None);
                    if UNDO.fetch_add(1, SeqCst) == 0 {
                        return Err(openrust::fail("refund unavailable"));
                    }
                    Ok(())
                },
            )
            .await
        }
    }
    static TABLES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(TABLES)
    })
    .unwrap();
    fixture
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let app = fixture.app();
    app.freeze_time();
    let purchase = app.workflow(Purchase).await;
    purchase.assert_retrying("__openrust_compensation_v1");
    app.travel(10.seconds());
    purchase
        .advance()
        .await
        .assert_failed_with("shipping failed");
    app.scope(async {
        assert!(
            workflow::store()
                .await
                .unwrap()
                .retry(purchase.id(), workflow::now())
                .await
                .unwrap()
        );
    })
    .await;
    purchase
        .advance()
        .await
        .assert_failed_with("shipping failed");
    assert_eq!(FORWARD.load(SeqCst), 1);
    assert_eq!(UNDO.load(SeqCst), 2);
    fixture
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_pins_the_definition_before_side_effects_and_rejects_incompatible_replay() {
    use openrust::{testing::RunsWorkflows, time::ToSpan, workflow};
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    static RELEASE: AtomicU32 = AtomicU32::new(1);
    #[derive(openrust::queue::Queueable)]
    struct Versioned;
    #[openrust::workflow::workflow(name = "test.workflow.versioned")]
    impl Versioned {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<u32> {
            let release = RELEASE.load(SeqCst);
            if release == 0 {
                return Ok(0);
            }
            let version = run
                .definition_version(if release == 3 { 3 } else { 1 }, release)
                .await?;
            run.sleep(1.seconds()).named("pause").await?;
            run.step("publish", async { Ok(version) }).await
        }
    }
    use openrust::database::migrations::MigrationEntry;
    static TABLES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(TABLES)
    })
    .unwrap();
    fixture
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let app = fixture.app();
    app.freeze_time();
    let old = app.workflow(Versioned).await;
    old.assert_sleeping();
    RELEASE.store(2, SeqCst);
    app.travel(1.seconds());
    old.advance().await.assert_completed_with(1);
    let removed = app.workflow(Versioned).await;
    let incompatible = app.workflow(Versioned).await;
    let new = app.workflow(Versioned).await;
    app.travel(1.seconds());
    new.advance().await.assert_completed_with(2);
    RELEASE.store(3, SeqCst);
    incompatible
        .advance()
        .await
        .assert_failed_with("定义版本超出支持范围")
        .assert_step_not_ran("publish");
    RELEASE.store(0, SeqCst);
    removed
        .advance()
        .await
        .assert_failed_with("未确认已记录的定义版本");
    fixture
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_runner_enforces_deterministic_operations() {
    use openrust::{testing::RunsWorkflows, time::ToSpan, workflow};

    #[derive(openrust::queue::Queueable)]
    struct DeterministicWorkflow {
        scenario: u8,
    }

    #[openrust::workflow::workflow(name = "test.workflow.deterministic")]
    impl DeterministicWorkflow {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<()> {
            match self.scenario {
                0 => {
                    run.step("first", async { Ok(()) }).await?;
                    std::future::pending::<()>().await;
                }
                1 => {
                    run.step("same", async { Ok(()) }).await?;
                    run.step("same", async { Ok(()) }).await?;
                }
                2 => {
                    tokio::try_join!(
                        run.sleep(1.seconds()).into_future(),
                        run.sleep(2.seconds()).into_future()
                    )?;
                }
                _ => {
                    tokio::try_join!(
                        run.sleep(1.seconds()).named("first").into_future(),
                        run.sleep(2.seconds()).named("second").into_future()
                    )?;
                }
            }
            Ok(())
        }
    }

    use std::future::IntoFuture;
    let app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en"})),
                (
                    "workflow".into(),
                    json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                ),
                ("queue".into(), json!({"default":"sync"})),
            ]
            .into())
        })
    })
    .unwrap();
    let application = app.app();
    application.freeze_time();
    application
        .workflow(DeterministicWorkflow { scenario: 0 })
        .await
        .assert_failed_with("等待步骤之外的操作");
    application
        .workflow(DeterministicWorkflow { scenario: 1 })
        .await
        .assert_failed_with("runs twice");
    application
        .workflow(DeterministicWorkflow { scenario: 2 })
        .await
        .assert_failed_with("sleep that overlaps another operation");
    let run = application
        .workflow(DeterministicWorkflow { scenario: 3 })
        .await;
    run.assert_sleeping();
    application.travel(1.seconds());
    run.advance().await.assert_sleeping();
    application.travel(1.seconds());
    run.advance().await.assert_completed();
}

#[tokio::test]
async fn workflow_fake_records_http_starts_and_transaction_commits() {
    use openrust::{database::Db, workflow};

    #[derive(openrust::queue::Queueable)]
    struct FakeWorkflow {
        value: u32,
    }

    #[openrust::workflow::workflow(name = "test.workflow.fake")]
    impl FakeWorkflow {
        async fn handle(self, _run: &workflow::Run) -> openrust::Result<u32> {
            Ok(self.value)
        }
    }

    let create = || {
        TestApp::create(|builder| {
            builder
                .with_config(|root, env| {
                    let mut config = workflow_worker_config(root, env)?;
                    config.insert(
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    );
                    config.insert("queue".into(), json!({"default":"sync"}));
                    Ok(config)
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/start-fake", || async {
                        let id = FakeWorkflow { value: 42 }.start().await?;
                        Ok::<_, openrust::Error>(openrust::http::Response::json(
                            openrust::http::StatusCode::OK,
                            id,
                        )?)
                    })?;
                    Ok(())
                }))
        })
        .unwrap()
    };
    let mut app = create();
    app.boot().await.unwrap();
    let fake = app.app().scope(async { workflow::fake() }).await;
    fake.assert_nothing_started();
    let id: RunId = app.get("/start-fake").await.unwrap().try_json().unwrap();
    fake.assert_started::<FakeWorkflow>()
        .assert_started_where::<FakeWorkflow>(|input| input.value == 42);
    assert!(app.app().scope(workflow::find(id)).await.unwrap().is_none());

    let inner = app.app().scope(async { workflow::fake() }).await;
    app.get("/start-fake").await.unwrap().assert_status(200);
    inner.assert_started_times::<FakeWorkflow>(1);
    fake.assert_started_times::<FakeWorkflow>(1);
    drop(inner);

    let mut independent = create();
    let id: RunId = independent
        .get("/start-fake")
        .await
        .unwrap()
        .try_json()
        .unwrap();
    assert_eq!(
        independent
            .app()
            .scope(workflow::find(id))
            .await
            .unwrap()
            .unwrap()
            .status(),
        Status::Completed
    );
    fake.assert_started_times::<FakeWorkflow>(1);

    app.app()
        .scope(async {
            let mut transaction = Db::begin_transaction().await.unwrap();
            let start = transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        Ok(FakeWorkflow { value: 99 }
                            .start()
                            .unique("fake-key")
                            .await
                            .unwrap())
                    })
                })
                .await
                .unwrap();
            assert!(matches!(start, workflow::Started::Pending(_)));
            fake.assert_started_times::<FakeWorkflow>(1);
            transaction.roll_back(None).await.unwrap();
            fake.assert_started_times::<FakeWorkflow>(1);

            let mut transaction = Db::begin_transaction().await.unwrap();
            let start = transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        Ok(FakeWorkflow { value: 100 }
                            .start()
                            .unique("fake-key")
                            .await
                            .unwrap())
                    })
                })
                .await
                .unwrap();
            assert!(matches!(start, workflow::Started::Pending(_)));
            fake.assert_started_times::<FakeWorkflow>(1);
            transaction.commit().await.unwrap();
            fake.assert_started_times::<FakeWorkflow>(2)
                .assert_started_where::<FakeWorkflow>(|input| input.value == 100);
            assert!(workflow::find(start.id()).await.unwrap().is_none());
        })
        .await;

    drop(fake);
    let id: RunId = app.get("/start-fake").await.unwrap().try_json().unwrap();
    assert_eq!(
        app.app()
            .scope(workflow::find(id))
            .await
            .unwrap()
            .unwrap()
            .status(),
        Status::Completed
    );
}

#[tokio::test]
async fn workflow_public_start_and_resume_dispatch_through_queue() {
    use openrust::workflow::{self, Resumed, Started};
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    ),
                    ("queue".into(), json!({"default":"sync"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/workflow-start", || async {
                    let Started::New(id) = ReplayWorkflow
                        .start()
                        .unique("test-key")
                        .claim("replay-approval")
                        .await?
                    else {
                        panic!("expected new workflow")
                    };
                    assert_eq!(workflow::find(id).await?.unwrap().status(), Status::Waiting);
                    assert_eq!(
                        ReplayWorkflow.start().unique("test-key").await?,
                        Started::Existing(id)
                    );
                    assert_eq!(
                        workflow::resume("replay-approval", 2u32).await?,
                        Resumed::Delivered
                    );
                    assert_eq!(
                        workflow::resume("replay-approval", 3u32).await?,
                        Resumed::NotFound
                    );
                    let info = workflow::find(id).await?.unwrap();
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        info,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/workflow-start")
        .await
        .unwrap()
        .assert_json_path("status", json!("completed"))
        .assert_json_path("output", json!(42));
}

#[derive(openrust::queue::Queueable)]
struct FailingWorkflow;

impl openrust::workflow::Workflow for FailingWorkflow {
    const NAME: &'static str = "test.workflow.failure";
    type Output = ();

    async fn handle(self, run: &openrust::workflow::Run) -> openrust::Result<()> {
        run.step("decline", async {
            Err(openrust::workflow::fatal(openrust::fail("declined")))
        })
        .await
    }
}

openrust::workflow::__inventory::submit! {
    openrust::workflow::__Registration::new::<FailingWorkflow>()
}

#[tokio::test]
async fn workflow_advance_replays_steps_and_waits_in_http_consumer() {
    use openrust::workflow::{
        self, Advanced, Workflow,
        events::{RunCompleted, RunFailed},
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/workflow-advance", || async {
                    let store = workflow::store().await?;
                    let id = RunId::generate();
                    let mut start = run(id, Timestamp::now());
                    start.workflow = ReplayWorkflow::NAME.into();
                    start.input = openrust::queue::Queueable::__store(
                        &ReplayWorkflow,
                        &mut Default::default(),
                    )?
                    .to_string();
                    store.create(start).await?;
                    let events = openrust::support::facades::Event::fake(&[
                        RunCompleted::NAME,
                        RunFailed::NAME,
                    ])?;
                    assert!(matches!(
                        workflow::advance(id, Default::default()).await?,
                        Advanced::Waiting { wake_at: None, .. }
                    ));
                    assert_eq!(
                        store.resume("replay-approval", "2".into()).await?,
                        Delivery::Due(id)
                    );
                    let mut replacements = std::collections::HashMap::new();
                    replacements.insert("calculate".into(), "999".into());
                    assert!(matches!(
                        workflow::advance(id, replacements).await?,
                        Advanced::Completed
                    ));
                    assert!(matches!(
                        workflow::advance(id, Default::default()).await?,
                        Advanced::Ended
                    ));
                    events.assert_dispatched_times(RunCompleted::NAME, 1);
                    let info = workflow::find(id).await?.unwrap();
                    assert_eq!(info.output::<u32>()?, Some(42));
                    assert_eq!(info.attributes()["phase"], "completed");
                    assert_eq!(info.steps().len(), 2);
                    let failed_id = RunId::generate();
                    let mut failed = run(failed_id, Timestamp::now());
                    failed.workflow = FailingWorkflow::NAME.into();
                    failed.input = openrust::queue::Queueable::__store(
                        &FailingWorkflow,
                        &mut Default::default(),
                    )?
                    .to_string();
                    store.create(failed).await?;
                    let Advanced::Failed(error) =
                        workflow::advance(failed_id, Default::default()).await?
                    else {
                        panic!("expected workflow failure")
                    };
                    assert!(error.is::<workflow::StepFailed>());
                    let failed = workflow::find(failed_id).await?.unwrap();
                    assert_eq!(failed.status(), Status::Failed);
                    assert_eq!(failed.steps()[0].tries(), 1);
                    assert!(matches!(
                        workflow::advance(failed_id, Default::default()).await?,
                        Advanced::Ended
                    ));
                    events.assert_dispatched_times(RunFailed::NAME, 1);
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        info,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/workflow-advance")
        .await
        .unwrap()
        .assert_json_path("status", json!("completed"))
        .assert_json_path("output", json!(42));
}

#[tokio::test]
async fn workflow_public_operations_read_and_cancel_a_waiting_run_over_http() {
    use openrust::{
        support::facades::Event,
        workflow::{self, Token, events::RunCancelled},
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "workflow".into(),
                        json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/workflow-operations", || async {
                    let store = workflow::store().await?;
                    let now = Timestamp::now();
                    let id = RunId::generate();
                    store.create(run(id, now)).await?;
                    let Claim::Claimed { lease, .. } =
                        store.claim(id, Duration::from_secs(30)).await?
                    else {
                        panic!("expected lease")
                    };
                    let mut entry = Entry::pending(Kind::Wait, "approval", now);
                    entry.tries = 1;
                    store.record(id, &lease, entry).await?;
                    assert_eq!(
                        store.wait(id, &lease, "approval", 1).await?,
                        Waited::Waiting
                    );
                    store
                        .release(id, &lease, Outcome::Waiting { wake_at: None }, now)
                        .await?;
                    #[derive(serde::Serialize, serde::Deserialize)]
                    enum Decision {
                        Approved,
                        Rejected,
                    }
                    let token = Token::<Decision>::new("approval");
                    assert_eq!(serde_json::to_value(&token)?, json!("approval"));
                    let restored: Token<Decision> = serde_json::from_value(json!("approval"))?;
                    assert_eq!(token, restored);
                    let waiting = workflow::waiting_for(&restored).await?.unwrap();
                    assert_eq!(waiting.id(), id);
                    assert_eq!(waiting.waiting_for().collect::<Vec<_>>(), ["approval"]);
                    let events = Event::fake(&[RunCancelled::NAME])?;
                    assert!(workflow::cancel(id).reason("declined").await?);
                    assert!(!workflow::cancel(id).await?);
                    events.assert_dispatched_times(RunCancelled::NAME, 1);
                    assert!(workflow::waiting_for("approval").await?.is_none());
                    let info = workflow::find(id).await?.unwrap();
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        info,
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/workflow-operations")
        .await
        .unwrap()
        .assert_json_path("status", json!("cancelled"))
        .assert_json_path("error", json!("declined"));
}

fn run(id: RunId, at: Timestamp) -> NewRun {
    NewRun::__starting(
        id,
        "sample".into(),
        "{}".into(),
        "{}".into(),
        ("database".into(), "default".into()),
        at,
    )
}

async fn verify_lease_takeover(store: &impl Store) {
    let now = Timestamp::now();
    let id = RunId::generate();
    assert_eq!(store.create(run(id, now)).await.unwrap(), Created::Saved);
    assert!(store.claim(id, Duration::MAX).await.is_err());
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Pending
    );

    let Claim::Claimed { lease: expired, .. } = store.claim(id, Duration::ZERO).await.unwrap()
    else {
        panic!("零租期任务未领取");
    };
    assert!(
        store
            .overdue(now)
            .await
            .unwrap()
            .iter()
            .any(|run| run.id == id)
    );
    let duration = Duration::from_secs(30);
    let (left, right) = tokio::join!(store.claim(id, duration), store.claim(id, duration));
    let lease = match (left.unwrap(), right.unwrap()) {
        (Claim::Claimed { lease, .. }, Claim::Held)
        | (Claim::Held, Claim::Claimed { lease, .. }) => lease,
        other => panic!("应仅有一个竞争者领取：{other:?}"),
    };
    assert_ne!(lease, expired);
    let alternate = openrust::workflow::store::Lease::new(lease.as_str().to_ascii_uppercase());
    if alternate != lease {
        assert!(!store.renew(id, &alternate, Duration::ZERO).await.unwrap());
        assert!(store.renew(id, &lease, duration).await.unwrap());
    }
    assert!(!store.renew(id, &expired, duration).await.unwrap());
    assert!(store.renew(id, &lease, Duration::MAX).await.is_err());
    assert!(matches!(
        store.claim(id, duration).await.unwrap(),
        Claim::Held
    ));
    assert!(
        !store
            .overdue(now)
            .await
            .unwrap()
            .iter()
            .any(|run| run.id == id)
    );

    assert!(store.renew(id, &lease, Duration::ZERO).await.unwrap());
    assert!(
        store
            .overdue(now)
            .await
            .unwrap()
            .iter()
            .any(|run| run.id == id)
    );
    let Claim::Claimed { lease: next, .. } = store.claim(id, duration).await.unwrap() else {
        panic!("续租后到期的任务未重新领取");
    };
    let completed = || Outcome::Completed {
        output: "null".into(),
    };
    assert!(!store.release(id, &lease, completed(), now).await.unwrap());
    assert!(store.release(id, &next, completed(), now).await.unwrap());
    assert!(matches!(
        store.claim(id, duration).await.unwrap(),
        Claim::Ended
    ));
}

async fn verify_unique_key_isolation(store: &impl Store) {
    let now = Timestamp::now();
    let create = |key: &str| {
        let mut start = run(RunId::generate(), now);
        start.unique = Some(key.to_owned());
        start
    };
    let original = create("Tenant-X:7");
    let id = original.id;
    assert_eq!(store.create(original).await.unwrap(), Created::Saved);
    let mut replacement = run(id, now);
    replacement.workflow = "replacement".into();
    replacement.tokens.push("replacement-token".into());
    assert!(store.create(replacement).await.is_err());
    assert_ne!(
        store.find(id).await.unwrap().unwrap().workflow,
        "replacement"
    );
    assert!(store.waiting("replacement-token").await.unwrap().is_none());
    // 不区分大小写的唯一索引可以拒绝冲突，但不能返回另一租户的运行编号。
    for key in ["tenant-x:7", "Tenant-X:7 "] {
        match store.create(create(key)).await {
            Ok(result) => assert_eq!(result, Created::Saved, "{key:?}"),
            Err(error) => assert!(
                error
                    .to_string()
                    .contains("唯一键在当前数据库排序规则下发生冲突"),
                "{error:#}"
            ),
        }
    }
    assert_eq!(
        store.create(create("Tenant-X:7")).await.unwrap(),
        Created::Existing(id)
    );
}

async fn verify_literal_workflow_keys(store: &impl Store) {
    let now = Timestamp::now();
    let id = RunId::generate();
    let mut input = run(id, now);
    input.workflow = "Invoice".into();
    input.attributes.insert("Tenant".into(), "Acme".into());
    assert_eq!(store.create(input).await.unwrap(), Created::Saved);
    let mut filter = Filter::new(1);
    filter.workflow = Some("Invoice".into());
    filter.attributes.insert("Tenant".into(), "Acme".into());
    assert_eq!(store.list(filter.clone()).await.unwrap()[0].id, id);
    for (workflow, name, value) in [
        ("invoice", "Tenant", "Acme"),
        ("Invoice", "tenant", "Acme"),
        ("Invoice", "Tenant", "acme"),
        ("Invoice", "Tenant", "Acme "),
    ] {
        filter.workflow = Some(workflow.into());
        filter.attributes = [(name.into(), value.into())].into();
        assert!(
            store.list(filter.clone()).await.unwrap().is_empty(),
            "{filter:?}"
        );
    }
    let Claim::Claimed { lease, .. } = store.claim(id, Duration::from_secs(60)).await.unwrap()
    else {
        panic!("未领取")
    };
    let mut entry = Entry::pending(Kind::Step, "Charge", now);
    entry.status = EntryStatus::Completed;
    entry.output = Some("42".into());
    assert!(store.record(id, &lease, entry.clone()).await.unwrap());
    entry.name = "charge".into();
    entry.output = Some("99".into());
    let result = store.record(id, &lease, entry).await;
    let entries = store.entries(id).await.unwrap();
    assert_eq!(entries[0].output.as_deref(), Some("42"));
    match result {
        Ok(true) => assert_eq!(entries.len(), 2),
        Err(error) => assert!(
            error
                .to_string()
                .contains("步骤名称在当前数据库排序规则下发生冲突")
        ),
        Ok(false) => panic!("有效租约不能被当成过期"),
    }
    let mut selected = Filter::new(1);
    selected.attributes.insert("Tenant".into(), "Acme".into());
    assert_eq!(store.list(selected.clone()).await.unwrap()[0].id, id);
    // 操作员确认前变更了归属，旧筛选结果不再有权取消。
    assert!(
        store
            .set_attributes(id, &lease, [("Tenant".into(), "acme".into())].into())
            .await
            .unwrap()
    );
    assert!(
        !store
            .cancel_matching(id, None, now, selected.clone())
            .await
            .unwrap()
    );
    selected.attributes.insert("Tenant".into(), "acme".into());
    selected.status = Some(Status::Pending);
    assert!(
        !store
            .cancel_matching(id, None, now, selected.clone())
            .await
            .unwrap()
    );
    selected.status = Some(Status::Running);
    assert!(
        store
            .cancel_matching(id, None, now, selected)
            .await
            .unwrap()
    );
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Cancelled
    );
}

#[tokio::test]
async fn memory_workflow_lease_and_wakeup_boundaries() {
    let store = MemoryStore::default();
    verify_lease_takeover(&store).await;
    verify_rescheduled_wakeup(&store).await;
    verify_unique_key_isolation(&store).await;
    verify_literal_workflow_keys(&store).await;
}

#[tokio::test]
async fn pruned_workflow_lease_cannot_mutate_a_recreated_run() {
    let store = MemoryStore::default();
    let id = RunId::generate();
    let now = Timestamp::now();
    let duration = Duration::from_secs(60);
    let start = async || {
        assert_eq!(store.create(run(id, now)).await.unwrap(), Created::Saved);
        let Claim::Claimed { lease, .. } = store.claim(id, duration).await.unwrap() else {
            panic!("无法领取新运行");
        };
        lease
    };
    let previous = start().await;
    assert!(store.cancel(id, None, now).await.unwrap());
    let cutoff = now.checked_add(Duration::from_secs(1)).unwrap();
    assert_eq!(store.prune(cutoff).await.unwrap(), 1);

    let current = start().await;
    let step = Entry::pending(Kind::Step, "publish", now);
    assert!(!store.record(id, &previous, step.clone()).await.unwrap());
    assert!(!store.renew(id, &previous, duration).await.unwrap());
    let finish = || Outcome::Completed {
        output: "42".into(),
    };
    assert!(!store.release(id, &previous, finish(), now).await.unwrap());
    assert!(store.entries(id).await.unwrap().is_empty());
    assert!(store.record(id, &current, step).await.unwrap());
    assert!(store.release(id, &current, finish(), now).await.unwrap());
}

#[tokio::test]
async fn workflow_archive_moves_only_finished_runs_and_never_overwrites_a_snapshot() {
    use openrust::{
        database::{Db, migrations::MigrationEntry},
        workflow::{DatabaseStore, WorkflowArchiveTable},
    };
    static TABLES: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_workflow.rs",
            &workflow_migration::Definition,
        ),
        MigrationEntry::new("database/migrations/0002_archive.rs", &WorkflowArchiveTable),
    ];
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(TABLES)
    })
    .unwrap();
    fixture
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = fixture
        .app()
        .scope(async { Db::connection(None).unwrap() })
        .await;
    let store =
        DatabaseStore::new(db.clone(), openrust::config::workflow::DatabaseStore::new()).unwrap();
    let now = Timestamp::from_second(1800000000).unwrap();
    let before = now.checked_add(Duration::from_secs(1)).unwrap();
    let [done, cancelled, failed, live] = std::array::from_fn(|_| RunId::generate());
    for id in [done, cancelled, failed, live] {
        let mut input = run(id, now);
        input.attributes.insert("tenant".into(), "alpha".into());
        store.create(input).await.unwrap();
        if id == live {
            continue;
        }
        if id == cancelled {
            assert!(store.cancel(id, None, now).await.unwrap());
            continue;
        }
        let Claim::Claimed { lease, .. } = store.claim(id, Duration::from_secs(60)).await.unwrap()
        else {
            panic!("未领取")
        };
        let mut step = Entry::pending(Kind::Step, "publish", now);
        step.status = EntryStatus::Completed;
        step.output = Some("42".into());
        assert!(store.record(id, &lease, step).await.unwrap());
        let outcome = if id == done {
            Outcome::Completed {
                output: "42".into(),
            }
        } else {
            Outcome::Failed {
                error: "retry".into(),
            }
        };
        assert!(store.release(id, &lease, outcome, now).await.unwrap());
    }
    assert_eq!(store.archive_before(now, 10).await.unwrap(), 0);
    assert_eq!(store.archive_before(before, 1).await.unwrap(), 1);
    let snapshot = store.archived(done).await.unwrap().unwrap();
    assert_eq!(snapshot.output::<u32>().unwrap(), Some(42));
    assert_eq!(snapshot.steps()[0].name(), "publish");
    assert_eq!(snapshot.attributes()["tenant"], "alpha");
    assert!(store.find(done).await.unwrap().is_none());
    assert!(store.entries(done).await.unwrap().is_empty());
    assert_eq!(store.archive_before(before, 10).await.unwrap(), 1);
    assert_eq!(
        store.archived(cancelled).await.unwrap().unwrap().status(),
        Status::Cancelled
    );
    assert!(store.retry(failed, now).await.unwrap());
    assert!(store.find(live).await.unwrap().is_some());
    store.create(run(done, now)).await.unwrap();
    assert!(store.cancel(done, None, now).await.unwrap());
    assert!(store.archive_before(before, 10).await.is_err());
    assert_eq!(
        store.find(done).await.unwrap().unwrap().status,
        Status::Cancelled
    );
    assert_eq!(store.archived(done).await.unwrap(), Some(snapshot));
    fixture
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_exit_code(1);
    db.table("workflow_archives").delete().await.unwrap();
    fixture
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn database_workflow_lease_and_wakeup_boundaries() {
    use openrust::{
        config::workflow::DatabaseStore as Settings,
        database::{Db, migrations::MigrationEntry},
        workflow::store::DatabaseStore,
    };

    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.freeze_time().await.unwrap();
    app.app()
        .scope(async {
            let store = DatabaseStore::new(Db::connection(None).unwrap(), Settings::new()).unwrap();
            verify_lease_takeover(&store).await;
            verify_rescheduled_wakeup(&store).await;
            if matches!(
                Db::connection(None).unwrap().driver(),
                openrust::database::Driver::MySql | openrust::database::Driver::MariaDb
            ) {
                let long = "x".repeat(400);
                for field in ["workflow", "queue", "unique", "token"] {
                    let id = RunId::generate();
                    let mut input = run(id, Timestamp::now());
                    match field {
                        "workflow" => input.workflow = long.clone(),
                        "queue" => input.queue = long.clone(),
                        "unique" => input.unique = Some(long.clone()),
                        _ => input.tokens.push(long.clone()),
                    }
                    assert!(store.create(input).await.is_err(), "{field}");
                    assert!(store.find(id).await.unwrap().is_none());
                }
            }
            verify_unique_key_isolation(&store).await;
            verify_literal_workflow_keys(&store).await;
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

async fn verify_rescheduled_wakeup(store: &impl Store) {
    let old = Timestamp::new(1_800_000_000, 250_000_001).unwrap();
    let new = old.checked_add(Duration::from_nanos(1)).unwrap();
    let id = RunId::generate();
    let mut start = run(id, old);
    start.wake_at = old;
    assert_eq!(store.create(start).await.unwrap(), Created::Saved);
    assert_eq!(store.overdue(old).await.unwrap()[0].id, id);

    let duration = Duration::from_secs(60);
    let Claim::Claimed { lease, .. } = store.claim_for(id, duration, Some(old)).await.unwrap()
    else {
        panic!("旧排期未领取");
    };
    let mut sleep = Entry::pending(Kind::Sleep, "pause", old);
    sleep.wake_at = Some(new);
    assert!(store.record(id, &lease, sleep).await.unwrap());
    assert!(
        store
            .release(id, &lease, Outcome::Waiting { wake_at: Some(new) }, old)
            .await
            .unwrap()
    );
    assert_eq!(store.find(id).await.unwrap().unwrap().wake_at, Some(new));
    assert!(store.overdue(old).await.unwrap().is_empty());
    assert_eq!(store.overdue(new).await.unwrap()[0].id, id);
    assert!(matches!(
        store.claim_for(id, duration, Some(old)).await.unwrap(),
        Claim::Superseded
    ));
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Waiting
    );

    let (late, current) = tokio::join!(
        store.claim_for(id, duration, Some(old)),
        store.claim_for(id, duration, Some(new)),
    );
    assert!(matches!(late.unwrap(), Claim::Superseded));
    let Claim::Claimed { entries, lease, .. } = current.unwrap() else {
        panic!("新排期未领取");
    };
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].wake_at, Some(new));
    assert!(
        store
            .release(
                id,
                &lease,
                Outcome::Completed {
                    output: "null".into()
                },
                new
            )
            .await
            .unwrap()
    );
    assert!(store.overdue(new).await.unwrap().is_empty());
}

#[tokio::test]
async fn artisan_workflow_commands_filter_show_cancel_and_prune() {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en"})),
                (
                    "workflow".into(),
                    json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                ),
            ]
            .into())
        })
    })
    .unwrap();
    app.artisan(["workflow:list", "--json"])
        .await
        .assert_successful()
        .expects_output("[]");
    let store = app
        .app()
        .make::<openrust::workflow::StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    let id = RunId::generate();
    let other = RunId::generate();
    let now = Timestamp::now();
    let mut first = run(id, now);
    first.attributes.insert("tenant".into(), "alpha".into());
    store.create(first).await.unwrap();
    store.create(run(other, now)).await.unwrap();
    let listed = app
        .artisan(["workflow:list", "--attribute=tenant=alpha", "--json"])
        .await;
    listed.assert_successful();
    let listed: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], json!(id));
    app.artisan(["workflow:cancel"]).await.assert_exit_code(1);
    app.artisan([
        "workflow:cancel",
        "--attribute=tenant=other",
        "--attribute=tenant=alpha",
        "--force",
    ])
    .await
    .assert_exit_code(1);
    let mut stale = Filter::new(1);
    stale.attributes.insert("tenant".into(), "other".into());
    assert!(
        !app.app()
            .scope(async { openrust::workflow::cancel(id).matching(stale).await })
            .await
            .unwrap()
    );
    app.artisan([
        "workflow:cancel",
        "--name=sample",
        "--attribute=tenant=alpha",
        "--force",
        "--reason=cancelled by operator",
    ])
    .await
    .assert_successful();
    let shown = app
        .artisan(["workflow:show", &id.to_string(), "--json"])
        .await;
    shown.assert_successful();
    let shown: serde_json::Value = serde_json::from_str(&shown.stdout).unwrap();
    assert_eq!(shown["status"], "cancelled");
    assert_eq!(shown["error"], "cancelled by operator");
    app.artisan(["workflow:cancel", &id.to_string()])
        .await
        .assert_exit_code(1);
    app.artisan(["workflow:show", "missing", "--json"])
        .await
        .assert_exit_code(1);
    assert_eq!(
        store.find(other).await.unwrap().unwrap().status,
        Status::Pending
    );
    app.artisan(["workflow:prune", "--hours=0"])
        .await
        .assert_successful();
    assert!(store.find(id).await.unwrap().is_none());
    assert!(store.find(other).await.unwrap().is_some());
}

#[tokio::test]
async fn artisan_workflow_cancel_limits_unfinished_runs_across_statuses() {
    use openrust::{database::migrations::MigrationEntry, workflow::StoreManager};
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let store = app
        .app()
        .make::<StoreManager>()
        .await
        .unwrap()
        .store(None)
        .await
        .unwrap();
    let (pending, waiting, running, completed) = (
        RunId::generate(),
        RunId::generate(),
        RunId::generate(),
        RunId::generate(),
    );
    let now = Timestamp::now();
    for id in [pending, waiting, running, completed] {
        store.create(run(id, now)).await.unwrap();
    }
    for (id, outcome) in [
        (waiting, Some(Outcome::Waiting { wake_at: None })),
        (running, None),
        (
            completed,
            Some(Outcome::Completed {
                output: "42".into(),
            }),
        ),
    ] {
        let Claim::Claimed { lease, .. } = store.claim(id, Duration::from_secs(60)).await.unwrap()
        else {
            panic!("应领取工作流运行 {id}");
        };
        if let Some(outcome) = outcome {
            assert!(store.release(id, &lease, outcome, now).await.unwrap());
        }
    }
    app.artisan(["workflow:cancel", "--name=Sample", "--force"])
        .await
        .assert_successful();
    assert_eq!(
        store.find(running).await.unwrap().unwrap().status,
        Status::Running
    );
    app.artisan(["workflow:cancel", "--name=sample", "--limit=2", "--force"])
        .await
        .assert_successful();
    for (id, expected) in [
        (pending, Status::Pending),
        (waiting, Status::Cancelled),
        (running, Status::Cancelled),
        (completed, Status::Completed),
    ] {
        assert_eq!(
            store.find(id).await.unwrap().unwrap().status,
            expected,
            "{id}"
        );
    }
    app.artisan([
        "workflow:cancel",
        "--status=completed",
        "--limit=1",
        "--force",
    ])
    .await
    .assert_exit_code(1);
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn workflow_cancellation_lets_in_flight_steps_finish() {
    use openrust::{
        database::migrations::MigrationEntry,
        support::facades::{Db, Schema},
        workflow,
    };

    #[derive(openrust::queue::Queueable)]
    struct CancelDuringParallelSteps;

    #[openrust::workflow::workflow(name = "test.workflow.cancel-parallel", queue = "workflow")]
    impl CancelDuringParallelSteps {
        async fn handle(self, run: &workflow::Run) -> openrust::Result<()> {
            let sibling_started = tokio::sync::Notify::new();
            let cancelled = tokio::sync::Notify::new();
            let (fast, slow) = tokio::join!(
                async {
                    run.step("short", async {
                        sibling_started.notified().await;
                        assert!(workflow::cancel(run.id()).await?);
                        cancelled.notify_one();
                        record("short").await
                    })
                    .await
                },
                async {
                    run.step("long", async {
                        sibling_started.notify_one();
                        cancelled.notified().await;
                        // 穿过 20 秒的租约续期边界。
                        tokio::time::sleep(Duration::from_secs(21)).await;
                        record("long").await
                    })
                    .await
                },
            );
            record("after-join").await?;
            fast?;
            slow?;
            run.step("subsequent", record("subsequent")).await
        }
    }

    async fn record(name: &str) -> openrust::Result<()> {
        Db::table("workflow_cancel_markers")?
            .insert(&[std::collections::BTreeMap::from([(
                "name".into(),
                name.into(),
            )])])
            .await?;
        Ok(())
    }

    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/0001_queue.rs",
            &queue_migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/0002_workflow.rs",
            &workflow_migration::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(workflow_worker_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let id = app
        .app()
        .scope(async {
            Schema::create("workflow_cancel_markers", |table| {
                table.string("name", 48).unique();
            })
            .await
            .unwrap();
            CancelDuringParallelSteps.start().await.unwrap()
        })
        .await;
    app.artisan([
        "queue:work",
        "database",
        "--queue=workflow",
        "--once",
        "--force",
    ])
    .await
    .assert_successful();
    app.app()
        .scope(async {
            let store = workflow::store().await.unwrap();
            let run = store.find(id).await.unwrap().unwrap();
            assert_eq!(run.status, Status::Cancelled);
            assert!(store.entries(id).await.unwrap().is_empty());
            for name in ["short", "long"] {
                assert!(
                    Db::connection(None)
                        .unwrap()
                        .table("workflow_cancel_markers")
                        .r#where("name", "=", name)
                        .exists()
                        .await
                        .unwrap()
                );
            }
            let connection = Db::connection(None).unwrap();
            assert_eq!(
                connection
                    .table("workflow_cancel_markers")
                    .count()
                    .await
                    .unwrap(),
                2
            );
            Schema::drop("workflow_cancel_markers").await.unwrap();
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn memory_store_preserves_workflow_journal_and_token_ownership() {
    let store = MemoryStore::default();
    let now = Timestamp::now();
    let id = RunId::generate();
    let mut start = run(id, now);
    start.unique = Some("unique".into());
    start.tokens.push("token".into());
    assert_eq!(store.create(start).await.unwrap(), Created::Saved);
    let mut duplicate = run(RunId::generate(), now);
    duplicate.unique = Some("unique".into());
    assert_eq!(
        store.create(duplicate).await.unwrap(),
        Created::Existing(id)
    );
    let mut other = run(RunId::generate(), now);
    other.tokens.push("token".into());
    assert!(
        matches!(store.create(other).await.unwrap(), Created::Taken { owner, .. } if owner == id)
    );
    let (first, second) = tokio::join!(
        store.claim(id, Duration::from_secs(30)),
        store.claim(id, Duration::from_secs(30))
    );
    let (lease, held) = match (first.unwrap(), second.unwrap()) {
        (Claim::Claimed { lease, .. }, Claim::Held)
        | (Claim::Held, Claim::Claimed { lease, .. }) => (lease, true),
        other => panic!("unexpected claim: {other:?}"),
    };
    assert!(held);
    assert!(store.wait(id, &lease, "token", 0).await.is_err());
    assert_eq!(store.waiting("token").await.unwrap(), None);
    let mut entry = Entry::pending(Kind::Step, "step", now);
    entry.status = EntryStatus::Completed;
    entry.tries = 1;
    entry.output = Some("42".into());
    assert!(store.record(id, &lease, entry.clone()).await.unwrap());
    assert_eq!(
        store.resume("token", "1".into()).await.unwrap(),
        Delivery::Queued(id)
    );
    assert_eq!(
        store.wait(id, &lease, "token", 1).await.unwrap(),
        Waited::Value("1".into())
    );
    assert_eq!(
        store.wait(id, &lease, "token", 2).await.unwrap(),
        Waited::Waiting
    );
    assert_eq!(
        store.resume("token", "2".into()).await.unwrap(),
        Delivery::Due(id)
    );
    assert!(
        store
            .release(id, &lease, Outcome::Waiting { wake_at: None }, now)
            .await
            .unwrap()
    );
    assert_eq!(store.overdue(now).await.unwrap()[0].id, id);
    let Claim::Claimed {
        lease: next,
        entries,
        ..
    } = store.claim(id, Duration::from_secs(30)).await.unwrap()
    else {
        panic!("expected new claim")
    };
    assert_ne!(next, lease);
    assert_eq!(entries, [entry.clone()]);
    assert!(!store.record(id, &lease, entry).await.unwrap());
    assert_eq!(
        store.wait(id, &next, "token", 2).await.unwrap(),
        Waited::Value("2".into())
    );
    assert!(
        store
            .release(
                id,
                &next,
                Outcome::Completed {
                    output: "true".into()
                },
                now
            )
            .await
            .unwrap()
    );
    assert_eq!(
        store.resume("token", "3".into()).await.unwrap(),
        Delivery::NotFound
    );
    assert_eq!(
        store.list(Filter::new(1)).await.unwrap()[0].status,
        Status::Completed
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn database_resume_does_not_follow_a_reassigned_token() {
    use openrust::{
        config::workflow::DatabaseStore as Settings,
        database::{Db, migrations::MigrationEntry},
        workflow::store::DatabaseStore,
    };
    use std::sync::{Mutex, mpsc};

    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_workflow.rs",
        &workflow_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut config = workflow_worker_config(root, env)?;
                let connections = &mut config.get_mut("database").unwrap()["connections"];
                connections["successor"] = connections["test"].clone();
                Ok(config)
            })
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let original_connection = Db::connection(None).unwrap();
            let successor_connection = Db::connection(Some("successor")).unwrap();
            let folded_tokens = original_connection.get_driver_name() == "mysql";
            if folded_tokens {
                original_connection
                    .unprepared(
                        "ALTER TABLE workflow_worker_workflow_waits MODIFY token VARCHAR(255) \
                         CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL",
                    )
                    .await
                    .unwrap();
            }
            let original =
                DatabaseStore::new(original_connection.clone(), Settings::new()).unwrap();
            let successor = DatabaseStore::new(successor_connection, Settings::new()).unwrap();
            let now = Timestamp::now();
            let old_id = RunId::generate();
            let new_id = RunId::generate();
            let token = "Handoff";
            let mut old = run(old_id, now);
            old.tokens.push(token.into());
            assert_eq!(original.create(old).await.unwrap(), Created::Saved);
            let Claim::Claimed { lease, .. } = original
                .claim(old_id, Duration::from_secs(30))
                .await
                .unwrap()
            else {
                panic!("旧运行未领取");
            };
            assert!(original.wait(old_id, &lease, token, 0).await.is_err());
            assert_eq!(original.waiting(token).await.unwrap(), None);
            assert_eq!(
                original.wait(old_id, &lease, token, 1).await.unwrap(),
                Waited::Waiting
            );
            for variant in ["handoff", "Handoff "] {
                if folded_tokens {
                    assert!(
                        original_connection
                            .table("workflow_waits")
                            .r#where("token", "=", variant)
                            .exists()
                            .await
                            .unwrap()
                    );
                    let mut collision = run(new_id, now);
                    collision.tokens.push(variant.into());
                    assert!(original.create(collision).await.is_err());
                    assert!(original.find(new_id).await.unwrap().is_none());
                }
                assert_eq!(original.waiting(variant).await.unwrap(), None);
                assert_eq!(
                    original.resume(variant, "false".into()).await.unwrap(),
                    Delivery::NotFound
                );
            }

            let (selected, selection) = tokio::sync::oneshot::channel();
            let selected = Mutex::new(Some(selected));
            let (proceed, paused) = mpsc::channel();
            let paused = Mutex::new(paused);
            original_connection.listen(move |query| {
                if query.sql.starts_with("select")
                    && query.sql.contains("workflow_waits")
                    && let Some(selected) = selected.lock().unwrap().take()
                {
                    selected.send(()).unwrap();
                    paused
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(10))
                        .unwrap();
                }
            });
            let delivery =
                tokio::spawn(async move { original.resume(token, "false".into()).await });
            tokio::time::timeout(Duration::from_secs(10), selection)
                .await
                .unwrap()
                .unwrap();

            assert!(successor.cancel(old_id, None, now).await.unwrap());
            let mut next = run(new_id, now);
            next.tokens.push(token.into());
            assert_eq!(successor.create(next).await.unwrap(), Created::Saved);
            let Claim::Claimed { lease, .. } = successor
                .claim(new_id, Duration::from_secs(30))
                .await
                .unwrap()
            else {
                panic!("新运行未领取");
            };
            assert_eq!(
                successor.wait(new_id, &lease, token, 1).await.unwrap(),
                Waited::Waiting
            );
            proceed.send(()).unwrap();
            assert_eq!(delivery.await.unwrap().unwrap(), Delivery::NotFound);
            assert_eq!(
                successor.wait(new_id, &lease, token, 1).await.unwrap(),
                Waited::Waiting
            );
            assert_eq!(
                successor.resume(token, "true".into()).await.unwrap(),
                Delivery::Due(new_id)
            );
            assert_eq!(
                successor.wait(new_id, &lease, token, 1).await.unwrap(),
                Waited::Value("true".into())
            );
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn memory_store_is_shared_by_application_http_consumers() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_services(|services| {
                services.instance(MemoryStore::default());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/start", |store: Inject<MemoryStore>| async move {
                    let id = RunId::generate();
                    store.create(run(id, Timestamp::now())).await?;
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        json!(id.to_string()),
                    )?)
                })?;
                Route::get("/count", |store: Inject<MemoryStore>| async move {
                    let count = store.list(Filter::new(100)).await?.len();
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        json!({"count":count}),
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.get("/start").await.unwrap().assert_successful();
    app.get("/count")
        .await
        .unwrap()
        .assert_json_path("count", json!(1));
}

#[tokio::test]
async fn named_store_is_resolved_lazily_and_shared_by_http_consumers() {
    use openrust::workflow::{StoreManager, store};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let calls = Arc::new(AtomicUsize::new(0));
    let factory_calls = calls.clone();
    let mut app = TestApp::create(move |builder| {
        builder
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_services(move |services| {
                use openrust::config::workflow::{StoreConfig, Workflow};
                let mut config = Workflow {
                    default: "external".into(),
                    stores: Default::default(),
                };
                config.add_store(
                    "external",
                    StoreConfig::custom("mock").settings(factory_calls.clone()),
                );
                config.add_store(
                    "other",
                    StoreConfig::custom("mock").settings(String::from("secondary")),
                );
                config.add_store("missing", StoreConfig::custom("mock"));
                services.workflow().configure(config);
                services.workflow().extend("MOCK", move |_, definition| {
                    let calls = factory_calls.clone();
                    async move {
                        if definition.name() == "other" {
                            assert_eq!(definition.settings::<String>()?, "secondary");
                            assert!(definition.settings::<Arc<AtomicUsize>>().is_err());
                            return Ok(MemoryStore::default());
                        }
                        if definition.name() == "missing" {
                            definition.settings::<String>()?;
                            panic!("未配置参数的存储不应借用其他实例的参数");
                        }
                        assert_eq!(definition.name(), "external");
                        assert!(definition.settings::<String>().is_err());
                        assert!(Arc::ptr_eq(
                            definition.settings::<Arc<AtomicUsize>>()?,
                            &calls
                        ));
                        tokio::task::yield_now().await;
                        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            return Err(openrust::fail("测试工厂暂不可用"));
                        }
                        Ok(MemoryStore::default())
                    }
                });
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/start-named", || async {
                    store()
                        .await?
                        .create(run(RunId::generate(), Timestamp::now()))
                        .await?;
                    Ok::<_, openrust::Error>("created")
                })?;
                Route::get("/count-named", |manager: Inject<StoreManager>| async move {
                    let count = manager
                        .store(None)
                        .await?
                        .list(Filter::new(100))
                        .await?
                        .len();
                    let other = manager
                        .store(Some("other"))
                        .await?
                        .list(Filter::new(100))
                        .await?
                        .len();
                    Ok::<_, openrust::Error>(openrust::http::Response::json(
                        openrust::http::StatusCode::OK,
                        json!({"count":count,"other":other}),
                    )?)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let manager = app.app().make::<StoreManager>().await.unwrap();
    assert!(manager.store(Some("missing")).await.is_err());
    let snapshot = serde_json::to_value(app.app().config().unwrap().all()).unwrap();
    assert!(
        snapshot["workflow"]["stores"]["other"]
            .get("settings")
            .is_none()
    );
    assert!(manager.store(None).await.is_err());
    let (default, named) = tokio::join!(manager.store(None), manager.store(Some("external")));
    assert!(Arc::ptr_eq(&default.unwrap(), &named.unwrap()));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    app.get("/start-named").await.unwrap().assert_successful();
    app.get("/count-named")
        .await
        .unwrap()
        .assert_json_path("count", json!(1))
        .assert_json_path("other", json!(0));
    let listed = app.artisan(["workflow:list", "--json"]).await;
    listed.assert_successful();
    let rows: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["workflow"], "sample");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn standalone_workflow_managers_isolate_runtime_settings_and_store_instances()
-> openrust::Result<()> {
    use openrust::{
        config::workflow::{StoreConfig, Workflow},
        container::Container,
        workflow::{Drivers, Manager},
    };
    use std::sync::Arc;

    let manager = |tag: &'static str| {
        let mut config = Workflow {
            default: "named".into(),
            stores: Default::default(),
        };
        config.add_store(
            "named",
            StoreConfig::custom("MiXeD").settings(tag.to_owned()),
        );
        let error = Drivers::default().register(&config).unwrap_err();
        assert!(error.contains("MiXeD"));
        let mut drivers = Drivers::default();
        drivers.extend("mixed", |_, _| async {
            Err::<MemoryStore, _>(openrust::fail("工厂应已覆盖"))
        });
        drivers.extend("MIXED", move |_, definition| async move {
            assert_eq!(definition.settings::<String>()?, tag);
            let store = MemoryStore::default();
            let mut first = run(RunId::generate(), Timestamp::now());
            first.attributes.insert("owner".into(), tag.into());
            store.create(first).await?;
            Ok(store)
        });
        Manager::new(
            &config,
            drivers.register(&config).unwrap(),
            Arc::new(Container::default()),
        )
    };
    let first = manager("first");
    let second = manager("second");
    let store = first.store()?;
    assert!(Arc::ptr_eq(&store, &first.store()?));
    let other = second.store()?;
    assert!(!Arc::ptr_eq(&store, &other));
    for (store, owner) in [(store, "first"), (other, "second")] {
        let runs = store.list(Filter::new(2)).await?;
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].attributes["owner"], owner);
    }
    Ok(())
}
