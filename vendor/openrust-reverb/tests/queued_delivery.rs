use std::{path::Path, time::Duration};

use openrust::{broadcast, database::DatabaseManager, testing::TestApp};
use openrust_reverb::ReverbServiceProvider;
use serde_json::{Value, json};

fn application(database: &Path, port: u16) -> TestApp {
    let database = database.to_path_buf();
    TestApp::create(move |builder| {
        builder
            .registered(move |_| {
                use openrust::support::facades::Config;
                let queue = json!({
                    "default":"db",
                    "connections":{"db":{"driver":"database","table":"jobs","queue":"default","retry_after":30}},
                    "failed":{"driver":"database-uuids","database":"local","table":"failed_jobs"}
                });
                let socket = json!({
                    "driver":"reverb","key":"test","secret":"private-key","app_id":"sample",
                    "options":{"host":"127.0.0.1","port":port,"scheme":"http","path":"/proxy/"}
                });
                let local = json!({"driver":"sqlite","database":database});
                Config::set("app.key", json!("a".repeat(32)))?;
                Config::set("database", json!({"default":"local","connections":{"local":local}}))?;
                Config::set("queue", queue)?;
                Config::set("broadcasting", json!({"default":"socket","connections":{"socket":socket}}))?;
                Ok(())
            })
            .with_providers(vec![Box::new(ReverbServiceProvider)])
    })
    .unwrap()
}

#[tokio::test]
#[ignore = "由父测试启动独立 Worker"]
async fn reverb_worker() {
    let database = std::env::var_os("TEST_REVERB_DATABASE").unwrap();
    let port = std::env::var("TEST_REVERB_PORT").unwrap().parse().unwrap();
    let queue = std::env::var("TEST_REVERB_QUEUE").unwrap();
    let mut app = application(Path::new(&database), port);
    app.artisan([
        "queue:work",
        "db",
        "--once",
        "--tries=1",
        &format!("--queue={queue}"),
    ])
    .await
    .assert_successful();
}

#[tokio::test]
async fn reverb_worker_retries_transient_responses_and_reports_the_event_name() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let endpoint = axum::Router::new().route(
        "/proxy/apps/sample/events",
        axum::routing::post(move |axum::Json(body): axum::Json<Value>| async move {
            let name = body["name"].as_str().unwrap();
            let code = name.strip_prefix("event.").unwrap().parse().unwrap();
            tx.send(name.to_owned()).unwrap();
            (
                axum::http::StatusCode::from_u16(code).unwrap(),
                "private-response",
            )
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = socket.local_addr().unwrap().port();
    let server = tokio::spawn(async move { axum::serve(socket, endpoint).await.unwrap() });
    let root = TestApp::create(|builder| builder).unwrap();
    let database = root.root().join("broadcast.sqlite");
    std::fs::File::create(&database).unwrap();
    let mut app = application(&database, port);
    app.boot().await.unwrap();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let mut schema = db.get_schema_builder();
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
            for column in ["connection", "queue", "payload", "exception"] {
                table.long_text(column);
            }
            table.timestamp("failed_at", 0);
        })
        .await
        .unwrap();

    for status in [400, 408, 409, 429, 503] {
        let event = format!("event.{status}");
        app.app()
            .scope(async {
                broadcast::public("updates")
                    .send(&event, json!({"id":42}))
                    .on_queue(&event)
                    .await
                    .unwrap();
            })
            .await;
        let attempts = if status == 503 { 3 } else { 1 };
        for attempt in 1..=attempts {
            let result = tokio::time::timeout(
                Duration::from_secs(30),
                tokio::process::Command::new(std::env::current_exe().unwrap())
                    .kill_on_drop(true)
                    .args(["--exact", "reverb_worker", "--ignored", "--nocapture"])
                    .env("TEST_REVERB_DATABASE", &database)
                    .env("TEST_REVERB_PORT", port.to_string())
                    .env("TEST_REVERB_QUEUE", &event)
                    .output(),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(result.status.success(), "{result:?}");
            assert_eq!(rx.try_recv().unwrap(), event);
            let args = [openrust::database::Value::Text(event.clone())];
            let rows = db.select("SELECT attempts, reserved_at, available_at, created_at FROM jobs WHERE queue = ?", &args).await.unwrap();
            if status == 400 || attempt == 3 {
                assert!(rows.is_empty());
            } else {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].try_get::<i64>("attempts").unwrap(), attempt);
                assert!(
                    rows[0]
                        .try_get::<Option<i64>>("reserved_at")
                        .unwrap()
                        .is_none()
                );
                assert!(
                    rows[0].try_get::<i64>("available_at").unwrap()
                        > rows[0].try_get::<i64>("created_at").unwrap()
                );
                if status == 503 {
                    db.statement("UPDATE jobs SET available_at = 0 WHERE queue = ?", &args)
                        .await
                        .unwrap();
                }
            }
        }
    }
    server.abort();
    assert!(rx.try_recv().is_err());
    let failures = db
        .select("SELECT exception FROM failed_jobs", &[])
        .await
        .unwrap();
    assert_eq!(failures.len(), 2);
    for row in failures {
        let message = row.try_get::<String>("exception").unwrap();
        assert!(!message.contains("private-") && !message.contains("auth_signature"));
    }
    let output = app.artisan(["queue:failed", "--json"]).await;
    output.assert_successful();
    let values: Vec<Value> = serde_json::from_str(&output.stdout).unwrap();
    let mut names: Vec<_> = values
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["event.400", "event.503"]);
}
