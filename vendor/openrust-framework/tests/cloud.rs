use openrust::{
    contracts::{
        container::Container as _,
        foundation::Application as _,
        queue::{JobHandler, Queue as _},
    },
    foundation::cloud::{CloudError, CloudMacro},
    queue::{JobContext, Payload, QueueFuture, QueueManager, QueueResult},
    support::facades::{App, Cloud, Config, Facade},
    testing::TestApp,
};
use serde_json::{Value, json};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
async fn app(hosted: &str, config: Value) -> TestApp {
    app_with_environment(&format!("MANAGED_CLOUD={hosted}\n"), config).await
}
async fn app_with_environment(environment: &str, config: Value) -> TestApp {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|root, _| {
            Ok([
                ("app".into(), json!({"env":"testing"})),
                (
                    "queue".into(),
                    serde_json::from_slice(&fs::read(root.join("queue.json")).unwrap()).unwrap(),
                ),
            ]
            .into())
        })
    })
    .unwrap();
    fs::write(app.root().join(".env"), environment).unwrap();
    fs::write(app.root().join("queue.json"), config.to_string()).unwrap();
    app.boot().await.unwrap();
    app
}
fn config() -> Value {
    json!({"default":"cloud","connections":{"cloud":{"driver":"cloud","queues":{"default":{},"priority":{}},"connection":{"queue":"default","prefix":"https://sqs.test/account","suffix":"-env","region":"us-east-1","key":"test","secret":"test"}}},"failed":{"driver":"null"}})
}
#[tokio::test]
async fn manager_uses_the_startup_boolean_and_checks_queue_configuration_separately() {
    for (environment, hosted) in [
        ("MANAGED_CLOUD=1\n", true),
        ("MANAGED_CLOUD=true\n", true),
        ("MANAGED_CLOUD=on\n", true),
        ("MANAGED_CLOUD=YES\n", true),
        ("MANAGED_CLOUD=(true)\n", true),
        ("MANAGED_CLOUD=0\n", false),
        ("MANAGED_CLOUD=off\n", false),
        ("MANAGED_CLOUD=\n", false),
        ("", false),
    ] {
        let app = app_with_environment(environment, config()).await;
        App::set_facade_application(Some(app.app()), async {
            assert_eq!(Cloud::hosted().unwrap(), hosted, "{environment:?}");
            assert_eq!(
                app.app().config().unwrap().get("app.managed_cloud"),
                Some(hosted.into())
            );
            assert!(Cloud::uses_managed_queues().unwrap());
            if hosted {
                assert!(Cloud::is_managed_queue("default").unwrap());
                assert!(!Cloud::is_managed_queue("Default").unwrap());
                let queue = Cloud::queue().unwrap();
                assert!(Arc::ptr_eq(&queue, &Cloud::queue().unwrap()));
            } else {
                assert!(Cloud::queue().is_err());
            }
            Config::set("queue.connections.cloud.driver", "sqs".into()).unwrap();
            assert!(!Cloud::uses_managed_queues().unwrap());
            assert!(!Cloud::is_managed_queue("default").unwrap());
            assert!(matches!(Cloud::queue(), Err(CloudError::NotConfigured)));
        })
        .await;
    }
}
#[tokio::test]
async fn queue_metadata_normalization_and_owned_names_follow_original_connection() {
    let app = app("1", config()).await;
    App::set_facade_application(Some(app.app()), async {
        let queue = Cloud::queue().unwrap();
        assert_eq!(
            queue.get_queue(None).unwrap(),
            "https://sqs.test/account/default-env"
        );
        assert_eq!(queue.normalize_queue(None).unwrap(), "default");
        assert_eq!(
            queue.normalize_queue(Some("priority.fifo")).unwrap(),
            "priority.fifo"
        );
        let retained = queue.get_connection_name();
        queue.set_connection_name("renamed");
        assert_eq!(retained, "cloud");
        assert_eq!(queue.get_connection_name(), "renamed");
        assert_eq!(
            queue.get_queue(None).unwrap(),
            "https://sqs.test/account/default-env"
        );
        let mut changed = config()["connections"]["cloud"].clone();
        changed["connection"]["queue"] = "changed".into();
        changed["queues"] = json!(["one", "two"]);
        queue.set_config(changed).unwrap();
        assert_eq!(queue.default_queue(), "default");
        assert_eq!(queue.get_config()["queue"], "changed");
        assert_eq!(
            queue.get_queue(None).unwrap(),
            "https://sqs.test/account/default-env"
        );
        assert_eq!(
            queue.managed_queues().unwrap(),
            vec![json!("one"), json!("two")]
        );
        assert!(queue.set_config(json!({})).is_err());
    })
    .await;
}
#[tokio::test]
async fn macros_are_typed_reentrant_case_sensitive_and_application_owned() {
    let first = app("0", json!({})).await;
    let second = app("0", json!({})).await;
    App::set_facade_application(Some(first.app()), async {
        Cloud::r#macro("hosted", |cloud, (): ()| cloud.hosted()).unwrap();
        assert!(!Cloud::macro_call::<bool, _>("hosted", ()).unwrap());
        Cloud::r#macro("nested", |cloud, value: String| {
            cloud.r#macro("added", |_, (): ()| Ok(7usize));
            Ok(value)
        })
        .unwrap();
        assert_eq!(
            Cloud::macro_call::<String, _>("nested", "hello".to_owned()).unwrap(),
            "hello"
        );
        assert!(Cloud::has_macro("added").unwrap());
        assert!(!Cloud::has_macro("Added").unwrap());
        assert!(matches!(
            Cloud::macro_call::<String, _>("added", ()),
            Err(CloudError::MacroType { .. })
        ));
        assert!(matches!(
            Cloud::macro_call::<usize, _>("added", 1usize),
            Err(CloudError::MacroType { .. })
        ));
        Cloud::mixin([("added", CloudMacro::new(|_, (): ()| Ok(8usize)))], false).unwrap();
        assert_eq!(Cloud::macro_call::<usize, _>("added", ()).unwrap(), 7);
    })
    .await;
    App::set_facade_application(Some(second.app()), async {
        assert!(!Cloud::has_macro("added").unwrap());
    })
    .await;
    App::set_facade_application(Some(first.app()), async {
        Cloud::flush_macros().unwrap();
        assert!(!Cloud::has_macro("added").unwrap());
    })
    .await;
}
struct Handler(Arc<AtomicUsize>);
impl JobHandler for Handler {
    fn handle<'a>(
        &'a self,
        _context: &'a mut JobContext<'_>,
        _payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
}
#[cfg(unix)]
mod agent {
    use super::*;
    use std::sync::Mutex;
    use tokio::{
        io::{AsyncReadExt as _, AsyncWriteExt as _},
        net::UnixListener,
    };
    struct Server {
        path: std::path::PathBuf,
        calls: Arc<Mutex<Vec<(String, Value)>>>,
        task: tokio::task::JoinHandle<()>,
        _dir: tempfile::TempDir,
    }
    impl Drop for Server {
        fn drop(&mut self) {
            self.task.abort();
        }
    }
    fn server(responses: Vec<(u16, Value)>) -> Server {
        let root = std::env::var_os("CLOUD_SOCKET_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("TMPDIR").unwrap()));
        fs::create_dir_all(&root).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("c")
            .tempdir_in(root)
            .unwrap();
        let path = dir.path().join("s");
        let listener = UnixListener::bind(&path).unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let observed = calls.clone();
        let task = tokio::spawn(async move {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                while !data.ends_with(b"\r\n\r\n") {
                    data.push(stream.read_u8().await.unwrap());
                }
                let header = String::from_utf8(data).unwrap();
                let size = header
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                let mut data = vec![0; size];
                stream.read_exact(&mut data).await.unwrap();
                observed.lock().unwrap().push((
                    header.lines().next().unwrap().into(),
                    serde_json::from_slice(&data).unwrap_or(Value::Null),
                ));
                let body = if status == 204 {
                    String::new()
                } else {
                    body.to_string()
                };
                stream.write_all(format!("HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
        });
        Server {
            path,
            calls,
            task,
            _dir: dir,
        }
    }
    async fn managed(server: &Server) -> TestApp {
        let mut cfg = config();
        cfg["connections"]["cloud"]["agent"] = json!({"enabled":true,"socket":server.path});
        app("1", cfg).await
    }
    #[tokio::test]
    async fn real_artisan_worker_receives_and_reports_through_the_unix_agent() {
        let payload = Payload::new("cloud-marker", json!({"value":1})).unwrap();
        let server = server(vec![
            (
                200,
                json!({"messageId":"id","receiptHandle":17,"body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env","attributes":{"ApproximateReceiveCount":"2"}}),
            ),
            (200, json!({"ok":true})),
        ]);
        let mut app = managed(&server).await;
        let seen = Arc::new(AtomicUsize::new(0));
        app.app()
            .container()
            .make::<QueueManager>()
            .unwrap()
            .register("cloud-marker", Arc::new(Handler(seen.clone())))
            .unwrap();
        app.artisan([
            "queue:work",
            "cloud",
            "--once",
            "--sleep=0",
            "--tries=3",
            "--force",
        ])
        .await
        .assert_successful();
        assert_eq!(seen.load(Ordering::SeqCst), 1);
        let calls = server.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[0].0.starts_with("GET /next "));
        assert!(calls[1].0.starts_with("POST /result "));
        assert_eq!(calls[1].1, fixed()["processed"]["body"]);
    }

    #[tokio::test]
    async fn managed_worker_requeues_a_scheduled_job_before_confirming_agent_delivery() {
        let mut body = serde_json::to_value(Payload::new("cloud-marker", ()).unwrap()).unwrap();
        body["@available_at"] = json!(2_000_000_100u64);
        let server = server(vec![
            (
                200,
                json!({"messageId":"early", "receiptHandle":"receipt", "body":body.to_string()}),
            ),
            (200, json!({"ok":true})),
        ]);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let received = Arc::new(Mutex::new(Vec::new()));
        let route = axum::routing::post({
            let received = received.clone();
            move |headers: http::HeaderMap, body: axum::body::Bytes| {
                let received = received.clone();
                async move {
                    assert_eq!(headers["x-amz-target"], "AmazonSQS.SendMessage");
                    let request: Value = serde_json::from_slice(&body).unwrap();
                    received.lock().unwrap().push(request);
                    (
                        [("content-type", "application/x-amz-json-1.0")],
                        json!({"MessageId":"replacement"}).to_string(),
                    )
                }
            }
        });
        let sqs = tokio::spawn(async move {
            axum::serve(listener, axum::Router::new().route("/", route))
                .await
                .unwrap();
        });
        let mut cfg = config();
        cfg["connections"]["cloud"]["agent"] = json!({"enabled":true,"socket":server.path});
        cfg["connections"]["cloud"]["connection"]["endpoint"] = format!("http://{address}").into();
        let mut app = app("1", cfg).await;
        app.travel_to(
            openrust::support::DateFactory::default()
                .parse("2033-05-18T03:33:20.100Z", None)
                .unwrap(),
        );
        let seen = Arc::new(AtomicUsize::new(0));
        app.app()
            .container()
            .make::<QueueManager>()
            .unwrap()
            .register("cloud-marker", Arc::new(Handler(seen.clone())))
            .unwrap();
        app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
            .await
            .assert_successful();
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        assert_eq!(
            received.lock().unwrap().as_slice(),
            &[json!({
                "QueueUrl":"https://sqs.test/account/default-env",
                "MessageBody":body.to_string(),
                "DelaySeconds":100
            })]
        );
        let calls = server.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[1].1,
            json!({"messageId":"early", "receiptHandle":"receipt", "status":"processed"})
        );
        sqs.abort();
    }
    struct Releasing;
    impl JobHandler for Releasing {
        fn handle<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            _: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                context.release(std::time::Duration::from_secs(7));
                Ok(())
            })
        }
    }
    #[tokio::test]
    async fn result_server_errors_do_not_retry_or_release_an_already_processed_job() {
        for status in [400, 500] {
            let payload = Payload::new("cloud-marker", json!({})).unwrap();
            let server = server(vec![
                (
                    200,
                    json!({"messageId":"failed-result","receiptHandle":"receipt","body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env"}),
                ),
                (status, json!({"error":"rejected"})),
            ]);
            let mut app = managed(&server).await;
            let seen = Arc::new(AtomicUsize::new(0));
            app.app()
                .container()
                .make::<QueueManager>()
                .unwrap()
                .register("cloud-marker", Arc::new(Handler(seen.clone())))
                .unwrap();
            app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
                .await
                .assert_exit_code(1);
            assert_eq!(seen.load(Ordering::SeqCst), 1);
            let calls = server.calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!(
                calls[1].1,
                json!({"messageId":"failed-result","receiptHandle":"receipt","status":"processed"})
            );
        }
    }
    #[tokio::test]
    async fn explicit_release_reports_delay_and_the_original_receipt_without_sqs_visibility_calls()
    {
        let payload = Payload::new("release", json!({})).unwrap();
        let server = server(vec![
            (
                200,
                json!({"messageId":"id","receiptHandle":"receipt","body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env"}),
            ),
            (200, json!({})),
        ]);
        let mut app = managed(&server).await;
        app.app()
            .container()
            .make::<QueueManager>()
            .unwrap()
            .register("release", Arc::new(Releasing))
            .unwrap();
        app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
            .await
            .assert_successful();
        assert_eq!(
            server.calls.lock().unwrap()[1].1,
            fixed()["released"]["body"]
        );
    }
    #[tokio::test]
    async fn non_array_and_http_poll_failures_exit_through_real_worker() {
        for responses in [vec![(200, json!("bad"))], vec![(503, json!({})); 3]] {
            let expected = responses.len();
            let server = server(responses);
            let mut app = managed(&server).await;
            app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
                .await
                .assert_exit_code(1);
            assert_eq!(server.calls.lock().unwrap().len(), expected);
        }
    }
    struct DetailsHandler;
    impl JobHandler for DetailsHandler {
        fn handle<'a>(
            &'a self,
            _: &'a mut JobContext<'_>,
            _: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async {
                let details = Cloud::queue()
                    .unwrap()
                    .processing_job_details()
                    .unwrap()
                    .unwrap();
                assert_eq!(details.queue, "default");
                assert_eq!(details.attempts, 2);
                Ok(())
            })
        }
    }
    #[tokio::test]
    async fn real_worker_emits_started_and_processed_and_keeps_processing_details_inside_the_job_scope()
     {
        use tokio::io::AsyncBufReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let read = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut lines = tokio::io::BufReader::new(stream).lines();
            let mut events = Vec::new();
            for _ in 0..2 {
                events.push(
                    serde_json::from_str::<Value>(&lines.next_line().await.unwrap().unwrap())
                        .unwrap(),
                );
            }
            events
        });
        let payload = Payload::new("details", json!({})).unwrap();
        let server = server(vec![
            (
                200,
                json!({"messageId":"telemetry","receiptHandle":"receipt","body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env","attributes":{"ApproximateReceiveCount":"2"}}),
            ),
            (200, json!({})),
        ]);
        let mut cfg = config();
        cfg["connections"]["cloud"]["agent"] = json!({"enabled":true,"socket":server.path});
        let mut app = app_with_environment(
            &format!("MANAGED_CLOUD=1\nMANAGED_CLOUD_LOG_SOCKET=tcp://{address}\n"),
            cfg,
        )
        .await;
        app.app()
            .container()
            .make::<QueueManager>()
            .unwrap()
            .register("details", Arc::new(DetailsHandler))
            .unwrap();
        app.artisan([
            "queue:work",
            "cloud",
            "--max-jobs=1",
            "--force",
            "--sleep=0",
            "--tries=3",
        ])
        .await
        .assert_successful();
        let events = tokio::time::timeout(std::time::Duration::from_secs(3), read)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(events[0]["type"], "started");
        assert_eq!(events[1]["type"], "processed");
        for event in &events {
            assert_eq!(event["_cloud_event"], "queue");
            assert_eq!(event["queue"], "default");
            assert_eq!(event["timestamp"].as_str().unwrap().len(), 26);
        }
        assert!(events[1]["duration_ms"].as_i64().unwrap() >= 0);
    }
    struct OutcomeHandler(&'static str);
    impl JobHandler for OutcomeHandler {
        fn handle<'a>(
            &'a self,
            context: &'a mut JobContext<'_>,
            _: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                match self.0 {
                    "released" => {
                        context.release(std::time::Duration::from_secs(7));
                        Ok(())
                    }
                    "failed" => Err(openrust::queue::QueueError::Execution {
                        source: Arc::new(std::io::Error::other("界".repeat(1002))),
                    }),
                    _ => std::future::pending().await,
                }
            })
        }
    }
    #[tokio::test]
    async fn daemon_stop_reports_release_failure_and_retryable_timeout_without_settling_timeout() {
        use tokio::io::AsyncBufReadExt;
        for mode in ["released", "failed", "timeout"] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let read = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut lines = tokio::io::BufReader::new(stream).lines();
                let mut rows = Vec::new();
                for _ in 0..if mode == "failed" { 3 } else { 2 } {
                    rows.push(
                        serde_json::from_str::<Value>(&lines.next_line().await.unwrap().unwrap())
                            .unwrap(),
                    )
                }
                rows
            });
            let payload = Payload::new("outcome", json!({})).unwrap();
            let mut responses = vec![(
                200,
                json!({"messageId":mode,"receiptHandle":"receipt","body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env","attributes":{"ApproximateReceiveCount":"1"}}),
            )];
            if mode != "timeout" {
                responses.push((200, json!({})))
            }
            let server = server(responses);
            let mut cfg = config();
            cfg["connections"]["cloud"]["agent"] = json!({"enabled":true,"socket":server.path});
            let mut app = app_with_environment(
                &format!("MANAGED_CLOUD=1\nMANAGED_CLOUD_LOG_SOCKET=tcp://{address}\n"),
                cfg,
            )
            .await;
            app.app()
                .container()
                .make::<QueueManager>()
                .unwrap()
                .register("outcome", Arc::new(OutcomeHandler(mode)))
                .unwrap();
            let tries = if mode == "failed" {
                "--tries=1"
            } else {
                "--tries=3"
            };
            app.artisan([
                "queue:work",
                "cloud",
                "--max-jobs=1",
                "--force",
                "--sleep=0",
                "--timeout=1",
                tries,
            ])
            .await
            .assert_exit_code(if mode == "timeout" { 124 } else { 0 });
            let rows = tokio::time::timeout(std::time::Duration::from_secs(3), read)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(rows[0]["type"], "started");
            assert_eq!(
                rows.last().unwrap()["type"],
                if mode == "timeout" { "released" } else { mode }
            );
            if mode == "failed" {
                let failed = &rows[1];
                assert_eq!(failed["_cloud_event"], "failed_job");
                assert_eq!(
                    uuid::Uuid::parse_str(failed["id"].as_str().unwrap())
                        .unwrap()
                        .get_version_num(),
                    7
                );
                assert_eq!(failed["attempts"], 1);
                assert_eq!(failed["job_name"], "outcome");
                let preview = failed["exception_preview"].as_str().unwrap();
                let original = failed["exception"].as_str().unwrap();
                assert_eq!(preview.chars().count(), 1001);
                assert_eq!(preview, original.chars().take(1001).collect::<String>());
                assert_eq!(
                    serde_json::from_str::<Value>(failed["payload"].as_str().unwrap()).unwrap()["name"],
                    "outcome"
                );
            }
            assert_eq!(
                server.calls.lock().unwrap().len(),
                if mode == "timeout" { 1 } else { 2 }
            );
        }
    }
    struct ConcurrentDetails(Arc<tokio::sync::Barrier>);
    impl JobHandler for ConcurrentDetails {
        fn handle<'a>(
            &'a self,
            _: &'a mut JobContext<'_>,
            payload: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                self.0.wait().await;
                let details = Cloud::queue()
                    .unwrap()
                    .processing_job_details()
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    u64::from(details.attempts),
                    payload.data()["attempt"].as_u64().unwrap()
                );
                Ok(())
            })
        }
    }
    #[tokio::test]
    async fn two_real_workers_on_one_application_keep_their_processing_state_separate() {
        use openrust::support::facades::Artisan;
        let root = std::path::PathBuf::from(
            std::env::var_os("CLOUD_SOCKET_DIR")
                .or_else(|| std::env::var_os("TMPDIR"))
                .unwrap(),
        );
        fs::create_dir_all(&root).unwrap();
        let dir = tempfile::Builder::new()
            .prefix("c")
            .tempdir_in(root)
            .unwrap();
        let path = dir.path().join("s");
        let listener = UnixListener::bind(&path).unwrap();
        let task = tokio::spawn(async move {
            let mut attempt = 0;
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                while !bytes.ends_with(b"\r\n\r\n") {
                    bytes.push(stream.read_u8().await.unwrap())
                }
                let header = String::from_utf8(bytes).unwrap();
                let size = header
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                let mut bytes = vec![0; size];
                stream.read_exact(&mut bytes).await.unwrap();
                let response = if header.starts_with("GET ") {
                    attempt += 1;
                    let payload = Payload::new("concurrent", json!({"attempt":attempt})).unwrap();
                    json!({"messageId":format!("job-{attempt}"),"body":serde_json::to_string(&payload).unwrap(),"queueUrl":"https://sqs.test/account/default-env","attributes":{"ApproximateReceiveCount":attempt.to_string()}})
                } else {
                    json!({})
                };
                let body = response.to_string();
                stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
            }
        });
        let mut cfg = config();
        cfg["connections"]["cloud"]["agent"] = json!({"enabled":true,"socket":path});
        let app = app("1", cfg).await;
        app.app()
            .container()
            .make::<QueueManager>()
            .unwrap()
            .register(
                "concurrent",
                Arc::new(ConcurrentDetails(Arc::new(tokio::sync::Barrier::new(2)))),
            )
            .unwrap();
        App::set_facade_application(Some(app.app()), async {
            let args = ["cloud", "--max-jobs=1", "--force", "--sleep=0", "--tries=3"]
                .map(std::ffi::OsString::from);
            let run = async {
                let (first, second) = tokio::join!(
                    Artisan::call_silently("queue:work", &args),
                    Artisan::call_silently("queue:work", &args)
                );
                assert_eq!(first.unwrap(), 0);
                assert_eq!(second.unwrap(), 0);
            };
            tokio::time::timeout(std::time::Duration::from_secs(5), run)
                .await
                .unwrap();
            assert!(
                Cloud::queue()
                    .unwrap()
                    .processing_job_details()
                    .unwrap()
                    .is_none()
            );
        })
        .await;
        task.await.unwrap();
    }
    #[tokio::test]
    async fn empty_malformed_and_retry_statuses_have_the_pinned_polling_behavior() {
        for (responses, expected) in [
            (vec![(204, Value::Null)], 1),
            (vec![(200, json!({"messageId":""}))], 1),
            (vec![(200, json!([]))], 1),
            (
                vec![(500, json!({})), (503, json!({})), (204, Value::Null)],
                3,
            ),
        ] {
            let server = server(responses);
            let mut app = managed(&server).await;
            app.artisan([
                "queue:work",
                "cloud",
                "--once",
                "--sleep=0",
                "--tries=3",
                "--force",
            ])
            .await
            .assert_successful();
            assert_eq!(server.calls.lock().unwrap().len(), expected);
        }
    }
}

