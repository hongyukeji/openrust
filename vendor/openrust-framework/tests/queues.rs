use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    bus::Bus,
    contracts::{
        container::Container as _,
        foundation::Application as _,
        http::Kernel as _,
        queue::{Job, JobHandler, Queue as QueueContract},
    },
    database::{Connection, DatabaseManager},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    queue::{
        Delay, DispatchOptions, DispatchResult, JobContext, JobOptions, Payload, QueueError,
        QueueFuture, QueueManager, QueueResult,
    },
    routing::{Router, RoutingError},
    support::facades::{App, Artisan, Facade as _, Queue},
    time::{Timestamp, ToSpan},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

const JOB: &str = "emails.send";

#[derive(Default)]
struct Handler(Mutex<Vec<(String, u32, u64)>>);

impl JobHandler for Handler {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let value = payload.data()["user_id"]
                .as_u64()
                .ok_or(QueueError::InvalidPayload)?;
            assert_eq!(payload.version(), 1);
            if let Some(transaction) = context.transaction() {
                assert_eq!(transaction.transaction_level(), 1);
                transaction
                    .scalar("select 1", &[])
                    .await
                    .map_err(|source| QueueError::Execution {
                        source: std::sync::Arc::new(source),
                    })?;
            }
            self.0
                .lock()
                .unwrap()
                .push((context.queue().into(), context.attempts(), value));
            if matches!(value, 42 | 44) && context.attempts() == 1 {
                context.release(5.minutes());
            }
            if value == 43 {
                assert_eq!(payload.options().timeout, Some(Duration::from_secs(3)));
                return Err(QueueError::execution(std::io::Error::other(
                    "fixture retry",
                )));
            }
            Ok(())
        })
    }
}

fn payload() -> Payload {
    Payload::new(JOB, json!({"user_id":u64::MAX})).unwrap()
}

fn send(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let connection = request.route("driver").map(str::to_owned);
        let result = Queue::dispatch(
            payload(),
            DispatchOptions {
                connection,
                ..Default::default()
            },
            None,
        )
        .await?;
        Response::json(
            StatusCode::OK,
            json!(match result {
                DispatchResult::Completed => "sync".to_owned(),
                DispatchResult::Queued(id) => id,
                DispatchResult::Deferred => unreachable!(),
                DispatchResult::Duplicate => "duplicate".into(),
            }),
        )
    })
}

fn send_chain(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let kind = request.route("kind").unwrap();
        let chain = match kind {
            "relative" => Bus::chain([payload(), payload()]).delay(5.minutes()),
            "absolute" => Bus::chain([
                payload().delay(Timestamp::from_second(2_000_000_000).unwrap()),
                payload(),
            ])
            .delay(5.minutes()),
            "successor" => Bus::chain([payload().without_delay(), payload().delay(5.minutes())])
                .delay(5.minutes()),
            "released" => Bus::chain([Payload::new(JOB, json!({"user_id":42}))?, payload()]),
            "retried" => Bus::chain([
                Payload::new(JOB, json!({"user_id":43}))?.with_options(
                    JobOptions {
                        max_tries: Some(1),
                        ..Default::default()
                    }
                    .timeout(3.seconds())
                    .backoff([5.minutes(), 10.minutes()])
                    .retry_for(20.minutes()),
                ),
                payload(),
            ]),
            "expired" => Bus::chain([
                Payload::new(JOB, json!({"user_id":44}))?
                    .with_options(JobOptions::default().retry_for(1.minute())),
                payload(),
            ]),
            _ => return Ok(Response::empty(StatusCode::NOT_FOUND)),
        };
        let chain = match request.route("driver") {
            Some(driver) => chain.on_connection(driver),
            None => chain,
        };
        assert!(matches!(
            chain.on_queue(kind).dispatch().await?,
            DispatchResult::Queued(_)
        ));
        Response::json(StatusCode::OK, json!("queued"))
    })
}

fn send_batch(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let driver = request.route("driver").unwrap().to_owned();
        let jobs = [
            Payload::new(JOB, json!({"user_id":43}))?.with_options(
                JobOptions {
                    max_tries: Some(1),
                    ..Default::default()
                }
                .timeout(3.seconds())
                .backoff([5.minutes()])
                .retry_for(20.minutes()),
            ),
            Payload::new(JOB, json!({"user_id":44}))?
                .with_options(JobOptions::default().retry_for(1.minute())),
        ];
        let batch = Bus::batch(jobs)
            .on_connection(driver)
            .on_queue("retry-window-batch")
            .allow_failures()
            .dispatch()
            .await?;
        Response::json(StatusCode::OK, json!(batch.id))
    })
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.get("/queue/{driver}", send);
    router.get("/queue/chain/{kind}", send_chain);
    router.get("/queue/chain/{driver}/{kind}", send_chain);
    router.get("/queue/batch/{driver}/retry-window", send_batch);
    Ok(router)
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn start(app: Application) -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

async fn request(address: SocketAddr, driver: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!("GET /queue/{driver} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }).await.unwrap()
}

async fn application(
    db: Value,
    redis_port: Option<u16>,
    table: &str,
) -> (Application, Arc<QueueManager>, Connection, Arc<Handler>) {
    let mut app = Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
        })
        .with_route_files(Routing::new(routes))
        .create();
    app.boot().await.unwrap();
    let config = app.config().unwrap();
    config.set("database.default", json!("queue-test")).unwrap();
    config.set("database.connections.queue-test", db).unwrap();
    config.set("queue.default", json!("database")).unwrap();
    config
        .set(
            "queue.connections",
            json!({
                "database":{"driver":"database","table":table,"retry_after":5},
                "after":{"driver":"database","table":table,"retry_after":5,"after_commit":true},
                "redis":{"driver":"redis","retry_after":5},
                "blocking":{"driver":"redis","retry_after":5,"block_for":2},
                "sync":{"driver":"sync"},
            }),
        )
        .unwrap();
    if let Some(port) = redis_port {
        config
            .set(
                "database.redis",
                json!({
                    "options":{"prefix":format!("openrust-test:{table}:")},
                    "default":{"url":format!("redis://127.0.0.1:{port}/")}
                }),
            )
            .unwrap();
    }
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let queue = app.container().make::<QueueManager>().unwrap();
    let handler = Arc::new(Handler::default());
    queue.register(JOB, handler.clone()).unwrap();
    (app, queue, db, handler)
}

