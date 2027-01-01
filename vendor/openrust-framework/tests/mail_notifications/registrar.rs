use std::sync::atomic::{AtomicUsize, Ordering};

use openrust::{config::mail::MailerConfig, container::Registrar};
use tokio::sync::Notify;

use super::{
    Arc, DispatchOptions, Facade, FixtureMailTransport, Json, Mail, MailResult, PathBuf, Receipt,
    app, app_builder, artisan, fixture, json, setup,
};

pub(super) fn register_worker_driver(registrar: &mut Registrar<'_>) {
    registrar
        .mail()
        .extend("WorkerProbe", |_, definition| async move {
            let path = definition.json_settings::<PathBuf>()?;
            assert_eq!(definition.name(), "outbox");
            assert!(definition.settings::<PathBuf>().is_err());
            assert!(definition.json_settings::<u64>().is_err());
            assert!(!format!("{definition:?}").contains("worker-delivery"));
            std::fs::write(path.with_extension("pid"), std::process::id().to_string())?;
            Ok(FixtureMailTransport(path.clone()))
        });
}

async fn deliver(name: &str) -> MailResult<bool> {
    Mail::to("recipient@example.test")?
        .mailer(name)
        .send_now(&Receipt)
        .await
        .map(|sent| sent.is_some())
}

#[tokio::test]
async fn queued_transport_is_built_in_the_worker_and_isolated_from_the_fake() {
    let root = fixture(None, None, None);
    let path = root.0.join("worker-delivery.log");
    let pid = path.with_extension("pid");
    let file = root.0.join("config.json");
    let mut config: Json = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    config["mail"]["mailers"]["outbox"] = json!({"transport":"workerprobe","settings":path});
    std::fs::write(file, config.to_string()).unwrap();
    let mut producer = app(&root.0);
    producer.boot().await.unwrap();
    let db = setup(&producer).await;
    producer
        .scope(async {
            Mail::to("worker@example.test")
                .unwrap()
                .mailer("outbox")
                .queue(&Receipt, DispatchOptions::default(), None)
                .await
                .unwrap()
                .unwrap();
            let fake = Mail::fake().unwrap();
            deliver("outbox").await.unwrap();
            fake.assert_sent_count(1);
        })
        .await;
    assert!(!pid.exists() && !path.exists());
    assert_eq!(db.table("jobs").count_column("*").await.unwrap(), 1);
    artisan(&root.0, &["queue:work", "database", "--once", "--sleep=0"]).await;
    let worker: u32 = std::fs::read_to_string(pid).unwrap().parse().unwrap();
    assert_ne!(worker, std::process::id());
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "transport worker@example.test\n"
    );
    for table in ["jobs", "failed_jobs"] {
        assert_eq!(db.table(table).count_column("*").await.unwrap(), 0);
    }
}

#[derive(Debug, Default)]
struct Attempts {
    calls: AtomicUsize,
    started: Notify,
    resume: Notify,
}

#[tokio::test]
async fn named_resend_mailers_keep_their_own_timeout_credentials_and_default_sender() {
    use openrust::config::mail::{Mail as MailConfig, Resend};
    use std::time::Duration;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let service = axum::Router::new().route(
        "/emails",
        axum::routing::post(
            move |headers: http::HeaderMap, axum::Json(body): axum::Json<Json>| async move {
                tx.send((headers, body)).unwrap();
                tokio::time::sleep(Duration::from_millis(2300)).await;
                axum::Json(json!({"id":"receipt-42"}))
            },
        ),
    );
    let server = tokio::spawn(axum::serve(listener, service).into_future());
    let root = fixture(None, None, None);
    let mut application = app_builder(&root.0)
        .with_services(move |services| {
            let mut config = MailConfig {
                default: "long".into(),
                from: openrust::mail::Address::new("sender@example.test").with_name("Billing"),
                ..Default::default()
            };
            for (name, ms) in [("short", 1500), ("long", 8000)] {
                let mut resend = Resend::new(format!("test-key-{name}")).endpoint(&endpoint);
                resend.timeout = Duration::from_millis(ms).into();
                config.add_mailer(name, resend);
            }
            services.mail().configure(config);
        })
        .create();
    application.boot().await.unwrap();
    application
        .scope(async {
            let error = deliver("short").await.unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("Mail API connection or request failed")
            );
            assert!(!error.to_string().contains("test-key"));
            let delivered = Mail::to("recipient@example.test")
                .unwrap()
                .send_now(&Receipt)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(delivered.id(), Some("receipt-42"));
        })
        .await;
    for name in ["short", "long"] {
        let (headers, body) = rx.try_recv().unwrap();
        assert_eq!(headers["authorization"], format!("Bearer test-key-{name}"));
        assert_eq!(body["from"], "Billing <sender@example.test>");
        assert_eq!(body["to"], json!(["recipient@example.test"]));
    }
    assert!(rx.try_recv().is_err());
    server.abort();
    let _ = server.await;
}

