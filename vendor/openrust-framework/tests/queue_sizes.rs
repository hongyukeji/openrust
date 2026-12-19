use std::{io::Write, sync::Arc, time::Duration};

use openrust::{
    container::Inject,
    contracts::{foundation::Application as _, http::Kernel as _},
    database::migrations::MigrationEntry,
    foundation::configuration::Routing,
    http::Json,
    queue::{self, Attempt, QueueError, QueueManager, QueueSizes},
    support::facades::Route,
    testing::TestApp,
    time::ToSpan,
};
use serde_json::{Value, json};

#[derive(queue::Queueable)]
struct Record {
    marker: String,
}

#[queue::job(name = "test.queue.depth", queue = "emails", tries = 3)]
impl Record {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(std::env::var_os("TEST_DEPTH_RECEIPTS").unwrap())?;
        writeln!(file, "{}:{}", self.marker, attempt.number())?;
        Ok(())
    }
}

async fn depth() -> openrust::Result<Json<Value>> {
    let manager: Inject<QueueManager> = queue::manager();
    let connection: &str = manager.default_connection();
    let sizes = manager.sizes(connection, "emails").await?.unwrap();
    Ok(Json(json!({
        "connection": connection,
        "size": sizes.total(),
        "pending": sizes.pending,
        "delayed": sizes.delayed,
        "reserved": sizes.reserved,
        "oldest_pending": sizes.oldest_pending.map(|time| time.as_second()),
        "approximate": sizes.approximate,
    })))
}

fn application() -> TestApp {
    static TABLES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_queue.rs",
        &queue::QueueTables,
    )];
    TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let path = std::env::var_os("TEST_DEPTH_SQLITE")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| root.join("depth.sqlite"));
                let database = match std::env::var("TEST_DEPTH_DATABASE_URL") {
                    Ok(url) => json!({"url":url}),
                    Err(_) => {
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&path)
                            .unwrap();
                        json!({"driver":"sqlite","database":path})
                    }
                };
                // SQLite 用限定表名贯穿启动检查、HTTP 查询和独立 Worker。
                let table = if database["driver"] == "sqlite" {
                    "main.jobs"
                } else {
                    "jobs"
                };
                let mut db = json!({"default":"test","connections":{"test":database}});
                let mut config = json!({
                    "default":"database",
                    "connections":{
                        "database":{"driver":"database","retry_after":8,"table":table},
                        "sync":{"driver":"sync"},
                        "discard":{"driver":"null"}
                    }
                });
                if let Ok(url) = std::env::var("TEST_DEPTH_REDIS_URL") {
                    db["redis"] = json!({"default":{"url":url}});
                    config["default"] = "redis".into();
                    config["connections"]["redis"] = json!({"driver":"redis","retry_after":8});
                }
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("database".into(), db),
                    ("queue".into(), config),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                ]
                .into())
            })
            .with_migrations(TABLES)
            .with_route_files(Routing::default().web(|| {
                Route::get("/depth", depth)?;
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn queue_manager_tracks_config_without_invalidating_borrowed_names() {
    let mut app = application();
    app.boot().await.unwrap();
    let config = app.app().config().unwrap();
    config.set("queue.default", json!("database")).unwrap();
    app.app()
        .scope(async {
            let manager = queue::manager();
            let original: &str = manager.default_connection();
            assert_eq!(original, "database");
            let names = manager.connection_names();
            assert!(names.is_sorted());
            assert!(names.iter().any(|name| name == "database"));
            for name in ["discard", "sync"] {
                config.set("queue.default", json!(name)).unwrap();
                assert_eq!(manager.default_connection(), name);
                assert_eq!(
                    manager
                        .sizes(manager.default_connection(), "emails")
                        .await
                        .unwrap(),
                    Some(QueueSizes::default())
                );
            }
            assert_eq!(original, "database");
            assert!(matches!(
                manager.sizes("missing", "emails").await,
                Err(QueueError::UnknownConnection { name }) if name == "missing"
            ));
        })
        .await;
    assert!(queue::QueueFacade::manager().is_err());
}

#[tokio::test]
async fn queue_depth_matches_independent_worker() {
    let mut app = application();
    if std::env::var_os("TEST_DEPTH_RECEIPTS").is_some() {
        app.artisan([
            "queue:work",
            "--queue=emails",
            "--stop-when-empty",
            "--sleep=0",
            "--force",
        ])
        .await
        .assert_successful();
        return;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/depth", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap();
    let manager = app.app().make::<QueueManager>().await.unwrap();
    let connection = manager.default_connection();
    let queue = manager.connection(None).unwrap();
    let send = async |marker: &str, seconds: i64| {
        app.app()
            .scope(async {
                Record {
                    marker: marker.into(),
                }
                .dispatch()
                .delay(seconds.seconds())
                .await
                .unwrap();
            })
            .await;
    };
    send("reserved", 0).await;
    let initial = manager.sizes(connection, "emails").await.unwrap().unwrap();
    assert_eq!(initial.pending, 1);
    assert!(initial.oldest_pending.is_some());
    let mut stale = queue.pop(Some("emails")).await.unwrap().unwrap();
    send("delayed", 8).await;
    let check = async |app: &mut TestApp, counts: [u64; 3]| {
        let response: Value = client
            .get(&url)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let monitor = app
            .artisan(["queue:monitor", "emails", "--json", "--max=2"])
            .await;
        monitor.assert_successful();
        let rows: Vec<Value> = serde_json::from_str(&monitor.stdout).unwrap();
        assert_eq!(rows.len(), 1);
        for key in [
            "connection",
            "size",
            "pending",
            "delayed",
            "reserved",
            "oldest_pending",
            "approximate",
        ] {
            assert_eq!(rows[0][key], response[key], "{key}");
        }
        assert_eq!(response["connection"], connection);
        assert_eq!(response["approximate"], false);
        for (key, count) in ["pending", "delayed", "reserved"].into_iter().zip(counts) {
            assert_eq!(response[key], count);
        }
        let total = counts.iter().sum::<u64>();
        assert_eq!(response["size"], total);
        assert_eq!(rows[0]["status"], if total >= 2 { "ALERT" } else { "OK" });
        assert_eq!(
            response["oldest_pending"].is_number(),
            counts[0] != 0 && connection == "database"
        );
    };
    check(&mut app, [0, 1, 1]).await;
    tokio::time::timeout(Duration::from_secs(20), async {
        while manager
            .sizes(connection, "emails")
            .await
            .unwrap()
            .unwrap()
            .pending
            != 2
        {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    check(&mut app, [2, 0, 0]).await;
    let receipts = app.root().join("receipts");
    let mut worker = tokio::process::Command::new(std::env::current_exe().unwrap());
    worker
        .args(["--exact", "queue_depth_matches_independent_worker"])
        .env("TEST_DEPTH_SQLITE", app.root().join("depth.sqlite"))
        .env("TEST_DEPTH_RECEIPTS", &receipts)
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(30), worker.output())
        .await
        .unwrap()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let log = std::fs::read_to_string(receipts).unwrap();
    let mut entries = log.lines().collect::<Vec<_>>();
    entries.sort_unstable();
    assert_eq!(entries, ["delayed:1", "reserved:2"]);
    assert!(matches!(
        stale.delete().await,
        Err(QueueError::LostReservation)
    ));
    check(&mut app, [0, 0, 0]).await;
    server.abort();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}