struct ExtensionQueue {
    name: String,
    inner: Arc<dyn QueueContract>,
}

impl QueueContract for ExtensionQueue {
    fn get_connection_name(&self) -> String {
        self.name.clone()
    }

    fn size<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>> {
        self.inner.size(queue)
    }

    fn push<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        if payload.name() == "test.extension.reject" {
            return Box::pin(async { Err(QueueError::InvalidPayload) });
        }
        self.inner.push(payload, queue)
    }

    fn later<'a>(
        &'a self,
        delay: Delay,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        self.inner.later(delay, payload, queue)
    }

    fn pop<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        self.inner.pop(queue)
    }
}

#[tokio::test]
async fn queue_driver_validation_follows_provider_registration_and_is_scoped_to_the_app() {
    use openrust::{
        foundation::BootstrapError,
        support::{ProviderResult, ServiceProvider},
    };
    struct Driver;
    impl ServiceProvider for Driver {
        fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                app.make::<QueueManager>()
                    .await?
                    .extend("custom", |container, name, _| {
                        let manager = container.make::<QueueManager>().map_err(QueueError::from)?;
                        Ok(Arc::new(ExtensionQueue {
                            name: name.into(),
                            inner: manager.connection(Some("sync"))?,
                        }))
                    });
                Ok(())
            })
        }
    }
    let root = tempfile::tempdir().unwrap();
    let configure = || {
        Application::configure_at(root.path().into()).with_config(|_, _| {
            Ok([(
                "queue".into(),
                json!({"default":"extension", "connections":{
                    "extension":{"driver":"custom"}, "sync":{"driver":"sync"}
                }}),
            )]
            .into())
        })
    };
    let mut registered = configure()
        .with_providers(vec![Box::new(Driver)])
        .try_create()
        .unwrap();
    registered.boot().await.unwrap();
    let manager = registered.make::<QueueManager>().await.unwrap();
    assert_eq!(
        manager.connection(None).unwrap().get_connection_name(),
        "extension"
    );
    let mut missing = configure().try_create().unwrap();
    assert!(
        matches!(missing.boot().await, Err(BootstrapError::Queue(reason))
        if reason.contains("extension") && reason.contains("custom"))
    );

    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let mut late = configure()
        .booted(move |container| async move {
            container.make::<QueueManager>().unwrap().extend(
                "custom",
                move |container, name, _| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    let manager = container.make::<QueueManager>().map_err(QueueError::from)?;
                    Ok(Arc::new(ExtensionQueue {
                        name: name.into(),
                        inner: manager.connection(Some("sync"))?,
                    }))
                },
            );
        })
        .try_create()
        .unwrap();
    late.boot().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let manager = late.make::<QueueManager>().await.unwrap();
    let handler = Arc::new(Handler::default());
    manager.register(JOB, handler.clone()).unwrap();
    let queue = manager.connection(None).unwrap();
    assert_eq!(queue.get_connection_name(), "extension");
    queue.push(&payload(), None).await.unwrap();
    assert_eq!(
        handler.0.lock().unwrap().as_slice(),
        &[("default".into(), 1, u64::MAX)]
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn queue_table_validation_follows_the_driver_selected_at_boot() {
    use openrust::{foundation::BootstrapError, testing::TestApp};

    let create = |custom| {
        TestApp::create(|builder| {
            let builder = builder
                .with_config(|_, _| {
                    Ok([
                        ("app".into(), json!({"locale":"en"})),
                        (
                            "queue".into(),
                            json!({"default":"exports","connections":{
                                "exports":{"driver":"database","table":"warehouse/exports"}
                            }}),
                        ),
                    ]
                    .into())
                })
                .with_route_files(Routing::default().api(|router: &mut Router| {
                    router.get("/queue-driver", || async {
                        let connection = Queue::connection(None)?;
                        Ok::<_, HttpError>(connection.get_connection_name())
                    });
                    Ok(())
                }));
            if custom {
                builder.booted(|container| async move {
                    container.make::<QueueManager>()?.extend(
                        "DaTaBaSe",
                        |container, name, settings| {
                            assert_eq!(settings["table"], "warehouse/exports");
                            let manager = container.make::<QueueManager>()?;
                            Ok(Arc::new(ExtensionQueue {
                                name: name.into(),
                                inner: manager.connection(Some("sync"))?,
                            }))
                        },
                    );
                    Ok(())
                })
            } else {
                builder
            }
        })
        .unwrap()
    };

    create(true)
        .get("/api/queue-driver")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("exports");
    let app = create(false);
    assert!(matches!(
        app.http_kernel().bootstrap().await,
        Err(BootstrapError::Queue(reason)) if reason.contains("queue.connections.exports.table")
    ));
}

fn register_extension(manager: &QueueManager) {
    manager.extend("custom", |container, name, settings| {
        let manager = container.make::<QueueManager>().map_err(QueueError::from)?;
        let inner = manager.connection(settings["delegate"].as_str())?;
        Ok(Arc::new(ExtensionQueue {
            name: name.into(),
            inner,
        }))
    });
}

#[tokio::test]
async fn custom_queue_connections_resolve_per_application_and_dispatch_over_http() {
    let root = tempfile::tempdir().unwrap();
    let database = root.path().join("queue.sqlite");
    let config = json!({"driver":"sqlite","database":database});
    let (app, manager, _, handler) = application(config.clone(), None, "jobs").await;
    let (other, other_manager, _, _) = application(config, None, "jobs").await;
    for app in [&app, &other] {
        app.config()
            .unwrap()
            .set(
                "queue.connections.extension",
                json!({"driver":"custom","delegate":"sync"}),
            )
            .unwrap();
    }
    for manager in [&manager, &other_manager] {
        assert!(matches!(
            manager.connection(Some("extension")),
            Err(QueueError::UnsupportedDriver(driver)) if driver == "custom"
        ));
    }
    register_extension(&manager);
    let first = manager.connection(Some("extension")).unwrap();
    // 驱动只提供总数，不能将未知的分项当成零。
    assert_eq!(first.size(None).await.unwrap(), 0);
    assert_eq!(manager.sizes("extension", "emails").await.unwrap(), None);
    manager.extend("custom", |_, _, _| Err(QueueError::InvalidConfiguration));
    assert!(Arc::ptr_eq(
        &first,
        &manager.connection(Some("extension")).unwrap()
    ));
    assert!(matches!(
        other_manager.connection(Some("extension")),
        Err(QueueError::UnsupportedDriver(_))
    ));
    let (address, server) = start(app).await;
    assert_eq!(request(address, "extension").await, "sync");
    assert_eq!(
        handler.0.lock().unwrap().as_slice(),
        &[("default".into(), 1, u64::MAX)]
    );
    server.abort();
}

async fn wait_for_job(queue: &dyn QueueContract, name: Option<&str>) -> Box<dyn Job> {
    timeout(Duration::from_secs(3), async {
        loop {
            if let Some(job) = queue.pop(name).await.unwrap() {
                break job;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("任务到期后应能领取")
}

async fn exercise_storage(
    manager: &QueueManager,
    connection: &str,
    first_id: &str,
    handler: &Handler,
) {
    let queue = manager.connection(Some(connection)).unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 1);
    let (one, two) = tokio::join!(queue.pop(None), queue.pop(None));
    let (one, two) = (one.unwrap(), two.unwrap());
    assert_ne!(one.is_some(), two.is_some());
    let mut first = one.or(two).unwrap();
    assert_eq!(first.get_job_id(), first_id);
    assert_eq!(first.attempts(), 1);
    let uuid = first.uuid().to_owned();
    // 为并发领取留足租约余量；过期句柄不能确认后续的保留。
    sleep(Duration::from_millis(5100)).await;
    let mut second = wait_for_job(queue.as_ref(), None).await;
    assert_eq!(second.uuid(), uuid);
    assert_eq!(second.attempts(), 2);
    assert!(matches!(
        first.delete().await,
        Err(QueueError::LostReservation)
    ));
    second.release(Duration::ZERO).await.unwrap();
    assert!(second.is_released());
    let mut third = queue.pop(None).await.unwrap().unwrap();
    assert_eq!(third.uuid(), uuid);
    assert_eq!(third.attempts(), 3);
    let mut context = JobContext::default();
    third.fire(&mut context).await.unwrap();
    third.delete().await.unwrap();
    assert!(third.is_deleted());
    assert_eq!(queue.size(None).await.unwrap(), 0);
    assert_eq!(
        handler.0.lock().unwrap().as_slice(),
        &[
            ("default".into(), 1, u64::MAX),
            ("default".into(), 3, u64::MAX)
        ]
    );

    queue
        .later(
            Delay::Until(std::time::SystemTime::now() + Duration::from_secs(2)),
            &payload(),
            Some("delayed"),
        )
        .await
        .unwrap();
    assert_eq!(queue.size(Some("delayed")).await.unwrap(), 1);
    assert!(queue.pop(Some("delayed")).await.unwrap().is_none());
    sleep(Duration::from_millis(3100)).await;
    let mut delayed = wait_for_job(queue.as_ref(), Some("delayed")).await;
    assert_eq!(delayed.get_queue(), "delayed");
    delayed.delete().await.unwrap();
}

async fn create_batch_table(app: &Application, db: &Connection, batch_table: &str) {
    app.config()
        .unwrap()
        .set("queue.batching.table", json!(batch_table))
        .unwrap();
    db.get_schema_builder()
        .create(batch_table, |table| {
            table.string("id", None).primary();
            table.string("name", None);
            table.integer("total_jobs");
            table.integer("pending_jobs");
            table.integer("failed_jobs");
            table.text("failed_job_ids");
            table.text("options").nullable();
            table.integer("cancelled_at").nullable();
            table.integer("created_at");
            table.integer("finished_at").nullable();
        })
        .await
        .unwrap();
}

async fn create_queue_table(db: &Connection, table: &str) {
    db.get_schema_builder()
        .create(table, |table| {
            table.id();
            table.string("queue", 255);
            table.index(&["queue", "id"], None);
            table.long_text("payload");
            table.unsigned_integer("attempts");
            table.unsigned_big_integer("reserved_at").nullable();
            table.unsigned_big_integer("available_at");
            table.unsigned_big_integer("created_at");
        })
        .await
        .unwrap();
}

#[derive(openrust::queue::Queueable)]
struct Deliver(u32);

#[openrust::queue::job(name = "test.extension.deliver")]
impl Deliver {
    async fn handle(self) -> openrust::Result<()> {
        Ok(())
    }
}

#[derive(openrust::queue::Queueable)]
struct Reject;

#[openrust::queue::job(name = "test.extension.reject")]
impl Reject {
    async fn handle(self) -> openrust::Result<()> {
        unreachable!("驱动拒绝的任务不能执行")
    }
}

#[tokio::test]
async fn custom_bulk_preserves_accepted_jobs_when_observers_fail() {
    use openrust::{
        contracts::events::{Dispatcher as _, Event, Listener},
        events::{
            Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult,
            ListenerResponse,
        },
        queue::{
            bulk,
            events::{JobQueued, JobQueueing},
        },
    };

    #[derive(Default)]
    struct Observer(Mutex<Vec<(String, Option<String>)>>);

    impl Listener for Observer {
        fn handle<'a>(
            &'a self,
            event: &'a dyn Event,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                if let Some(event) = event.downcast_ref::<JobQueueing>() {
                    assert_eq!(event.connection_name, "extension");
                    self.0.lock().unwrap().push((event.job.uuid().into(), None));
                    if event.queue == "pre-error" {
                        return Err(EventError::InvalidPayload);
                    }
                } else {
                    let event = event.downcast_ref::<JobQueued>().unwrap();
                    assert_eq!(event.connection_name, "database");
                    self.0
                        .lock()
                        .unwrap()
                        .push((event.job.uuid().into(), Some(event.id.clone())));
                    if event.queue == "post-error" {
                        return Err(EventError::InvalidPayload);
                    }
                }
                Ok(None)
            })
        }
    }

    let config = match std::env::var("TEST_BULK_DATABASE_URL") {
        Ok(url) => json!({"url":url}),
        Err(_) => json!({"driver":"sqlite","database":":memory:"}),
    };
    let table = format!("queue_bulk_{:016x}", fastrand::u64(..));
    let (app, manager, db, _) = application(config, None, &table).await;
    create_queue_table(&db, &table).await;
    let config = app.config().unwrap();
    config
        .set(
            "queue.connections.extension",
            json!({"driver":"custom","delegate":"database"}),
        )
        .unwrap();
    config
        .set(
            "queue.connections.backup",
            json!({"driver":"failover","connections":["database","after"]}),
        )
        .unwrap();
    register_extension(&manager);
    let observer = Arc::new(Observer::default());
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    for name in [JobQueueing::NAME, JobQueued::NAME] {
        dispatcher
            .listen(name, observer.clone(), Delivery::Sync)
            .unwrap();
    }
    app.scope(async {
        let queue = manager.connection(Some("extension")).unwrap();
        let send = |name| {
            bulk([Deliver(1), Deliver(2)])
                .on_connection("extension")
                .on_queue(name)
        };
        assert!(send("pre-error").await.is_err());
        assert_eq!(queue.size(Some("pre-error")).await.unwrap(), 0);
        let events = std::mem::take(&mut *observer.0.lock().unwrap());
        assert!(matches!(events.as_slice(), [(_, None)]));

        assert!(
            bulk((Deliver(1), Reject, Deliver(3)))
                .on_connection("extension")
                .on_queue("partial")
                .await
                .is_err()
        );
        let events = std::mem::take(&mut *observer.0.lock().unwrap());
        let [(first, None), (_, None), (_, None), (confirmed, Some(id))] = events.as_slice() else {
            panic!("部分写入事件异常 {events:?}");
        };
        assert_eq!(first, confirmed);
        let mut job = queue.pop(Some("partial")).await.unwrap().unwrap();
        assert_eq!(job.get_job_id(), id);
        assert_eq!(job.uuid(), first);
        job.delete().await.unwrap();
        assert_eq!(queue.size(Some("partial")).await.unwrap(), 0);

        let ids = send("post-error").await.unwrap();
        assert_eq!(ids.len(), 2);
        let events = std::mem::take(&mut *observer.0.lock().unwrap());
        assert_eq!(events.len(), 4);
        for (index, id) in ids.iter().enumerate() {
            let mut job = queue.pop(Some("post-error")).await.unwrap().unwrap();
            assert_eq!(job.uuid(), id.to_string());
            assert_eq!(events[index], (id.to_string(), None));
            assert_eq!(
                events[index + 2],
                (id.to_string(), Some(job.get_job_id().into()))
            );
            job.delete().await.unwrap();
        }
        // 监听器报错不能将同一个任务再发送到备用连接。
        let backup = manager.connection(Some("backup")).unwrap();
        let id = backup
            .push(&payload(), Some("post-error"))
            .await
            .unwrap()
            .unwrap();
        let mut job = queue.pop(Some("post-error")).await.unwrap().unwrap();
        assert_eq!(job.get_job_id(), id);
        job.delete().await.unwrap();
        assert_eq!(queue.size(Some("post-error")).await.unwrap(), 0);

        // 监听器观察的是写入，事务仍由调用方决定是否提交。
        let mut transaction = db.begin_transaction().await.unwrap();
        let delayed = backup
            .push_in_transaction(
                &payload(),
                Some("post-error"),
                Some(Delay::For(Duration::from_secs(60))),
                &mut transaction,
            )
            .await
            .unwrap()
            .unwrap();
        transaction.roll_back(None).await.unwrap();
        assert_eq!(queue.size(Some("post-error")).await.unwrap(), 0);
        let events = observer.0.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].1.as_deref(), Some(id.as_str()));
        assert_eq!(events[1].1.as_deref(), Some(delayed.as_str()));
    })
    .await;
    db.get_schema_builder()
        .drop_if_exists(&table)
        .await
        .unwrap();
}