#[cfg(feature = "sesv2")]
#[tokio::test]
async fn typed_ses_config_reaches_the_v2_endpoint() {
    use openrust::config::mail::Ses;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let service = axum::Router::new().route(
        "/v2/email/outbound-emails",
        axum::routing::post(
            move |headers: http::HeaderMap, axum::Json(body): axum::Json<Json>| async move {
                tx.send((headers, body)).unwrap();
                axum::Json(json!({"MessageId":"ses-receipt"}))
            },
        ),
    );
    let server = tokio::spawn(axum::serve(listener, service).into_future());
    let root = fixture(None, None, None);
    let mut application = app_builder(&root.0)
        .with_services(move |services| {
            services.mail().add_mailer(
                "cloud",
                Ses::new()
                    .region("us-east-1")
                    .endpoint(endpoint)
                    .credentials("fixture-key", "fixture-secret")
                    .configuration_set("billing"),
            );
        })
        .create();
    application.boot().await.unwrap();
    application
        .scope(async {
            let sent = Mail::to("recipient@example.test")
                .unwrap()
                .mailer("cloud")
                .send_now(&Receipt)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(sent.id(), Some("ses-receipt"));
        })
        .await;
    let (headers, body) = rx.try_recv().unwrap();
    assert!(
        headers["authorization"]
            .to_str()
            .unwrap()
            .contains("Credential=fixture-key/")
    );
    assert_eq!(body["ConfigurationSetName"], "billing");
    assert_eq!(
        body["Destination"]["ToAddresses"],
        json!(["recipient@example.test"])
    );
    server.abort();
    let _ = server.await;
}

#[tokio::test]
async fn concurrent_factory_failure_panic_cancellation_and_cache_reset() {
    let root = fixture(None, None, None);
    let output = root.0.join("typed.log");
    let replacement = root.0.join("replacement.log");
    let attempts = Arc::new(Attempts::default());
    let state = attempts.clone();
    let file = output.clone();
    let log = replacement.clone();
    let mut application = app_builder(&root.0)
        .with_services(move |services| {
            services
                .mail()
                .add_mailer("primary", MailerConfig::custom("attempt").settings(state))
                .add_mailer("fallback", MailerConfig::failover(["primary"]))
                .extend("ATTEMPT", move |_, definition| {
                    let file = file.clone();
                    async move {
                        assert_eq!(definition.name(), "primary");
                        assert!(definition.settings::<usize>().is_err());
                        let attempts = definition.settings::<Arc<Attempts>>()?;
                        let attempt = attempts.calls.fetch_add(1, Ordering::SeqCst);
                        match attempt {
                            0 => return Err(openrust::fail("首次构造失败")),
                            1 => panic!("第二次构造异常"),
                            2 => {
                                attempts.started.notify_one();
                                attempts.resume.notified().await;
                            }
                            _ => {}
                        }
                        Ok(FixtureMailTransport(file))
                    }
                })
                .extend("LOG", move |_, definition| {
                    let log = log.clone();
                    async move {
                        assert!(matches!(definition.config(), MailerConfig::Log));
                        Ok(FixtureMailTransport(log))
                    }
                });
        })
        .create();
    application.boot().await.unwrap();
    application
        .scope(async {
            let calls = || attempts.calls.load(Ordering::SeqCst);
            Mail::mailer(Some("primary")).unwrap();
            Mail::mailer(Some("fallback")).unwrap();
            assert_eq!(calls(), 0);
            let (a, b) = tokio::join!(deliver("primary"), deliver("primary"));
            for failure in [a, b] {
                assert!(failure.unwrap_err().to_string().contains("首次构造失败"));
            }
            assert_eq!(calls(), 1);
            assert!(deliver("primary").await.is_err());
            assert_eq!(calls(), 2);
            tokio::select! {
                _ = attempts.started.notified() => {},
                result = deliver("primary") => panic!("构造完成前不应返回 {result:?}"),
            }
            attempts.resume.notify_one();
            let (direct, composite) = tokio::join!(deliver("primary"), deliver("fallback"));
            assert!(direct.unwrap() && composite.unwrap());
            assert_eq!(calls(), 3);
            let manager = Mail::get_facade_root().unwrap();
            manager.forget_mailers();
            assert!(deliver("fallback").await.unwrap());
            assert!(deliver("primary").await.unwrap());
            assert_eq!(calls(), 4);
            assert!(deliver("log").await.unwrap());
            assert_eq!(
                std::fs::read_to_string(&replacement).unwrap(),
                "transport recipient@example.test\n"
            );
            let fake = Mail::fake().unwrap();
            manager.forget_mailers();
            deliver("primary").await.unwrap();
            fake.assert_sent_count(1);
            assert_eq!(calls(), 4);
        })
        .await;
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "transport recipient@example.test\n".repeat(4)
    );
}