#[derive(openrust::queue::Queueable)]
struct OrderSubmitted;

#[openrust::queue::job(name = "test.orders.submitted")]
impl OrderSubmitted {
    async fn handle(self) -> openrust::Result<()> {
        panic!("派发到远程队列时不应在本进程执行任务")
    }
}

#[tokio::test]
async fn real_sqs_protocol_forwards_metrics_publish_reservation_and_settlement() {
    use axum::{body::Bytes, extract::State};
    use std::sync::Mutex;
    #[derive(Default)]
    struct StateData {
        calls: Vec<(String, Value)>,
        body: Option<String>,
    }
    async fn endpoint(
        State(state): State<Arc<Mutex<StateData>>>,
        headers: http::HeaderMap,
        body: Bytes,
    ) -> impl axum::response::IntoResponse {
        let action = headers
            .get("x-amz-target")
            .unwrap()
            .to_str()
            .unwrap()
            .split('.')
            .next_back()
            .unwrap()
            .to_owned();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let mut state = state.lock().unwrap();
        state.calls.push((action.clone(), body.clone()));
        ([("content-type","application/x-amz-json-1.0")],match action.as_str(){
            "SendMessage"=>{state.body=Some(body["MessageBody"].as_str().unwrap().into());json!({"MessageId":"sqs-1"})},
            "ReceiveMessage"=>match state.body.take(){Some(body)=>json!({"Messages":[{"MessageId":"sqs-1","ReceiptHandle":"sqs-receipt","Body":body,"Attributes":{"ApproximateReceiveCount":"1"}}]}),None=>json!({})},
            "GetQueueAttributes"=>json!({"Attributes":{"ApproximateNumberOfMessages":"3","ApproximateNumberOfMessagesDelayed":"2","ApproximateNumberOfMessagesNotVisible":"1"}}),
            "DeleteMessage"|"PurgeQueue"=>json!({}),
            _=>panic!("unexpected SQS action {action}"),
        }.to_string())
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(StateData::default()));
    let router = axum::Router::new()
        .route("/", axum::routing::post(endpoint))
        .with_state(state.clone());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut cfg = config();
    cfg["connections"]["cloud"]["connection"]["endpoint"] = format!("http://{address}").into();
    cfg["connections"]["fifo"] = json!({
        "driver":"sqs", "queue":"https://sqs.test/account/events.fifo",
        "endpoint":format!("http://{address}"), "region":"us-east-1",
        "key":"test", "secret":"test"
    });
    cfg["connections"]["fallback"] = json!({"driver":"failover","connections":["cloud","sync"]});
    let mut app = app("1", cfg).await;
    let manager = app.app().container().make::<QueueManager>().unwrap();
    for (connection, queue) in [
        ("fifo", "https://sqs.test/account/events.fifo"),
        ("cloud", "default"),
        ("fallback", "priority"),
    ] {
        let sizes = manager.sizes(connection, queue).await.unwrap().unwrap();
        assert!(sizes.approximate, "{connection}: {sizes:?}");
        assert_eq!((sizes.pending, sizes.delayed, sizes.reserved), (3, 2, 1));
        assert_eq!(sizes.total(), 6);
        assert_eq!(sizes.oldest_pending, None);
    }
    let monitor = app
        .artisan(["queue:monitor", "cloud:default,fallback:priority", "--json"])
        .await;
    monitor.assert_successful();
    let rows: Vec<Value> = serde_json::from_str(&monitor.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["size"], 6);
        assert_eq!(row["approximate"], true);
    }
    let seen = Arc::new(AtomicUsize::new(0));
    manager
        .register("cloud-marker", Arc::new(Handler(seen.clone())))
        .unwrap();
    App::set_facade_application(Some(app.app()), async {
        let queue = Cloud::queue().unwrap();
        assert_eq!(queue.size(None).await.unwrap(), 6);
        assert_eq!(queue.total_size().await.unwrap(), 12);
        assert_eq!(queue.total_pending_size().await.unwrap(), 6);
        assert_eq!(queue.total_delayed_size().await.unwrap(), 4);
        assert_eq!(queue.total_reserved_size().await.unwrap(), 2);
        queue
            .push(&Payload::new("cloud-marker", json!({})).unwrap(), None)
            .await
            .unwrap();
    })
    .await;
    app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
        .await
        .assert_successful();
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    let dates = openrust::support::DateFactory::default();
    let baseline = dates.parse("2033-05-18T03:33:20.805Z", None).unwrap();
    app.travel_to(baseline);
    App::set_facade_application(Some(app.app()), async {
        Cloud::queue()
            .unwrap()
            .later(
                openrust::queue::Delay::For(std::time::Duration::from_millis(959_995)),
                &Payload::new("cloud-marker", ()).unwrap().on_group("group"),
                None,
            )
            .await
            .unwrap();
    })
    .await;
    app.travel_to(dates.parse("2033-05-18T03:48:20.150Z", None).unwrap());
    app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
        .await
        .assert_successful();
    assert_eq!(seen.load(Ordering::SeqCst), 1);
    app.travel_to(dates.parse("2033-05-18T03:49:21Z", None).unwrap());
    app.artisan(["queue:work", "cloud", "--once", "--force", "--sleep=0"])
        .await
        .assert_successful();
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    manager
        .register_deduplicator("business-key", |body, queue| {
            assert_eq!(queue, "https://sqs.test/account/events.fifo");
            let payload: Payload = serde_json::from_str(body).unwrap();
            Ok(Some(payload.data()["key"].as_str().unwrap().to_owned()))
        })
        .unwrap();
    manager
        .register_deduplicator("content", |_, _| Ok(None))
        .unwrap();
    let fifo = manager.connection(Some("fifo")).unwrap();
    let job = Payload::new("cloud-marker", json!({"key":"order-17"})).unwrap();
    assert!(
        fifo.later(
            openrust::queue::Delay::For(std::time::Duration::from_nanos(1)),
            &job,
            None
        )
        .await
        .is_err()
    );
    let named = job
        .clone()
        .with_deduplication_id("replaced")
        .with_deduplicator("business-key");
    let restored: Payload = serde_json::from_str(&serde_json::to_string(&named).unwrap()).unwrap();
    fifo.push(&restored, None).await.unwrap();
    fifo.push(&restored, None).await.unwrap();
    fifo.push(&job.clone().with_deduplicator("content"), None)
        .await
        .unwrap();
    let missing = job.with_deduplicator("missing");
    assert!(matches!(
        fifo.push(&missing, None).await,
        Err(openrust::queue::QueueError::UnknownDeduplicator(name)) if name == "missing"
    ));
    fifo.push(&missing, Some("https://sqs.test/account/standard"))
        .await
        .unwrap();
    const TYPED_FIFO: &str = "https://sqs.test/account/orders.fifo";
    const STANDARD: &str = "https://sqs.test/account/standard";
    app.app()
        .scope(async {
            use openrust::{queue, time::ToSpan};
            let order = |url| {
                queue::dispatch(OrderSubmitted)
                    .on_connection("fifo")
                    .on_queue(url)
                    .on_group("orders")
            };
            for _ in 0..2 {
                order(TYPED_FIFO)
                    .deduplication_id("order-42")
                    .await
                    .unwrap();
            }
            order(TYPED_FIFO).await.unwrap();
            order(TYPED_FIFO).await.unwrap();
            order(TYPED_FIFO).deduplication_id("").await.unwrap();
            order(STANDARD).deduplication_id("order-42").await.unwrap();
            assert!(order(TYPED_FIFO).delay(1.seconds()).await.is_err());
        })
        .await;
    let calls = &state.lock().unwrap().calls;
    let sends: Vec<_> = calls
        .iter()
        .filter(|(action, body)| action == "SendMessage" && body["MessageGroupId"] == "group")
        .map(|(_, body)| body)
        .collect();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[0]["DelaySeconds"], 900);
    assert_eq!(sends[1]["DelaySeconds"], 61);
    assert_eq!(sends[0]["MessageBody"], sends[1]["MessageBody"]);
    let body: Value = serde_json::from_str(sends[0]["MessageBody"].as_str().unwrap()).unwrap();
    assert_eq!(body["@available_at"], 2_000_000_961u64);
    let fifo_sends: Vec<_> = calls
        .iter()
        .filter(|(action, body)| {
            action == "SendMessage" && body["QueueUrl"] == "https://sqs.test/account/events.fifo"
        })
        .collect();
    assert_eq!(fifo_sends.len(), 3);
    assert_eq!(fifo_sends[0].1["MessageDeduplicationId"], "order-17");
    assert_eq!(fifo_sends[1].1["MessageDeduplicationId"], "order-17");
    assert!(fifo_sends[2].1.get("MessageDeduplicationId").is_none());
    let orders: Vec<_> = calls
        .iter()
        .filter(|(action, body)| action == "SendMessage" && body["MessageGroupId"] == "orders")
        .map(|(_, body)| body)
        .collect();
    assert_eq!(orders.len(), 6);
    assert!(
        orders[..5]
            .iter()
            .all(|body| body["QueueUrl"] == TYPED_FIFO)
    );
    assert_eq!(orders[0]["MessageDeduplicationId"], "order-42");
    assert_eq!(orders[1]["MessageDeduplicationId"], "order-42");
    for body in &orders[2..4] {
        assert!(!body["MessageDeduplicationId"].as_str().unwrap().is_empty());
    }
    assert_ne!(
        orders[2]["MessageDeduplicationId"],
        orders[3]["MessageDeduplicationId"]
    );
    assert!(orders[4].get("MessageDeduplicationId").is_none());
    assert_eq!(orders[5]["QueueUrl"], STANDARD);
    assert!(orders[5].get("MessageDeduplicationId").is_none());
    assert!(calls.iter().any(|(name, _)| name == "SendMessage"));
    assert!(calls.iter().any(|(name, _)| name == "ReceiveMessage"));
    assert_eq!(
        calls
            .iter()
            .filter(|(name, _)| name == "DeleteMessage")
            .count(),
        3
    );
    assert!(calls.iter().all(|(_, body)| {
        body["QueueUrl"].as_str().is_some_and(|q| {
            q == "https://sqs.test/account/default-env"
                || q == "https://sqs.test/account/priority-env"
                || q == "https://sqs.test/account/events.fifo"
                || q == TYPED_FIFO
                || q == "https://sqs.test/account/standard"
        })
    }));
    task.abort();
}