async fn verify_database(db_config: Value) {
    let table = format!("queue_test_{:016x}", fastrand::u64(..));
    let (app, manager, db, handler) = application(db_config, None, &table).await;
    let failed_table = format!("{table}_failed");
    let batch_table = format!("{table}_batches");
    create_batch_table(&app, &db, &batch_table).await;
    app.config()
        .unwrap()
        .set(
            "queue.failed",
            json!({"driver":"database-uuids", "table":failed_table}),
        )
        .unwrap();
    db.get_schema_builder()
        .create(&failed_table, |table| {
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
    create_queue_table(&db, &table).await;
    app.scope(async {
        use openrust::time::{Timestamp, ToSpan};
        let deadline = Timestamp::from_second(Timestamp::now().as_second() + 600).unwrap();
        for (name, options) in [
            ("relative", DispatchOptions::default().delay(5.minutes())),
            ("absolute", DispatchOptions::default().delay(deadline)),
            (
                "zoned",
                DispatchOptions::default()
                    .delay(deadline.to_zoned(openrust::time::tz::TimeZone::UTC)),
            ),
        ] {
            let result = manager
                .dispatch(
                    payload(),
                    DispatchOptions {
                        queue: Some(name.into()),
                        ..options
                    },
                    None,
                )
                .await
                .unwrap();
            assert!(matches!(result, DispatchResult::Queued(_)));
            assert!(
                manager
                    .connection(None)
                    .unwrap()
                    .pop(Some(name))
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        let rows = db
            .table(&table)
            .order_by_column("queue", "asc")
            .select(["queue", "available_at", "created_at"])
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), 3);
        for row in rows {
            let name = row.get("queue").unwrap();
            let seconds = |column| match row.get(column).unwrap() {
                openrust::database::Value::Integer(value) => *value,
                openrust::database::Value::Unsigned(value) => i64::try_from(*value).unwrap(),
                value => panic!("unexpected queue timestamp: {value:?}"),
            };
            let available = seconds("available_at");
            let created = seconds("created_at");
            if name == &openrust::database::Value::from("relative") {
                assert_eq!(available - created, 300);
            } else {
                assert_eq!(available, deadline.as_second());
            }
        }
        db.table(&table).delete().await.unwrap();
    })
    .await;
    App::set_facade_application(Some(&app), async {
        let mut transaction = db.begin_transaction().await.unwrap();
        let result = Bus::chain([payload().before_commit(), payload()])
            .on_connection("after")
            .after_commit()
            .dispatch_in_transaction(&mut transaction)
            .await
            .unwrap();
        assert!(matches!(result, DispatchResult::Queued(_)));
        assert_eq!(
            transaction.table(&table).count_column("*").await.unwrap(),
            1
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            manager.connection(None).unwrap().size(None).await.unwrap(),
            0
        );

        let mut transaction = db.begin_transaction().await.unwrap();
        let result = Bus::chain([payload(), payload()])
            .after_commit()
            .dispatch_in_transaction(&mut transaction)
            .await
            .unwrap();
        assert_eq!(result, DispatchResult::Deferred);
        assert_eq!(
            transaction.table(&table).count_column("*").await.unwrap(),
            0
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            manager.connection(None).unwrap().size(None).await.unwrap(),
            0
        );
    })
    .await;
    let worker_app = app
        .scope(async { App::get_facade_application().unwrap().unwrap() })
        .await;
    let (address, server) = start(app).await;
    assert_eq!(request(address, "sync").await, "sync");
    let id = request(address, "database").await;
    exercise_storage(&manager, "database", &id, &handler).await;
    let queue = manager.connection(None).unwrap();
    let mut transaction = db.begin_transaction().await.unwrap();
    let inserted = manager
        .dispatch(
            payload(),
            DispatchOptions::default(),
            Some(&mut transaction),
        )
        .await
        .unwrap();
    assert!(matches!(inserted, DispatchResult::Queued(_)));
    assert_eq!(
        transaction.table(&table).count_column("*").await.unwrap(),
        1
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 0);

    let deferred = || DispatchOptions {
        connection: Some("after".into()),
        ..Default::default()
    };
    let mut transaction = db.begin_transaction().await.unwrap();
    let inserted = manager
        .dispatch(
            payload().after_commit(),
            deferred().before_commit(),
            Some(&mut transaction),
        )
        .await
        .unwrap();
    assert!(matches!(inserted, DispatchResult::Queued(_)));
    assert_eq!(
        transaction.table(&table).count_column("*").await.unwrap(),
        1
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 0);
    let mut transaction = db.begin_transaction().await.unwrap();
    assert_eq!(
        manager
            .dispatch(payload(), deferred(), Some(&mut transaction))
            .await
            .unwrap(),
        DispatchResult::Deferred
    );
    transaction.begin_transaction().await.unwrap();
    manager
        .dispatch(payload(), deferred(), Some(&mut transaction))
        .await
        .unwrap();
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        transaction.table(&table).count_column("*").await.unwrap(),
        0
    );
    transaction.commit().await.unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 1);
    queue
        .pop(None)
        .await
        .unwrap()
        .unwrap()
        .delete()
        .await
        .unwrap();

    let mut transaction = db.begin_transaction().await.unwrap();
    manager
        .dispatch(
            payload(),
            DispatchOptions {
                connection: Some("sync".into()),
                after_commit: Some(true),
                ..Default::default()
            },
            Some(&mut transaction),
        )
        .await
        .unwrap();
    transaction.roll_back(None).await.unwrap();
    assert_eq!(handler.0.lock().unwrap().len(), 2);
    let mut transaction = db.begin_transaction().await.unwrap();
    let result = manager
        .dispatch(
            payload(),
            DispatchOptions {
                connection: Some("sync".into()),
                ..Default::default()
            },
            Some(&mut transaction),
        )
        .await
        .unwrap();
    assert_eq!(result, DispatchResult::Completed);
    transaction.roll_back(None).await.unwrap();
    assert_eq!(handler.0.lock().unwrap().len(), 3);
    let unknown = manager
        .dispatch(
            Payload::new("missing", ()).unwrap(),
            DispatchOptions {
                connection: Some("sync".into()),
                ..Default::default()
            },
            None,
        )
        .await;
    assert!(matches!(unknown, Err(QueueError::UnknownJob(_))));

    for kind in [
        "relative",
        "absolute",
        "successor",
        "released",
        "retried",
        "expired",
    ] {
        assert_eq!(request(address, &format!("chain/{kind}")).await, "queued");
    }
    worker_app
        .scope(async {
            for kind in ["successor", "released", "retried", "expired"] {
                let (status, _) = Artisan::call_captured(
                    "queue:work",
                    &[
                        "database".into(),
                        format!("--queue={kind}").into(),
                        "--once".into(),
                    ],
                )
                .await
                .unwrap();
                assert_eq!(status, 0);
            }
        })
        .await;
    assert_eq!(handler.0.lock().unwrap().len(), 7);
    assert_eq!(
        &handler.0.lock().unwrap()[4..],
        &[
            ("released".into(), 1, 42),
            ("retried".into(), 1, 43),
            ("expired".into(), 1, 44)
        ]
    );
    let rows = db
        .table(&table)
        .order_by_column("queue", "asc")
        .select(["queue", "available_at", "created_at", "attempts"])
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 5);
    for (row, kind) in
        rows.into_iter()
            .zip(["absolute", "relative", "released", "retried", "successor"])
    {
        assert_eq!(row.get("queue").unwrap(), &kind.into());
        let seconds = |column| match row.get(column).unwrap() {
            openrust::database::Value::Integer(value) => *value,
            openrust::database::Value::Unsigned(value) => i64::try_from(*value).unwrap(),
            value => panic!("unexpected queue timestamp: {value:?}"),
        };
        if kind == "absolute" {
            assert_eq!(seconds("available_at"), 2_000_000_000);
        } else {
            assert_eq!(seconds("available_at") - seconds("created_at"), 300);
        }
        assert_eq!(
            seconds("attempts"),
            if matches!(kind, "released" | "retried") {
                1
            } else {
                0
            }
        );
        assert!(queue.pop(Some(kind)).await.unwrap().is_none());
    }
    let failures = worker_app
        .container()
        .get::<dyn openrust::queue::failed::FailedJobProviderInterface>("queue.failer")
        .unwrap();
    let failed = failures.all().await.unwrap();
    assert_eq!(failed.len(), 1);
    let failed = &failed[0];
    assert_eq!(failed.queue, "expired");
    let original = serde_json::to_value(&failed.payload).unwrap()["dispatched_at"].clone();
    assert!(!original.is_null());
    sleep(Duration::from_millis(20)).await;
    worker_app
        .scope(async {
            let (status, _) = Artisan::call_captured("queue:retry", &[failed.id.clone().into()])
                .await
                .unwrap();
            assert_eq!(status, 0);
        })
        .await;
    assert!(failures.all().await.unwrap().is_empty());
    let mut retried = queue.pop(Some("expired")).await.unwrap().unwrap();
    assert_eq!(retried.attempts(), 1);
    assert_eq!(
        retried.payload().options().retry_for,
        Some(Duration::from_secs(60))
    );
    let renewed = serde_json::to_value(retried.payload()).unwrap()["dispatched_at"].clone();
    assert!(!renewed.is_null());
    assert_ne!(renewed, original);
    retried.delete().await.unwrap();
    verify_relative_retry_batch(&worker_app, address, queue.as_ref(), "database").await;
    assert_eq!(failures.all().await.unwrap().len(), 1);
    if db.get_driver_name() == "pgsql" {
        let mut first_id = None;
        for user_id in [101, 102] {
            let DispatchResult::Queued(id) = manager
                .dispatch(
                    Payload::new(JOB, json!({"user_id": user_id})).unwrap(),
                    DispatchOptions {
                        queue: Some("locked-head".into()),
                        ..Default::default()
                    },
                    None,
                )
                .await
                .unwrap()
            else {
                panic!("预期数据库队列返回任务 ID");
            };
            first_id.get_or_insert(id.parse::<i64>().unwrap());
        }
        let mut lock = db.begin_transaction().await.unwrap();
        assert_eq!(
            lock.scalar(
                &format!("select id from {table} where id = ? for update"),
                &[first_id.unwrap().into()],
            )
            .await
            .unwrap(),
            first_id.unwrap().into()
        );

        let run_worker = || {
            worker_app.scope(async {
                let (status, _) = Artisan::call_captured(
                    "queue:work",
                    &[
                        "database".into(),
                        "--queue=locked-head".into(),
                        "--once".into(),
                    ],
                )
                .await
                .unwrap();
                assert_eq!(status, 0);
            })
        };
        timeout(Duration::from_secs(5), run_worker()).await.unwrap();
        assert_eq!(
            handler.0.lock().unwrap().last().unwrap(),
            &("locked-head".into(), 1, 102)
        );
        lock.roll_back(None).await.unwrap();
        timeout(Duration::from_secs(5), run_worker()).await.unwrap();
        assert_eq!(
            handler.0.lock().unwrap().last().unwrap(),
            &("locked-head".into(), 1, 101)
        );
        assert_eq!(queue.size(Some("locked-head")).await.unwrap(), 0);
    }
    server.abort();
    db.get_schema_builder()
        .drop_if_exists(&batch_table)
        .await
        .unwrap();
    db.get_schema_builder()
        .drop_if_exists(&failed_table)
        .await
        .unwrap();
    db.get_schema_builder()
        .drop_if_exists(&table)
        .await
        .unwrap();
}

