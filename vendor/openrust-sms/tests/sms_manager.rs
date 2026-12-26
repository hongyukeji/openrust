use openrust_sms::{QueuedSmsStatus, Sms, SmsDriver, SmsManager, SmsMessage, sms};
use std::sync::{
    Arc, Barrier,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    container::Callback,
    contracts::{config::Repository, foundation::Application as _},
    foundation::{Application, StartupError},
    notifications::{NotificationFuture, NotificationResult},
};
use serde_json::{Value, json};

struct Driver(Value);

#[tokio::test]
async fn startup_classifies_invalid_sms_configuration() {
    let root = tempfile::tempdir().unwrap();
    let builder = |key, value| {
        Application::configure_at(root.path().to_path_buf())
            .with_config(native_sms_config)
            .booting(move |app| {
                app.config()?.set(key, value)?;
                Ok(())
            })
    };

    for (key, value, expected) in [
        ("sms.default", json!("missing-profile"), "missing-profile"),
        (
            "sms.drivers.log.driver",
            json!("missing-driver"),
            "driver is not registered",
        ),
        (
            "sms.queue_connection",
            json!("missing-connection"),
            "missing-connection",
        ),
        ("sms.queue", json!(false), "sms.queue"),
    ] {
        let mut app = builder(key, value)
            .with_providers(openrust_sms::package_providers())
            .try_create()
            .unwrap();
        let error = app.boot().await.unwrap_err();
        assert!(
            matches!(&error, StartupError::Sms(message) if message.contains(expected)),
            "{key}: {error:?}"
        );
    }

    let mut disabled = builder("sms.default", json!("missing-profile"))
        .try_create()
        .unwrap();
    disabled.boot().await.unwrap();

    let mut enabled = builder("sms.queue_connection", json!("sync"))
        .with_providers(openrust_sms::package_providers())
        .try_create()
        .unwrap();
    enabled.boot().await.unwrap();
}

