use std::{io::Write, sync::Arc, time::Duration};

use openrust::{
    container::Inject,
    contracts::{foundation::Application as _, http::Kernel as _},
    database::{Db, migrations::MigrationEntry},
    foundation::configuration::Routing,
    http::Json,
    log::context::Context,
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

#[derive(queue::Queueable)]
struct Receipt(u32);

#[queue::job(name = "test.queue.bulk", queue = "notifications")]
impl Receipt {
    async fn handle(self, attempt: &Attempt) -> openrust::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(std::env::var_os("TEST_DEPTH_RECEIPTS").unwrap())?;
        let row = json!([
            self.0,
            attempt.id(),
            attempt.connection(),
            attempt.queue(),
            Context::get("source")?,
            Context::get_hidden("tenant")?,
            Context::get_hidden("late")?
        ]);
        writeln!(file, "{row}")?;
        Ok(())
    }
}

async fn dispatch_bulk() -> openrust::Result<Json<Vec<queue::JobId>>> {
    openrust::db::transaction(async |_| {
        Context::add("source", json!("http"))?;
        Context::add_hidden("tenant", json!(7))?;
        let mut ids = queue::bulk((0..3).map(Receipt)).on_queue("emails").await?;
        ids.push(Receipt(3).dispatch().on_queue("emails").await?);
        Context::add("source", json!("changed"))?;
        Context::add_hidden("tenant", json!(8))?;
        Context::add_hidden("late", json!(true))?;
        Ok(Json(ids))
    })
    .await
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
                Route::get("/bulk", dispatch_bulk)?;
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

async fn run_worker_if_child(app: &mut TestApp) -> bool {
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
        return true;
    }
    false
}

async fn serve(app: &TestApp) -> (String, tokio::task::JoinHandle<()>) {
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, server)
}

#[tokio::test]
async fn queue_depth_matches_independent_worker() {
    let mut app = application();
    if run_worker_if_child(&mut app).await {
        return;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let (base, server) = serve(&app).await;
    let url = format!("{base}/depth");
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
    let log = run_worker(&app, "queue_depth_matches_independent_worker").await;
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

async fn run_worker(app: &TestApp, test: &str) -> String {
    let receipts = app.root().join("receipts");
    let mut worker = tokio::process::Command::new(std::env::current_exe().unwrap());
    worker
        .args(["--exact", test])
        .env("TEST_DEPTH_SQLITE", app.root().join("depth.sqlite"))
        .env("TEST_DEPTH_RECEIPTS", &receipts)
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(30), worker.output())
        .await
        .unwrap()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(receipts).unwrap()
}

#[tokio::test]
async fn bulk_preserves_http_context_until_independent_worker() {
    let mut app = application();
    if run_worker_if_child(&mut app).await {
        return;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let manager = app.app().make::<QueueManager>().await.unwrap();
    let connection = manager.default_connection();
    let (base, server) = serve(&app).await;
    let ids: Vec<queue::JobId> = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
        .get(format!("{base}/bulk"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    server.abort();
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        4
    );
    assert_eq!(
        manager
            .sizes(connection, "emails")
            .await
            .unwrap()
            .unwrap()
            .pending,
        4
    );
    let log = run_worker(&app, "bulk_preserves_http_context_until_independent_worker").await;
    let records: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let expected: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| json!([n, id, connection, "emails", "http", 7, null]))
        .collect();
    assert_eq!(records, expected);
    assert_eq!(
        manager
            .sizes(connection, "emails")
            .await
            .unwrap()
            .unwrap()
            .total(),
        0
    );
    app.app()
        .scope(async {
            assert_eq!(Db::table("job_batches").unwrap().count().await.unwrap(), 0);
        })
        .await;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn bulk_fake_tracks_only_committed_jobs_and_their_destinations() {
    let mut app = application();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let fake = queue::fake();
            assert!(
                queue::bulk(std::iter::empty::<Receipt>())
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(queue::bulk(queue::batch(Receipt(0))).await.is_err());
            let mut tx = Db::begin_transaction().await.unwrap();
            tx.scope(async |_| {
                queue::bulk(Receipt(1)).await.unwrap();
                Ok(())
            })
            .await
            .unwrap();
            tx.roll_back(None).await.unwrap();
            fake.assert_nothing_pushed();
            let ids = openrust::db::transaction(async |_| {
                let ids = queue::bulk((
                    Receipt(2),
                    Record {
                        marker: "third".into(),
                    },
                    Receipt(4),
                ))
                .on_connection("sync")
                .await?;
                fake.assert_nothing_pushed();
                Ok(ids)
            })
            .await
            .unwrap();
            assert_eq!(ids.len(), 3);
            let receipts = fake.pushed::<Receipt>();
            assert_eq!(
                receipts.iter().map(|job| job.id()).collect::<Vec<_>>(),
                [ids[0], ids[2]]
            );
            assert!(
                receipts
                    .iter()
                    .all(|job| job.connection() == "sync" && job.queue() == "notifications")
            );
            fake.assert_pushed_times::<Record>(1)
                .assert_pushed_where::<Record>(|job| {
                    job.id() == ids[1]
                        && job.marker == "third"
                        && job.connection() == "sync"
                        && job.queue() == "emails"
                });
            let ids = queue::bulk([Receipt(5), Receipt(6)])
                .on_connection("database")
                .on_queue("emails")
                .await
                .unwrap();
            let receipts = fake.pushed::<Receipt>();
            assert_eq!(receipts.len(), 4);
            assert_eq!(
                receipts[2..].iter().map(|job| job.id()).collect::<Vec<_>>(),
                ids
            );
            assert!(
                receipts[2..]
                    .iter()
                    .all(|job| job.connection() == "database" && job.queue() == "emails")
            );
        })
        .await;
}