async fn verify_relative_retry_batch(
    worker_app: &Application,
    address: SocketAddr,
    queue: &dyn QueueContract,
    driver: &str,
) {
    let batch_id = request(address, &format!("batch/{driver}/retry-window")).await;
    worker_app
        .scope(async {
            for _ in 0..2 {
                let (status, _) = Artisan::call_captured(
                    "queue:work",
                    &[
                        driver.into(),
                        "--queue=retry-window-batch".into(),
                        "--once".into(),
                    ],
                )
                .await
                .unwrap();
                assert_eq!(status, 0);
            }
            let batch = Bus::find_batch(&batch_id).await.unwrap().unwrap();
            assert_eq!(batch.total_jobs, 2);
            assert_eq!(batch.pending_jobs, 2);
            assert_eq!(batch.failed_jobs, 1);
            assert!(!batch.cancelled());
        })
        .await;
    let metrics = queue.metrics(Some("retry-window-batch")).await.unwrap();
    assert_eq!(metrics.size, 1);
    assert_eq!(metrics.pending, Some(0));
    if driver == "sqs" {
        assert_eq!(metrics.reserved, Some(1));
    } else {
        assert_eq!(metrics.delayed, Some(1));
    }
}

#[tokio::test]
async fn database_queue_over_http_on_sqlite() {
    verify_database(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn database_queue_over_http_on_mysql() {
    let url = std::env::var("TEST_ELOQUENT_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_ELOQUENT_MYSQL").is_none());
    if let Some(url) = url {
        verify_database(json!({"url":url})).await;
    }
}

#[tokio::test]
async fn database_queue_over_http_on_postgres() {
    let url = std::env::var("TEST_QUEUE_POSTGRES_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_QUEUE_POSTGRES").is_none());
    if let Some(url) = url {
        verify_database(json!({"url":url})).await;
    }
}