#[tokio::test]
async fn sqs_partial_batch_emits_only_confirmed_entries_before_reporting_rejection() {
    use axum::body::Bytes;
    use openrust::{
        contracts::events::{Dispatcher as _, Event, Listener},
        events::{
            Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult,
            ListenerResponse,
        },
        queue::events::JobQueued,
        support::facades::Bus,
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct Queued(Mutex<Vec<JobQueued>>);
    impl Listener for Queued {
        fn handle<'a>(
            &'a self,
            event: &'a dyn Event,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event.downcast_ref::<JobQueued>().unwrap();
                self.0.lock().unwrap().push(event.clone());
                if event.id == "accepted-0" {
                    return Err(EventError::InvalidPayload);
                }
                Ok(None)
            })
        }
    }

    async fn endpoint(
        axum::extract::State(sent): axum::extract::State<Arc<Mutex<Vec<String>>>>,
        headers: http::HeaderMap,
        body: Bytes,
    ) -> impl axum::response::IntoResponse {
        assert_eq!(headers["x-amz-target"], "AmazonSQS.SendMessageBatch");
        let body: Value = serde_json::from_slice(&body).unwrap();
        let entries = body["Entries"].as_array().unwrap();
        let content_type = [("content-type", "application/x-amz-json-1.0")];
        if body["QueueUrl"] == "https://sqs.test/account/bulk.fifo" {
            let mut sent = sent.lock().unwrap();
            for (index, entry) in entries.iter().enumerate() {
                assert_eq!(entry["Id"], index.to_string());
                assert_eq!(entry["MessageGroupId"], "bulk.fifo");
                assert_eq!(entry["MessageDeduplicationId"].as_str().unwrap().len(), 64);
                let payload: Value =
                    serde_json::from_str(entry["MessageBody"].as_str().unwrap()).unwrap();
                assert_eq!(payload["name"], "test.orders.submitted");
                sent.push(payload["uuid"].as_str().unwrap().to_owned());
            }
            if entries.len() == 10 {
                let accepted: Vec<_> = (0..10).map(|id| json!({
                    "Id":id.to_string(), "MessageId":format!("first-{id}"), "MD5OfMessageBody":"hash"
                })).collect();
                return (
                    content_type,
                    json!({"Successful":accepted,"Failed":[]}).to_string(),
                );
            }
        }
        assert_eq!(entries.len(), 3);
        (
            content_type,
            json!({
                "Successful":[
                    {"Id":"0","MessageId":"accepted-0","MD5OfMessageBody":"hash"},
                    {"Id":"2","MessageId":"accepted-2","MD5OfMessageBody":"hash"}
                ],
                "Failed":[{"Id":"1","SenderFault":true,"Code":"Rejected"}]
            })
            .to_string(),
        )
    }

    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let router = axum::Router::new()
        .route("/", axum::routing::post(endpoint))
        .with_state(sent.clone());
    let task = tokio::spawn(async move { axum::serve(server, router).await.unwrap() });
    let mut app = TestApp::create(|builder| builder.with_config(|root, _| Ok([
        ("database".into(), json!({"default":"test","connections":{"test":{"driver":"sqlite","database":":memory:","max_connections":1}}})),
        ("queue".into(), json!({
            "default":"sqs", "connections":{"sqs":{"driver":"sqs","queue":"https://sqs.test/account/jobs",
                "endpoint":fs::read_to_string(root.join("sqs-endpoint")).unwrap(),"region":"us-east-1","key":"test","secret":"test"}}
        })),
    ].into()))).unwrap();
    fs::write(app.root().join("sqs-endpoint"), format!("http://{address}")).unwrap();
    app.boot().await.unwrap();
    let database = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap();
    let database = database.connection(None).unwrap();
    database
        .get_schema_builder()
        .create("job_batches", |table| {
            table.string("id", 255).primary();
            table.string("name", 255);
            table.integer("total_jobs");
            table.integer("pending_jobs");
            table.integer("failed_jobs");
            table.long_text("failed_job_ids");
            table.medium_text("options").nullable();
            table.integer("cancelled_at").nullable();
            table.integer("created_at");
            table.integer("finished_at").nullable();
        })
        .await
        .unwrap();
    let seen = Arc::new(Queued::default());
    let dispatcher = app.app().make::<Dispatcher>().await.unwrap();
    dispatcher
        .listen(JobQueued::NAME, seen.clone(), Delivery::Sync)
        .unwrap();
    // 首组全部成功，第二组部分失败。监听器自身的异常不应吞掉后续确认。
    const FIFO: &str = "https://sqs.test/account/bulk.fifo";
    let error = app
        .app()
        .scope(async {
            openrust::queue::bulk((0..13).map(|_| OrderSubmitted))
                .on_connection("sqs")
                .on_queue(FIFO)
                .await
                .unwrap_err()
        })
        .await;
    assert!(
        error
            .chain()
            .any(|cause| cause.to_string().contains("Rejected")),
        "{error:?}"
    );
    {
        let mut sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 13);
        assert_eq!(
            sent.iter().collect::<std::collections::HashSet<_>>().len(),
            13
        );
        sent.remove(11);
        let events = std::mem::take(&mut *seen.0.lock().unwrap());
        assert_eq!(
            events
                .iter()
                .map(|event| event.job.uuid())
                .collect::<Vec<_>>(),
            *sent
        );
        assert!(
            events
                .iter()
                .all(|event| event.connection_name == "sqs" && event.queue == FIFO)
        );
    }
    let jobs = [0, 1, 2].map(|index| Payload::new("probe", index).unwrap());
    let expected = [jobs[0].uuid().to_owned(), jobs[2].uuid().to_owned()];
    let error = App::set_facade_application(Some(app.app()), async {
        Bus::batch(jobs)
            .on_connection("sqs")
            .dispatch()
            .await
            .unwrap_err()
    })
    .await;
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .to_string()
            .contains("Rejected")
    );
    assert_eq!(
        database
            .table("job_batches")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    let observed = seen.0.lock().unwrap();
    assert_eq!(
        observed
            .iter()
            .map(|event| event.id.as_str())
            .collect::<Vec<_>>(),
        ["accepted-0", "accepted-2"]
    );
    assert_eq!(
        observed
            .iter()
            .map(|event| event.job.uuid())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(
        observed.iter().all(|event| event.connection_name == "sqs"
            && event.queue == "https://sqs.test/account/jobs")
    );
    task.abort();
}

#[tokio::test]
async fn hosted_json_configuration_applies_nullable_after_commit_and_existing_overflow_defaults() {
    let mut cloud = config()["connections"]["cloud"].clone();
    cloud["connection"]["after_commit"] = Value::Null;
    let environment = format!(
        "MANAGED_CLOUD=1\nCLOUD_QUEUE_AFTER_COMMIT=(true)\nCLOUD_QUEUE_OVERFLOW_ENABLED=(false)\nCLOUD_QUEUE_OVERFLOW_STORE=private\nMANAGED_CLOUD_QUEUES_CONFIG='{}'\n",
        cloud
    );
    let app = app_with_environment(
        &environment,
        json!({"default":"sync","connections":{"sync":{"driver":"sync"}}}),
    )
    .await;
    App::set_facade_application(Some(app.app()), async {
        assert!(Cloud::hosted().unwrap());
        assert!(Cloud::uses_managed_queues().unwrap());
        let config = Cloud::queue().unwrap().get_config();
        assert_eq!(config["after_commit"], true);
        assert_eq!(
            config["overflow"],
            json!({"enabled":false,"store":"private","always":false,"delete_after_processing":true})
        );
    })
    .await;
}
#[tokio::test]
async fn macro_factories_skip_retained_entries_and_preserve_partial_progress_on_original_errors() {
    let app = app("0", json!({})).await;
    App::set_facade_application(Some(app.app()), async {
        Cloud::r#macro("existing", |_, (): ()| Ok(1u8)).unwrap();
        let seen = AtomicUsize::new(0);
        Cloud::mixin_using(
            [("existing", || {
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(CloudMacro::new(|_, (): ()| Ok(2u8)))
            })],
            false,
        )
        .unwrap();
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        fn good() -> Result<CloudMacro, CloudError> {
            Ok(CloudMacro::new(|_, (): ()| Ok(3u8)))
        }
        fn bad() -> Result<CloudMacro, CloudError> {
            Err(CloudError::callback(std::io::Error::other(
                "original factory failure",
            )))
        }
        let result = Cloud::mixin_using(
            [
                ("first", good as fn() -> Result<CloudMacro, CloudError>),
                ("second", bad),
            ],
            true,
        );
        let error = result.unwrap_err();
        assert!(matches!(error, CloudError::Callback(_)));
        assert!(error.to_string().contains("original factory failure"));
        assert_eq!(Cloud::macro_call::<u8, _>("first", ()).unwrap(), 3);
        assert!(!Cloud::has_macro("second").unwrap());
    })
    .await;
}

#[cfg(unix)]
fn fixed() -> Value {
    serde_json::from_str(include_str!("fixtures/cloud/agent-contract.json")).unwrap()
}

#[tokio::test]
async fn synchronous_macros_accept_owned_thread_local_values_without_requiring_send_or_sync() {
    use std::{cell::Cell, rc::Rc};
    let app = app("0", json!({})).await;
    App::set_facade_application(Some(app.app()), async {
        Cloud::r#macro("local", |_, value: Rc<Cell<usize>>| {
            value.set(value.get() + 1);
            Ok(value)
        })
        .unwrap();
        let value = Rc::new(Cell::new(6));
        let returned: Rc<Cell<usize>> = Cloud::macro_call("local", value.clone()).unwrap();
        assert!(Rc::ptr_eq(&value, &returned));
        assert_eq!(value.get(), 7);
    })
    .await;
}
