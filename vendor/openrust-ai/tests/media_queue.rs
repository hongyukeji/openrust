use std::{error::Error, path::Path, time::Duration};

use openrust::{
    database::{DatabaseManager, Value as SqlValue},
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::Image;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn app(database: Option<&Path>, upstream: &str) -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    let app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                Ok([("app".into(), serde_json::json!({"locale":"en","fallback_locale":"en"})),
                    ("database".into(), json!({"default":"media","connections":{
                        "media":{"driver":"sqlite","database":env.get_utf8("MEDIA_QUEUE_DB")?}
                    }})),
                    ("queue".into(), json!({"default":"database","connections":{
                        "database":{"driver":"database","connection":"media","table":"jobs",
                            "queue":"media","retry_after":90}
                    },"failed":{"driver":"database-uuids","database":"media","table":"failed_jobs"}})),
                ].into())
            })
            .with_routing(Routing::default().web(|| {
                Route::post("/dispatch", || async {
                    Image::of("queue fixture")
                        .unwrap()
                        .queue_with(Some("openai"), Some("fixture-image"))
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();
                    Ok::<_, HttpError>(Response::empty(StatusCode::NO_CONTENT))
                })?;
                Ok(())
            }))
    })?;
    let local_database = app.root().join("media.sqlite");
    let database = database.unwrap_or(&local_database);
    std::fs::write(
        app.root().join(".env.testing"),
        format!(
            "MEDIA_QUEUE_DB=\"{}\"\nOPENAI_URL={upstream}\nOPENAI_API_KEY=media-fixture\n",
            database.to_str().unwrap().replace('\\', "/")
        ),
    )?;
    Ok(app)
}

#[tokio::test]
#[ignore = "由媒体队列验收启动独立 Worker"]
async fn media_worker_process_fixture() -> TestResult {
    let database = std::env::var("MEDIA_WORKER_DB")?;
    let mut app = app(
        Some(Path::new(&database)),
        &std::env::var("MEDIA_WORKER_UPSTREAM")?,
    )?;
    app.artisan(["queue:work", "database", "--queue=media", "--once"])
        .await
        .assert_successful();
    Ok(())
}

#[tokio::test]
async fn registered_media_job_is_consumed_by_a_separate_worker() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let mut app = app(None, &upstream)?;
    let database = app.root().join("media.sqlite");
    std::fs::File::create(&database)?;
    app.boot().await?;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await?
        .connection(None)?;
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
        .await?;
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
        .await?;
    let request = http::Request::post("/dispatch").body(openrust::http::Body::empty())?;
    assert_eq!(app.call(request).await?.status(), StatusCode::NO_CONTENT);
    let row = db.table("jobs").first().await?.expect("任务已入队");
    let Some(SqlValue::Text(payload)) = row.get("payload") else {
        panic!("队列载荷缺失");
    };
    let payload: Value = serde_json::from_str(payload)?;
    assert_eq!(payload["name"], "ai.media.generate");

    let child = std::process::Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", "media_worker_process_fixture"])
        .env("MEDIA_WORKER_DB", &database)
        .env("MEDIA_WORKER_UPSTREAM", &upstream)
        .spawn()?;
    let request = receive_image_request(listener);
    let (received, exited) = tokio::join!(
        request,
        tokio::task::spawn_blocking(move || {
            let mut child = child;
            child.wait()
        })
    );
    received?;
    assert!(exited??.success());
    assert_eq!(db.table("jobs").count("*").await?, 0);
    assert_eq!(db.table("failed_jobs").count("*").await?, 0);
    Ok(())
}

async fn receive_image_request(listener: TcpListener) -> TestResult {
    let (socket, _) = timeout(Duration::from_secs(15), listener.accept()).await??;
    let mut socket = BufReader::new(socket);
    let mut line = String::new();
    socket.read_line(&mut line).await?;
    assert_eq!(line.trim_end(), "POST /v1/images/generations HTTP/1.1");
    let mut content_length = None;
    loop {
        line.clear();
        assert_ne!(socket.read_line(&mut line).await?, 0);
        if line == "\r\n" {
            break;
        }
        let (header, value) = line.split_once(':').unwrap();
        if header.eq_ignore_ascii_case("content-length") {
            content_length = Some(value.trim().parse()?);
        }
    }
    let mut body = vec![0; content_length.expect("媒体请求缺少正文")];
    socket.read_exact(&mut body).await?;
    let payload: Value = serde_json::from_slice(&body)?;
    assert_eq!(payload["model"], "fixture-image");
    assert_eq!(payload["prompt"], "queue fixture");
    let reply = json!({"data":[{"b64_json":
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRfoAAAAASUVORK5CYII="
    }]}).to_string();
    socket.get_mut().write_all(format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
        reply.len()
    ).as_bytes()).await?;
    Ok(())
}