#[tokio::test]
async fn database_queue_over_http_on_sql_server() {
    let url = std::env::var("TEST_SQL_SERVER_QUEUE_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_SQL_SERVER").is_none());
    if let Some(url) = url {
        verify_database(json!({"url":url})).await;
    }
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn redis_queue_over_http_and_blocking_reservation() {
    let port = std::env::var("TEST_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_QUEUE_REDIS").is_none());
    let Some(port) = port else { return };
    let table = format!("redis_test_{:016x}", fastrand::u64(..));
    let (app, manager, db, handler) = application(
        json!({"driver":"sqlite","database":":memory:"}),
        Some(port.parse().unwrap()),
        &table,
    )
    .await;
    create_batch_table(&app, &db, "job_batches").await;
    let worker_app = app
        .scope(async { App::get_facade_application().unwrap().unwrap() })
        .await;
    let (address, server) = start(app).await;
    assert_eq!(request(address, "sync").await, "sync");
    let id = request(address, "redis").await;
    exercise_storage(&manager, "redis", &id, &handler).await;

    let queue = manager.connection(Some("redis")).unwrap();
    let blocking = manager.connection(Some("blocking")).unwrap();
    let reserved = tokio::spawn(async move { blocking.pop(Some("notify")).await });
    sleep(Duration::from_millis(100)).await;
    queue.push(&payload(), Some("notify")).await.unwrap();
    let mut job = timeout(Duration::from_secs(3), reserved)
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .unwrap();
    job.delete().await.unwrap();

    let mut transaction = db.begin_transaction().await.unwrap();
    let options = DispatchOptions {
        connection: Some("redis".into()),
        after_commit: Some(true),
        ..Default::default()
    };
    assert_eq!(
        manager
            .dispatch(payload(), options, Some(&mut transaction))
            .await
            .unwrap(),
        DispatchResult::Deferred
    );
    assert_eq!(queue.size(None).await.unwrap(), 0);
    transaction.commit().await.unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 1);
    queue
        .pop(None)
        .await
        .unwrap()
        .unwrap()
        .delete()
        .await
        .unwrap();

    verify_relative_retry_window(&worker_app, address, queue.as_ref(), "redis").await;
    verify_relative_retry_batch(&worker_app, address, queue.as_ref(), "redis").await;
    server.abort();
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn redis_queue_rounds_absolute_enqueue_and_chain_deadlines_up() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let port = std::env::var("TEST_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_QUEUE_REDIS").is_none());
    let Some(port) = port else { return };
    let table = format!("redis_test_{:016x}", fastrand::u64(..));
    let (_app, manager, _, _) = application(
        json!({"driver":"sqlite","database":":memory:"}),
        Some(port.parse().unwrap()),
        &table,
    )
    .await;
    let queue = manager.connection(Some("redis")).unwrap();
    let mut redis = redis::Client::open(format!("redis://127.0.0.1:{port}/"))
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    // Windows 的 SystemTime 以 100 纳秒为单位，1 纳秒会在交给队列前被截断。
    let nanos = if cfg!(windows) { 100 } else { 1 };
    let deadline = UNIX_EPOCH + Duration::new(seconds, nanos);
    assert_eq!(
        deadline.duration_since(UNIX_EPOCH).unwrap().subsec_nanos(),
        nanos
    );
    let delay = Delay::Until(deadline);
    queue
        .later(delay, &payload(), Some("initial"))
        .await
        .unwrap();
    queue.push(&payload(), Some("chain")).await.unwrap();
    let mut head = queue.pop_now(Some("chain")).await.unwrap().unwrap();
    head.advance_chain_to(&payload(), Some("chain"), Some(delay))
        .await
        .unwrap();

    for name in ["initial", "chain"] {
        let expected = seconds * 1000 + 1;
        let key = format!("openrust-test:{table}:queues:{name}:delayed");
        let scores: Vec<(String, u64)> = redis::cmd("ZRANGE")
            .arg(&key)
            .arg(0)
            .arg(-1)
            .arg("WITHSCORES")
            .query_async(&mut redis)
            .await
            .unwrap();
        assert_eq!(scores.len(), 1);
        assert_eq!(scores[0].1, expected);
        assert!(queue.pop_now(Some(name)).await.unwrap().is_none());
        assert_eq!(queue.clearable().unwrap().clear(name).await.unwrap(), 1);
    }
}