#[tokio::test]
async fn native_telnyx_uses_message_id_and_checks_provider_confirmation() {
    use axum::{
        Router,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
    };
    use openrust_sms::sms;
    type Requests = Arc<std::sync::Mutex<Vec<(String, Value)>>>;
    async fn receive(
        State(requests): State<Requests>,
        headers: HeaderMap,
        body: String,
    ) -> impl IntoResponse {
        assert_eq!(headers["authorization"], "Bearer fixture-api-key");
        let id = headers["idempotency-key"].to_str().unwrap().to_owned();
        assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
        let body: Value = serde_json::from_str(&body).unwrap();
        requests.lock().unwrap().push((id, body.clone()));
        match body["text"].as_str().unwrap() {
            "pending" => (
                StatusCode::CONFLICT,
                axum::Json(json!({"errors":[{"code":"10036"}]})),
            ),
            "rejected" => (
                StatusCode::CONFLICT,
                axum::Json(json!({"errors":[{"code":"other"}]})),
            ),
            "malformed" => (StatusCode::OK, axum::Json(json!({"data":{}}))),
            _ => (
                StatusCode::OK,
                axum::Json(json!({"data":{"id":"fixture-message"}})),
            ),
        }
    }
    let requests = Requests::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/v2/messages", axum::routing::post(receive))
        .with_state(requests.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (_root, app, config, manager) = application().await;
    config.set("sms", json!({"default":"tele","drivers":{"tele":{"driver":"telnyx","key":"fixture-api-key","from":"+15555550199","messaging_profile_id":"profile-fixture","endpoint":endpoint},"missing":{"driver":"telnyx","endpoint":endpoint}}})).unwrap();
    manager.forget_drivers();
    app.scope(async {
        let sent = sms::to("+1 (555) 555-0123")
            .send(sms::Message::new("success").from("+15555550200"))
            .await
            .unwrap();
        assert_eq!(sent.id(), Some("fixture-message"));
        for text in ["pending", "rejected", "malformed"] {
            assert!(sms::to("+15555550123").send(text).await.is_err());
        }
        assert!(
            sms::to("+15555550123")
                .sender("missing")
                .send("missing")
                .await
                .is_err()
        );
    })
    .await;
    let records = requests.lock().unwrap();
    assert_eq!(records.len(), 4);
    assert_eq!(
        records[0].1,
        json!({"to":"+15555550123","text":"success","from":"+15555550200","messaging_profile_id":"profile-fixture"})
    );
    assert_eq!(records[1].1["from"], "+15555550199");
    assert_ne!(records[0].0, records[1].0);
    drop(records);
    server.abort();
}

mod native_sms_migration {
    openrust::queue::tables!();
}

#[tokio::test]
async fn native_sms_fake_records_app_scoped_messages_and_committed_queues() {
    use openrust::{database::Db, testing::TestApp, time::ToSpan};
    use openrust_sms::sms;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_sms::package_providers())
            .with_config(native_sms_config)
    })
    .unwrap();
    let mut other = TestApp::create(|builder| {
        builder
            .with_providers(openrust_sms::package_providers())
            .with_config(native_sms_config)
    })
    .unwrap();
    app.boot().await.unwrap();
    other.boot().await.unwrap();
    let outer = app.app().scope(async { sms::fake() }).await;
    outer.assert_nothing_sent();
    app.app()
        .scope(async {
            sms::to("+1 (555) 555-0123")
                .send(sms::Message::new("first").from("Alerts"))
                .await
                .unwrap();
            assert!(sms::to("123").send("invalid").await.is_err());
            let nested = sms::fake();
            sms::to("+15555550123").send("nested").await.unwrap();
            nested.assert_sent_times(1);
            drop(nested);
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        sms::to("+15555550123").queue("rollback").await.unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            outer.assert_queued_times(0);
            transaction.roll_back(None).await.unwrap();
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        sms::to("+15555550123")
                            .queue("commit")
                            .delay(5.minutes())
                            .await
                            .unwrap();
                        Ok(())
                    })
                })
                .await
                .unwrap();
            outer.assert_queued_times(0);
            transaction.commit().await.unwrap();
        })
        .await;
    other
        .app()
        .scope(async {
            let fake = sms::fake();
            sms::to("+15555550123").send("other").await.unwrap();
            fake.assert_sent_times(1);
        })
        .await;
    outer.assert_sent_times(1).assert_sent_where(|message| {
        message.to() == "+15555550123"
            && message.text() == "first"
            && message.from() == Some("Alerts")
            && uuid::Uuid::parse_str(message.id())
                .unwrap()
                .get_version_num()
                == 7
    });
    outer.assert_queued_times(1).assert_queued_where(|message| {
        message.text() == "commit"
            && message.queue() == "native-sms"
            && message.connection() == "database"
            && message.delay() == 5.minutes()
    });
}