#[tokio::test]
async fn beanstalkd_relative_retry_window_over_http() {
    let port = std::env::var("TEST_BEANSTALKD_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_QUEUE_BEANSTALKD").is_none());
    let Some(port) = port else { return };
    let (app, manager, db, _) = application(
        json!({"driver":"sqlite","database":":memory:"}),
        None,
        "unused_jobs",
    )
    .await;
    create_batch_table(&app, &db, "job_batches").await;
    app.config()
        .unwrap()
        .set(
            "queue.connections.beanstalkd",
            json!({
                "driver":"beanstalkd", "host":"127.0.0.1", "port":port.parse::<u16>().unwrap(),
                "retry_after":30, "block_for":1
            }),
        )
        .unwrap();
    let queue = manager.connection(Some("beanstalkd")).unwrap();
    let worker_app = app
        .scope(async { App::get_facade_application().unwrap().unwrap() })
        .await;
    let (address, server) = start(app).await;
    verify_relative_retry_window(&worker_app, address, queue.as_ref(), "beanstalkd").await;
    verify_relative_retry_batch(&worker_app, address, queue.as_ref(), "beanstalkd").await;
    server.abort();
}

#[tokio::test]
#[cfg(feature = "sqs")]
async fn sqs_relative_retry_window_over_http() {
    let endpoint = std::env::var("TEST_RETRY_SQS_ENDPOINT").ok();
    assert!(endpoint.is_some() || std::env::var_os("REQUIRE_QUEUE_RETRY_SQS").is_none());
    let Some(endpoint) = endpoint else { return };
    let (app, manager, db, _) = application(
        json!({"driver":"sqlite","database":":memory:"}),
        None,
        "unused_jobs",
    )
    .await;
    create_batch_table(&app, &db, "job_batches").await;
    app.config()
        .unwrap()
        .set(
            "queue.connections.sqs",
            json!({
                "driver":"sqs", "endpoint":endpoint, "prefix":format!("{endpoint}/000000000000"),
                "region":"us-east-1", "key":"local", "secret":"local", "queue":"default"
            }),
        )
        .unwrap();
    let queue = manager.connection(Some("sqs")).unwrap();
    let worker_app = app
        .scope(async { App::get_facade_application().unwrap().unwrap() })
        .await;
    let (address, server) = start(app).await;
    verify_relative_retry_window(&worker_app, address, queue.as_ref(), "sqs").await;
    verify_relative_retry_batch(&worker_app, address, queue.as_ref(), "sqs").await;
    server.abort();
}

async fn verify_relative_retry_window(
    worker_app: &Application,
    address: SocketAddr,
    queue: &dyn QueueContract,
    driver: &str,
) {
    for kind in ["retried", "expired"] {
        assert_eq!(
            request(address, &format!("chain/{driver}/{kind}")).await,
            "queued"
        );
    }
    worker_app
        .scope(async {
            for kind in ["retried", "expired"] {
                let (status, _) = Artisan::call_captured(
                    "queue:work",
                    &[
                        driver.into(),
                        format!("--queue={kind}").into(),
                        "--once".into(),
                    ],
                )
                .await
                .unwrap();
                assert_eq!(status, 0);
            }
        })
        .await;
    let metrics = queue.metrics(Some("retried")).await.unwrap();
    assert_eq!(metrics.size, 1);
    assert_eq!(metrics.pending, Some(0));
    if driver == "sqs" {
        assert_eq!(metrics.reserved, Some(1));
    } else {
        assert_eq!(metrics.delayed, Some(1));
    }
    assert_eq!(queue.size(Some("expired")).await.unwrap(), 0);

    let payload = payload().with_options(JobOptions::default().retry_for(20.minutes()));
    queue.push(&payload, Some("redelivery")).await.unwrap();
    let mut first = queue.pop(Some("redelivery")).await.unwrap().unwrap();
    let dispatched_at = serde_json::to_value(first.payload()).unwrap()["dispatched_at"].clone();
    assert!(!dispatched_at.is_null());
    first.release(Duration::ZERO).await.unwrap();
    let mut second = queue.pop(Some("redelivery")).await.unwrap().unwrap();
    assert_eq!(second.attempts(), 2);
    assert_eq!(
        serde_json::to_value(second.payload()).unwrap()["dispatched_at"],
        dispatched_at
    );
    second.delete().await.unwrap();
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn redis_worker_returns_a_reservation_if_the_second_check_denies_it() {
    use openrust::{queue::console::WorkCommand, testing::TestApp};
    let port = std::env::var("TEST_REDIS_PORT").ok();
    assert!(port.is_some() || std::env::var_os("REQUIRE_QUEUE_REDIS").is_none());
    let Some(port) = port else { return };
    let mut app = TestApp::create(|builder| {
        builder.with_artisan_commands(|artisan| {
            artisan.add_command(Box::new(WorkCommand::new().with_reservation_guard(|| {
                Box::pin(async {
                    let queue = Queue::connection(Some("redis"))?;
                    // 实际 Redis 保留写入后才拒绝执行。
                    Ok(queue.reserved_size(None).await? == Some(0))
                })
            })))
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let config = app.app().config().unwrap();
    config
        .set(
            "database.redis",
            json!({
                "options":{"prefix":format!("guarded-pop-{:x}:", fastrand::u64(..))},
                "default":{"url":format!("redis://127.0.0.1:{port}/")}
            }),
        )
        .unwrap();
    config
        .set(
            "queue.connections",
            json!({
                "redis":{"driver":"redis","retry_after":30},
                "blocking":{"driver":"redis","retry_after":30,"block_for":2},
            }),
        )
        .unwrap();
    let manager = app.app().make::<QueueManager>().await.unwrap();
    let handler = Arc::new(Handler::default());
    manager.register(JOB, handler.clone()).unwrap();

    for driver in ["redis", "blocking"] {
        let queue = manager.connection(Some(driver)).unwrap();
        let id = queue.push(&payload(), None).await.unwrap().unwrap();
        let mut args = vec!["queue:work", driver, "--memory=0"];
        if driver == "blocking" {
            args.extend(["--max-time=1", "--sleep=0"]);
        } else {
            args.push("--once");
        }
        let result = app.artisan(args).await;
        result.assert_successful();
        assert!(handler.0.lock().unwrap().is_empty());
        timeout(Duration::from_secs(2), async {
            while queue.pending_size(None).await.unwrap() != Some(1) {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{driver}\n{}\n{}", result.stdout, result.stderr));
        assert_eq!(queue.reserved_size(None).await.unwrap(), Some(0));
        let mut job = queue.pop_now(None).await.unwrap().unwrap();
        assert_eq!(job.get_job_id(), id);
        assert_eq!(job.attempts(), 1);
        job.delete().await.unwrap();
    }
}