#[tokio::test]
async fn native_sms_resolves_sender_defaults_before_recording_and_validates_context() {
    use futures_util::FutureExt;
    use openrust::testing::TestApp;
    use openrust_sms::sms;
    use std::panic::AssertUnwindSafe;

    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_sms::package_providers())
            .with_config(native_sms_config)
    })
    .unwrap();
    app.boot().await.unwrap();
    let config = app
        .app()
        .make_named::<dyn Repository>("config")
        .await
        .unwrap();
    config.set("sms.from", json!("Global")).unwrap();
    config
        .set(
            "sms.drivers.alerts",
            json!({"driver":"log","from":"Profile"}),
        )
        .unwrap();
    app.app()
        .scope(async {
            let fake = sms::fake();
            sms::to("+15555550123").send("global").await.unwrap();
            sms::to("+15555550123")
                .sender("alerts")
                .send("profile")
                .await
                .unwrap();
            sms::to("+15555550123")
                .sender("alerts")
                .queue(sms::Message::new("explicit").from("Explicit"))
                .await
                .unwrap();
            fake.assert_sent_times(2)
                .assert_sent_where(|sms| sms.text() == "global" && sms.from() == Some("Global"))
                .assert_sent_where(|sms| sms.text() == "profile" && sms.from() == Some("Profile"));
            fake.assert_queued_where(|sms| {
                sms.text() == "explicit" && sms.from() == Some("Explicit")
            });
            config.set("sms.drivers.alerts.from", json!("\n")).unwrap();
            assert!(
                sms::to("+15555550123")
                    .sender("alerts")
                    .send("invalid")
                    .await
                    .is_err()
            );
            fake.assert_sent_times(2);
        })
        .await;

    let pending = sms::to("+15555550123").send("outside");
    assert!(
        AssertUnwindSafe(async { pending.await })
            .catch_unwind()
            .await
            .is_err()
    );
    let pending = sms::to("+15555550123").queue("outside");
    assert!(
        AssertUnwindSafe(async { pending.await })
            .catch_unwind()
            .await
            .is_err()
    );
}

fn native_sms_config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, Value>, openrust::config::ConfigError> {
    let path = root.join("native-sms.sqlite");
    if !path.exists() {
        std::fs::write(&path, []).unwrap();
    }
    let mut sms = json!({"default":"log","drivers":{"log":{"driver":"log"}},"queue_connection":"database","queue":"native-sms"});
    if let Ok(endpoint) = std::fs::read_to_string(root.join("telnyx-endpoint")) {
        sms["drivers"]["tele"] = json!({"driver":"telnyx","key":"fixture-api-key","from":"+15555550199","endpoint":endpoint});
    }
    Ok([
        ("app".into(), json!({"locale":"en", "key":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"})),
        ("database".into(), json!({"default":"test","connections":{"test":{"driver":"sqlite","database":path}}})),
        ("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":"delivery-cache"}}})),
        ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","retry_after":30}},"failed":{"driver":"database-uuids","database":"test","table":"failed_jobs"}})),
        ("sms".into(), sms),
    ].into())
}

#[tokio::test]
async fn native_telnyx_worker_reuses_message_id_across_retry_and_skips_accepted_redelivery() {
    use axum::{
        Router,
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
    };
    use openrust::{
        database::{Db, Value as DbValue, migrations::MigrationEntry},
        testing::TestApp,
    };
    type Requests = Arc<std::sync::Mutex<Vec<String>>>;
    async fn receive(
        State(requests): State<Requests>,
        headers: HeaderMap,
        body: String,
    ) -> impl IntoResponse {
        assert_eq!(headers["authorization"], "Bearer fixture-api-key");
        let value: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            value,
            json!({"to":"+15555550123","text":"worker fixture","from":"+15555550199"})
        );
        let mut requests = requests.lock().unwrap();
        requests.push(headers["idempotency-key"].to_str().unwrap().into());
        if requests.len() == 1 {
            (
                StatusCode::CONFLICT,
                axum::Json(json!({"errors":[{"code":"10036"}]})),
            )
        } else {
            (
                StatusCode::OK,
                axum::Json(json!({"data":{"id":"worker-fixture-id"}})),
            )
        }
    }
    let requests = Requests::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/v2/messages", axum::routing::post(receive))
        .with_state(requests.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &native_sms_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        let builder = builder.with_providers(openrust_sms::package_providers());
        builder
            .with_config(native_sms_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    std::fs::write(app.root().join("telnyx-endpoint"), &endpoint).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let config = app
        .app()
        .make_named::<dyn Repository>("config")
        .await
        .unwrap();
    config.set("sms.drivers.tele", json!({"driver":"telnyx","key":"fixture-api-key","from":"+15555550199","endpoint":endpoint})).unwrap();
    let (ticket, payload) = app
        .app()
        .scope(async {
            sms::to("+15555550123")
                .sender("tele")
                .queue("worker fixture")
                .await
                .unwrap();
            let rows = Db::connection(None)
                .unwrap()
                .select("SELECT payload FROM jobs", &[])
                .await
                .unwrap();
            let Some(DbValue::Text(payload)) = rows[0].get("payload") else {
                panic!("expected payload")
            };
            let value: Value = serde_json::from_str(payload).unwrap();
            let ticket: uuid::Uuid =
                serde_json::from_value(value["data"]["ticket"]["id"].clone()).unwrap();
            (ticket, payload.clone())
        })
        .await;
    for expected in [QueuedSmsStatus::Retryable, QueuedSmsStatus::Accepted] {
        if expected == QueuedSmsStatus::Accepted {
            // 首次明确拒收后队列按投递退避策略释放。等 SQLite 的时钟到期再启动下一进程。
            app.app().scope(async {
                let db = Db::connection(None).unwrap();
                tokio::time::timeout(std::time::Duration::from_secs(20), async {
                    loop {
                        let pending = db.select("SELECT available_at <= unixepoch() AS ready FROM jobs WHERE queue = 'native-sms' AND reserved_at IS NULL AND attempts = 1", &[]).await.unwrap();
                        assert_eq!(pending.len(), 1);
                        if matches!(pending[0].get("ready"), Some(DbValue::Integer(1))) {
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }).await.expect("等待首次短信重试超时");
            }).await;
        }
        run_native_sms_worker(app.root()).await;
        app.app()
            .scope(async {
                assert_eq!(Sms::queued_status(ticket).await.unwrap(), Some(expected));
                assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            })
            .await;
    }
    app.app().scope(async {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        Db::connection(None).unwrap().statement("INSERT INTO jobs (queue, payload, attempts, reserved_at, available_at, created_at) VALUES (?, ?, 0, NULL, ?, ?)", &["native-sms".into(), payload.into(), now.into(), now.into()]).await.unwrap();
    }).await;
    run_native_sms_worker(app.root()).await;
    app.app()
        .scope(async {
            assert_eq!(
                Sms::queued_status(ticket).await.unwrap(),
                Some(QueuedSmsStatus::Accepted)
            );
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
        })
        .await;
    {
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0], requests[1]);
        assert_eq!(
            uuid::Uuid::parse_str(&requests[0])
                .unwrap()
                .get_version_num(),
            7
        );
    }
    server.abort();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn native_sms_queue_encrypts_and_delivers_via_independent_worker() {
    use openrust::{
        database::{Db, Value as DbValue, migrations::MigrationEntry},
        testing::TestApp,
    };
    static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &native_sms_migration::Definition,
    )];
    let mut app = TestApp::create(|builder| {
        let builder = builder.with_providers(openrust_sms::package_providers());
        builder
            .with_config(native_sms_config)
            .with_migrations(MIGRATIONS)
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let ticket = app
        .app()
        .scope(async {
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        sms::to("+15555550123").queue("rolled back").await.unwrap();
                        assert_eq!(Db::table("jobs")?.count().await?, 0);
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.roll_back(None).await.unwrap();
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            let mut transaction = Db::begin_transaction().await.unwrap();
            transaction
                .scope_boxed(|_| {
                    Box::pin(async {
                        sms::to("+1 (555) 555-0123")
                            .queue("private fixture text")
                            .on_connection("database")
                            .on_queue("native-sms")
                            .delay(std::time::Duration::ZERO)
                            .await
                            .unwrap();
                        assert_eq!(Db::table("jobs")?.count().await?, 0);
                        Ok(())
                    })
                })
                .await
                .unwrap();
            transaction.commit().await.unwrap();
            let rows = Db::connection(None)
                .unwrap()
                .select("SELECT queue, payload FROM jobs", &[])
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(
                rows[0].get("queue"),
                Some(&DbValue::Text("native-sms".into()))
            );
            let Some(DbValue::Text(payload)) = rows[0].get("payload") else {
                panic!("expected queued payload")
            };
            assert!(!payload.contains("private fixture text"));
            assert!(!payload.contains("+15555550123"));
            let payload: Value = serde_json::from_str(payload).unwrap();
            let ticket: uuid::Uuid =
                serde_json::from_value(payload["data"]["ticket"]["id"].clone()).unwrap();
            assert_eq!(
                Sms::queued_status(ticket).await.unwrap(),
                Some(QueuedSmsStatus::Ready)
            );
            ticket
        })
        .await;
    run_native_sms_worker(app.root()).await;
    app.app()
        .scope(async {
            assert_eq!(Db::table("jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(Db::table("failed_jobs").unwrap().count().await.unwrap(), 0);
            assert_eq!(
                Sms::queued_status(ticket).await.unwrap(),
                Some(QueuedSmsStatus::Accepted)
            );
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

async fn run_native_sms_worker(root: &std::path::Path) {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_sms_worker_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("NATIVE_SMS_WORKER_ROOT", root)
            .kill_on_drop(true)
            .output(),
    )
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

#[tokio::test]
#[ignore = "由独立短信 Worker 消费者启动"]
async fn native_sms_worker_fixture() {
    let root = std::path::PathBuf::from(std::env::var_os("NATIVE_SMS_WORKER_ROOT").unwrap());
    let app = Application::configure_at(root)
        .with_providers(openrust_sms::package_providers())
        .with_config(native_sms_config)
        .create();
    let args = [
        "queue:work",
        "database",
        "--queue=native-sms",
        "--once",
        "--sleep=0",
        "--tries=3",
        "--force",
    ]
    .map(std::ffi::OsString::from);
    assert_eq!(app.handle_command(&args).await.unwrap(), 0);
}
impl SmsDriver for Driver {
    fn send(&self, message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>> {
        Box::pin(async move { Ok(json!({"config":self.0,"content":message.content()})) })
    }
}

#[tokio::test]
async fn native_sms_validates_and_normalizes_before_using_the_named_sender() {
    use openrust::{foundation::configuration::Routing, support::facades::Route, testing::TestApp};
    use openrust_sms::sms::{self, Message, PhoneNumber};

    #[derive(Default)]
    struct Recorded(std::sync::Mutex<Vec<(String, String, Option<String>)>>);
    struct RecordingDriver(Arc<Recorded>);
    impl SmsDriver for RecordingDriver {
        fn send(&self, message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>> {
            Box::pin(async move {
                self.0.0.lock().unwrap().push((
                    message.to().into(),
                    message.content().into(),
                    message.from().map(str::to_owned),
                ));
                Ok(json!({"driver":"recording"}))
            })
        }
    }
    let mut app = TestApp::create(|builder| builder.with_providers(openrust_sms::package_providers())
        .with_config(|_, _| Ok([
            ("app".into(), json!({"locale":"en"})),
            ("sms".into(), json!({"default":"log","drivers":{"log":{"driver":"log"},"alerts":{"driver":"recording"}}})),
        ].into()))
        .with_route_files(Routing::default().web(|| {
            Route::get("/", || async {
                let number = PhoneNumber::new("+1 (555) 555-0123");
                assert_eq!(number.as_str(), "+1 (555) 555-0123");
                assert_eq!(number.to_string(), "+1 (555) 555-0123");
                assert_eq!(sms::to(&number).send("logged").await.unwrap().id(), None);
                assert_eq!(sms::to(&number).sender("alerts").send(Message::new("sent").from("Alerts")).await.unwrap().id(), None);
                for invalid in ["555-0123", "+01234567", "+1\n5555550123", "+123456"] {
                    assert!(sms::to(invalid).sender("alerts").send("bad").await.is_err());
                }
                assert!(sms::to(&number).sender("alerts").send("").await.is_err());
                assert!(sms::to(&number).sender("alerts").send(Message::new("bad").from("\n")).await.is_err());
                assert!(sms::to(&number).sender("absent").send("bad").await.is_err());
                "ok"
            })?;
            Ok(())
        }))).unwrap();
    app.boot().await.unwrap();
    let records = Arc::new(Recorded::default());
    let manager = app.app().make::<SmsManager>().await.unwrap();
    let captured = records.clone();
    manager.extend("recording", move |_| {
        Ok(Arc::new(RecordingDriver(captured.clone())))
    });
    app.get("/").await.unwrap().assert_ok();
    assert_eq!(
        *records.0.lock().unwrap(),
        vec![("+15555550123".into(), "sent".into(), Some("Alerts".into()))]
    );
}

async fn application() -> (
    tempfile::TempDir,
    Application,
    Arc<dyn Repository>,
    Arc<SmsManager>,
) {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_providers(openrust_sms::package_providers())
        .create();
    app.boot().await.unwrap();
    let config = app.make_named::<dyn Repository>("config").await.unwrap();
    config.set("sms", json!({"default":"primary","drivers":{
        "primary":{"driver":"example","token":"first","templates":{"code":{"text":"Code {code}"}}},
        "secondary":{"driver":"example","token":"second"}
    }})).unwrap();
    let manager = app.make::<SmsManager>().await.unwrap();
    (root, app, config, manager)
}

#[tokio::test]
async fn named_drivers_are_reused_and_configuration_refresh_is_explicit() {
    let (_root, _app, config, manager) = application().await;
    let builds = Arc::new(AtomicUsize::new(0));
    let count = builds.clone();
    manager.extend("example", move |profile| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(Driver(profile.clone())))
    });
    assert_eq!(manager.get_default_driver().unwrap(), "primary");
    assert_eq!(builds.load(Ordering::SeqCst), 0);
    let first = manager.default_driver().unwrap();
    manager.driver("primary").unwrap();
    manager.driver("secondary").unwrap();
    assert_eq!(builds.load(Ordering::SeqCst), 2);
    config
        .set("sms.drivers.primary.token", json!("new"))
        .unwrap();
    config
        .set(
            "sms.drivers.primary.templates.code.text",
            json!("Updated {code}"),
        )
        .unwrap();
    let cached = manager.driver("primary").unwrap();
    let send = || SmsMessage::named_template("+12025550123", "code", [("code", "42")]).unwrap();
    assert_eq!(cached.send(send()).await.unwrap()["content"], "Code 42");
    assert_eq!(
        cached.send(send()).await.unwrap()["config"]["token"],
        "first"
    );
    config.set("sms.default", json!("secondary")).unwrap();
    assert_eq!(manager.get_default_driver().unwrap(), "secondary");
    assert_eq!(
        manager
            .default_driver()
            .unwrap()
            .send(SmsMessage::new("+12025550123", "text").unwrap())
            .await
            .unwrap()["config"]["token"],
        "second"
    );
    manager.forget_drivers();
    let fresh = manager.driver("primary").unwrap();
    assert_eq!(fresh.send(send()).await.unwrap()["content"], "Updated 42");
    assert_eq!(fresh.send(send()).await.unwrap()["config"]["token"], "new");
    assert_eq!(builds.load(Ordering::SeqCst), 3);
    assert_eq!(
        first.send(send()).await.unwrap()["config"]["token"],
        "first"
    );
}

#[tokio::test]
async fn concurrent_resolution_builds_one_driver_per_named_profile() {
    let (_root, _app, _config, manager) = application().await;
    let builds = Arc::new(AtomicUsize::new(0));
    let count = builds.clone();
    manager.extend("example", move |profile| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(Driver(profile.clone())))
    });
    let barrier = Arc::new(Barrier::new(12));
    std::thread::scope(|scope| {
        for _ in 0..12 {
            let barrier = barrier.clone();
            let manager = &manager;
            scope.spawn(move || {
                barrier.wait();
                manager.driver("primary").unwrap();
            });
        }
    });
    assert_eq!(builds.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_factories_can_retry_and_replacements_require_forgetting_drivers() {
    let (_root, _app, _config, manager) = application().await;
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    manager.extend("example", move |profile| {
        if count.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(openrust::notifications::NotificationError::Delivery {
                source: Box::new(std::io::Error::other("Temporary factory failure")),
            });
        }
        Ok(Arc::new(Driver(profile.clone())))
    });
    assert!(manager.driver("primary").is_err());
    let old = manager.driver("primary").unwrap();
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    manager.extend("example", |_| {
        Ok(Arc::new(Driver(json!({"token":"replacement"}))))
    });
    let send = || SmsMessage::new("+12025550123", "test").unwrap();
    assert_eq!(
        manager
            .driver("primary")
            .unwrap()
            .send(send())
            .await
            .unwrap()["config"]["token"],
        "first"
    );
    manager.forget_drivers();
    assert_eq!(
        manager
            .driver("primary")
            .unwrap()
            .send(send())
            .await
            .unwrap()["config"]["token"],
        "replacement"
    );
    assert_eq!(old.send(send()).await.unwrap()["config"]["token"], "first");
}

#[tokio::test]
async fn custom_factories_can_resolve_another_profile_without_a_global_cache_lock() {
    let (_root, _app, config, manager) = application().await;
    config
        .set("sms.drivers.secondary.driver", json!("other"))
        .unwrap();
    manager.extend("other", |profile| Ok(Arc::new(Driver(profile.clone()))));
    let owner = Arc::downgrade(&manager);
    manager.extend("example", move |profile| {
        owner.upgrade().unwrap().driver("secondary")?;
        Ok(Arc::new(Driver(profile.clone())))
    });
    manager.driver("primary").unwrap();
}

#[tokio::test]
async fn managers_and_facade_cache_resets_are_application_local() {
    let (_first_root, first, first_config, first_manager) = application().await;
    let (_second_root, second, second_config, second_manager) = application().await;
    first_config.set("sms.default", json!("log")).unwrap();
    second_config.set("sms.default", json!("log")).unwrap();
    first_config
        .set("sms.drivers.log", json!({"driver":"log"}))
        .unwrap();
    second_config
        .set("sms.drivers.log", json!({"driver":"log"}))
        .unwrap();
    first_manager.extend("example", |_| Ok(Arc::new(Driver(json!("first")))));
    second_manager.extend("example", |_| Ok(Arc::new(Driver(json!("second")))));
    for (manager, expected) in [(&first_manager, "first"), (&second_manager, "second")] {
        assert_eq!(
            manager
                .driver("primary")
                .unwrap()
                .send(SmsMessage::new("+12025550123", "test").unwrap())
                .await
                .unwrap()["config"],
            expected
        );
    }
    for app in [&first, &second, &first] {
        app.call(
            Callback::new(&[], |_| async {
                assert_eq!(Sms::get_default_driver().unwrap(), "log");
                Sms::forget_drivers().unwrap();
                Sms::send_text("+12025550123", "local").await.unwrap();
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn missing_configuration_does_not_invent_a_default_or_builtin_profile() {
    let (_root, _app, config, manager) = application().await;
    config.set("sms", json!({})).unwrap();
    assert!(manager.get_default_driver().is_err());
    assert!(manager.default_driver().is_err());
    assert!(manager.driver("log").is_err());
    assert!(manager.driver("vonage").is_err());
    config.set("sms.default", json!("log")).unwrap();
    assert!(manager.default_driver().is_err());
    config
        .set("sms.drivers.log", json!({"driver":"log"}))
        .unwrap();
    assert!(manager.default_driver().is_ok());
}
