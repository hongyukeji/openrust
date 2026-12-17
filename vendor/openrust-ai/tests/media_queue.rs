use std::{collections::BTreeMap, error::Error, path::Path, time::Duration};

use openrust::{
    broadcasting::{BroadcastChannel, PrivateChannel},
    database::{DatabaseManager, Value as SqlValue},
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    json_schema::{JsonSchema, JsonSchemaTypeFactory, types::ObjectType},
    queue::{QueueError, QueueFuture, QueueManager, QueueResult},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{
    Agent, Embeddings, EmbeddingsResponse, Files, HasStructuredOutput, Image, PromptOptions,
    ProviderTarget, QueueableAgent, agent,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn embedding_targets() -> [ProviderTarget; 2] {
    [
        ProviderTarget::new("limited-embeddings").with_model("limited-model"),
        ProviderTarget::new("openai").with_model("worker-embedding"),
    ]
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Notice;

impl Agent for Notice {
    fn instructions(&self) -> &str {
        "Return the notice."
    }
}

impl HasStructuredOutput for Notice {
    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
        schema.object([("notice", schema.string().required(true).into())])
    }

    fn strict_schema(&self) -> bool {
        true
    }
}

impl QueueableAgent for Notice {
    const QUEUE_JOB: &'static str = "ai.test.worker.notice";
}

fn app(database: Option<&Path>, upstream: &str) -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    let app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["other-anthropic"] = ai["providers"]["anthropic"].clone();
                let mut limited = ai["providers"]["openai"].clone();
                let upstream = env
                    .get_utf8("OPENAI_URL")?
                    .expect("未配置队列测试上游");
                limited["url"] = format!("{}/limited", upstream.trim_end_matches('/')).into();
                ai["providers"]["limited-embeddings"] = limited;
                ai["caching"]["embeddings"]["store"] = "vectors".into();
                ai["caching"]["embeddings"]["individually"] = true.into();
                let locale = env.get_utf8("MEDIA_WORKER_LOCALE")?.unwrap_or("en");
                Ok([("app".into(), serde_json::json!({"locale":locale,"fallback_locale":"en"})),
                    ("broadcasting".into(), json!({"default":"log"})),
                    ("logging".into(), json!({"default":"calls","channels":{"calls":{"driver":"single","path":"broadcast.log","formatter":"json"}}})),
                    ("ai".into(), ai),
                    ("cache".into(), json!({"default":"vectors","stores":{
                        "vectors":{"driver":"array"}
                    }})),
                    ("database".into(), json!({"default":"media","connections":{
                        "media":{"driver":"sqlite","database":env.get_utf8("MEDIA_QUEUE_DB")?}
                    }})),
                    ("queue".into(), json!({"default":"database","connections":{
                        "database":{"driver":"database","connection":"media","table":"jobs",
                            "queue":"media","retry_after":90}
                    },"failed":{"driver":"database-uuids","database":"media","table":"failed_jobs"}})),
                ].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::post("/dispatch", || async {
                    Image::of("queue fixture")
                        .unwrap()
                        .queue_with(Some("openai"), Some("fixture-image"))
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();
                    let fake = Embeddings::fake([]).unwrap();
                    Embeddings::assert_nothing_queued();
                    assert!(
                        Embeddings::r#for(["bad"]).unwrap().dimensions(0).queue().is_err()
                    );
                    let pending = || {
                        Embeddings::r#for(["left", "right"])
                            .unwrap()
                            .dimensions(2)
                            .timeout(Duration::from_secs(10))
                            .cache(Some(60), Some(false))
                            .with_providers(embedding_targets())
                            .with_provider_options(
                                "openai",
                                serde_json::from_value(json!({"user":"embedding-worker"})).unwrap(),
                            )
                            .with_headers("openai", BTreeMap::from([
                                ("x-fixture-scope".into(), "worker-scope".into()),
                            ]))
                            .unwrap()
                            .queue()
                            .unwrap()
                    };
                    let queued = pending().then("fixture-embeddings");
                    Embeddings::assert_nothing_queued();
                    queued.dispatch().await.unwrap();
                    Embeddings::assert_queued(|request| {
                        request.inputs == ["left", "right"]
                            && request.providers == embedding_targets()
                            && request.dimensions == Some(2)
                            && request.timeout == Duration::from_secs(10)
                            && request.provider_options["openai"]["user"] == "embedding-worker"
                    });
                    Embeddings::assert_not_queued(|request| request.inputs == ["bad"]);
                    Embeddings::assert_nothing_generated();
                    assert_eq!(fake.recorded_queued().len(), 1);
                    pending()
                        .then("fixture-embeddings-cache")
                        .dispatch()
                        .await
                        .unwrap();
                    Embeddings::r#for(["invalid-response"])
                        .unwrap()
                        .dimensions(2)
                        .queue_with(Some("openai"), Some("worker-embedding"))
                        .unwrap()
                        .catch("fixture-embeddings-error")
                        .dispatch()
                        .await
                        .unwrap();
                    let options = |model| PromptOptions {
                        provider: Some("openai"),
                        model: Some(model),
                        timeout: Some(Duration::from_secs(10)),
                    };
                    Notice
                        .queue_structured_with("Named notice", options("named-model"))
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();
                    agent("Return the notice.")
                        .with_schema(JsonSchema::object([(
                            "notice",
                            JsonSchema::string().required(true).into(),
                        )]))
                        .strict()
                        .queue_with("Anonymous notice", options("anonymous-model"))
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();
                    let file = Files::get("file-report", Some("anthropic")).await.unwrap();
                    for provider in ["anthropic", "other-anthropic"] {
                        agent("Read the report.")
                            .with_attachments([file.attachment().unwrap()])
                            .queue_with("Read this PDF", PromptOptions {
                                provider: Some(provider),
                                model: Some("fixture-claude"),
                                ..Default::default()
                            })
                            .dispatch()
                            .await
                            .unwrap();
                    }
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
            "MEDIA_QUEUE_DB=\"{}\"\nOPENAI_URL={upstream}\nOPENAI_API_KEY=media-fixture\nANTHROPIC_URL={upstream}\nANTHROPIC_API_KEY=anthropic-fixture\n",
            database.to_str().unwrap().replace('\\', "/")
        ),
    )?;
    Ok(app)
}

#[tokio::test]
#[ignore = "由队列验收启动独立 Worker"]
async fn media_worker_process_fixture() -> TestResult {
    let database = std::env::var("MEDIA_WORKER_DB")?;
    let mut app = app(
        Some(Path::new(&database)),
        &std::env::var("MEDIA_WORKER_UPSTREAM")?,
    )?;
    boot_and_register(&mut app).await?;
    app.artisan([
        "queue:work",
        "database",
        "--queue=media",
        "--stop-when-empty",
        "--tries=1",
    ])
    .await
    .assert_successful();
    if std::env::var_os("MEDIA_WORKER_LOCALE").is_some() {
        std::fs::copy(app.root().join("broadcast.log"), worker_marker("broadcast"))?;
    }
    Ok(())
}

async fn boot_and_register(app: &mut TestApp) -> TestResult {
    app.boot().await?;
    Notice::register_queue(app.app().make::<QueueManager>().await?.as_ref())?;
    app.app()
        .scope(async {
            Embeddings::register_queue_then("fixture-embeddings", verify_embeddings)?;
            Embeddings::register_queue_then("fixture-embeddings-cache", verify_cached_embeddings)?;
            Embeddings::register_queue_catch("fixture-embeddings-error", verify_embeddings_error)
        })
        .await?;
    Ok(())
}

fn verify_embeddings(response: &EmbeddingsResponse) -> QueueFuture<'_, QueueResult<()>> {
    Box::pin(async move {
        assert_eq!(response.model, "worker-embedding");
        assert_eq!(response.embeddings, [[1.0, 2.0], [3.0, 4.0]]);
        assert_eq!(response.usage.prompt_tokens, Some(7));
        std::fs::write(worker_marker("embeddings-completed"), b"ok")
            .map_err(QueueError::execution)?;
        Ok(())
    })
}

fn verify_embeddings_error(error: &QueueError) -> QueueFuture<'_, QueueResult<()>> {
    Box::pin(async move {
        let QueueError::Execution { source } = error else {
            panic!("意外的队列错误：{error}");
        };
        assert_eq!(
            source.downcast_ref::<openrust_ai::AiError>(),
            Some(&openrust_ai::AiError::InvalidResponse),
        );
        std::fs::write(worker_marker("embeddings-failed"), b"ok").map_err(QueueError::execution)?;
        Ok(())
    })
}

fn verify_cached_embeddings(response: &EmbeddingsResponse) -> QueueFuture<'_, QueueResult<()>> {
    Box::pin(async move {
        assert_eq!(response.model, "worker-embedding");
        assert_eq!(response.embeddings, [[1.0, 2.0], [3.0, 4.0]]);
        assert_eq!(response.usage, openrust_ai::Usage::default());
        std::fs::write(worker_marker("embeddings-cached"), b"ok").map_err(QueueError::execution)?;
        Ok(())
    })
}

fn worker_marker(name: &str) -> std::path::PathBuf {
    Path::new(&std::env::var("MEDIA_WORKER_DB").expect("独立 Worker 数据库路径缺失"))
        .with_extension(name)
}

async fn create_queue_tables(db: &openrust::database::Connection) -> TestResult {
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
    Ok(())
}

#[tokio::test]
async fn broadcast_failures_use_the_worker_locale_and_original_invocation_ids() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let mut app = app(None, &upstream)?;
    let database = app.root().join("media.sqlite");
    std::fs::File::create(&database)?;
    boot_and_register(&mut app).await?;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await?
        .connection(None)?;
    create_queue_tables(&db).await?;
    let mut pending = BTreeMap::new();
    app.app()
        .scope(async {
            for channel in ["first", "second"] {
                let agent = agent("");
                let request = agent.broadcast_on_queue_with(
                    channel,
                    [BroadcastChannel::Private(PrivateChannel {
                        name: channel.into(),
                    })],
                    PromptOptions {
                        provider: Some("openai"),
                        model: Some("fixture"),
                        timeout: Some(Duration::from_secs(10)),
                    },
                );
                let id = request.invocation_id().unwrap().to_owned();
                assert!(pending.insert(id, format!("private-{channel}")).is_none());
                request.dispatch().await?;
            }
            Ok::<_, QueueError>(())
        })
        .await?;
    assert_eq!(db.table("jobs").count_column("*").await?, 2);
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", "media_worker_process_fixture"])
        .env("MEDIA_WORKER_DB", &database)
        .env("MEDIA_WORKER_UPSTREAM", &upstream)
        .env("MEDIA_WORKER_LOCALE", "ja")
        .spawn()?;
    let requests = async {
        for _ in 0..2 {
            let request = receive_request_with_status(
                &listener,
                "POST",
                "/v1/responses",
                "400 Bad Request",
                json!({"error":{"message":"private diagnostic"}}),
            )
            .await?;
            assert_eq!(request["stream"], true);
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    };
    let (received, exited) =
        tokio::join!(requests, tokio::task::spawn_blocking(move || child.wait()));
    received?;
    assert!(exited??.success());
    assert_eq!(db.table("jobs").count_column("*").await?, 0);
    assert_eq!(db.table("failed_jobs").count_column("*").await?, 2);
    let catalog: Value = serde_json::from_str(include_str!("../lang/ja/errors.json"))?;
    let log = std::fs::read_to_string(database.with_extension("broadcast"))?;
    assert!(!log.contains("private diagnostic"));
    for line in log.lines() {
        let row: Value = serde_json::from_str(line)?;
        if row["message"] != "stream_failed" {
            continue;
        }
        let payload = &row["context"]["payload"];
        let channel = pending
            .remove(payload["invocation_id"].as_str().unwrap())
            .unwrap();
        assert_eq!(row["context"]["channels"], json!([channel]));
        assert_eq!(payload["message"], catalog["stream_failed"]);
        assert_eq!(payload["recoverable"], false);
        assert_eq!(payload["type"], "stream_failed");
    }
    assert!(pending.is_empty());
    Ok(())
}

#[tokio::test]
async fn media_and_structured_agent_jobs_are_consumed_by_a_separate_worker() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = format!("http://{}/v1", listener.local_addr()?);
    let mut app = app(None, &upstream)?;
    let database = app.root().join("media.sqlite");
    std::fs::File::create(&database)?;
    boot_and_register(&mut app).await?;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await?
        .connection(None)?;
    create_queue_tables(&db).await?;
    let request = http::Request::post("/dispatch").body(openrust::http::Body::empty())?;
    let (dispatched, metadata) = tokio::join!(
        app.call(request),
        receive_request(
            &listener,
            "GET",
            "/v1/files/file-report",
            json!({"id":"file-report","filename":"report.pdf","mime_type":"application/pdf"})
        ),
    );
    metadata?;
    assert_eq!(dispatched?.status(), StatusCode::NO_CONTENT);
    let row = db.table("jobs").first_row().await?.expect("任务已入队");
    let Some(SqlValue::Text(payload)) = row.get("payload") else {
        panic!("队列载荷缺失");
    };
    let payload: Value = serde_json::from_str(payload)?;
    assert_eq!(payload["name"], "ai.media.generate");
    assert_eq!(db.table("jobs").count_column("*").await?, 8);

    let child = std::process::Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", "media_worker_process_fixture"])
        .env("MEDIA_WORKER_DB", &database)
        .env("MEDIA_WORKER_UPSTREAM", &upstream)
        .spawn()?;
    let requests = async {
        let image = receive_request(&listener, "POST", "/v1/images/generations", json!({"data":[{"b64_json":
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRfoAAAAASUVORK5CYII="
        }]})).await?;
        assert_eq!(image["model"], "fixture-image");
        assert_eq!(image["prompt"], "queue fixture");
        let limited = || {
            receive_request_with_status(
                &listener,
                "POST",
                "/v1/limited/embeddings",
                "429 Too Many Requests",
                json!({"error":{"message":"fixture rate limit"}}),
            )
        };
        let primary = limited().await?;
        assert_eq!(primary["model"], "limited-model");
        assert_eq!(primary["input"], json!(["left", "right"]));
        assert!(primary.get("user").is_none());
        let embeddings = receive_request(
            &listener,
            "POST",
            "/v1/embeddings",
            json!({"model":"worker-embedding","data":[
                {"index":1,"embedding":[3.0,4.0]},
                {"index":0,"embedding":[1.0,2.0]}
            ],"usage":{"prompt_tokens":7,"total_tokens":7}}),
        )
        .await?;
        assert_eq!(embeddings["input"], json!(["left", "right"]));
        assert_eq!(embeddings["dimensions"], 2);
        assert_eq!(embeddings["model"], "worker-embedding");
        assert_eq!(embeddings["user"], "embedding-worker");
        assert_eq!(limited().await?, primary);
        let invalid = receive_request(
            &listener, "POST", "/v1/embeddings",
            json!({"model":"worker-embedding","data":[],"usage":{"prompt_tokens":1,"total_tokens":1}}),
        )
        .await?;
        assert_eq!(invalid["input"], json!(["invalid-response"]));
        for model in ["named-model", "anonymous-model"] {
            let request = receive_request(
                &listener,
                "POST",
                "/v1/responses",
                json!({"status":"completed","output":[{"type":"message","content":[
                    {"type":"output_text","text":"{\"notice\":\"open\"}"}
                ]}]}),
            )
            .await?;
            assert_eq!(request["model"], model);
            let format = &request["text"]["format"];
            assert_eq!(format["type"], "json_schema");
            assert_eq!(format["strict"], true);
            assert_eq!(format["schema"]["required"], json!(["notice"]));
            assert_eq!(format["schema"]["properties"]["notice"]["type"], "string");
        }
        let message = receive_request(
            &listener,
            "POST",
            "/v1/messages",
            json!({"model":"fixture-claude","content":[{"type":"text","text":"Read"}],
                "stop_reason":"end_turn"}),
        )
        .await?;
        assert_eq!(message["model"], "fixture-claude");
        assert_eq!(
            message["messages"][0]["content"],
            json!([
                {"type":"text","text":"Read this PDF"},
                {"type":"document","source":{"type":"file","file_id":"file-report"}},
            ])
        );
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    };
    let (received, exited) = tokio::join!(
        requests,
        tokio::task::spawn_blocking(move || {
            let mut child = child;
            child.wait()
        })
    );
    received?;
    assert!(exited??.success());
    assert_eq!(db.table("jobs").count_column("*").await?, 0);
    assert_eq!(
        std::fs::read(database.with_extension("embeddings-completed"))?,
        b"ok"
    );
    assert_eq!(
        std::fs::read(database.with_extension("embeddings-cached"))?,
        b"ok"
    );
    assert_eq!(
        std::fs::read(database.with_extension("embeddings-failed"))?,
        b"ok"
    );
    assert_eq!(db.table("failed_jobs").count_column("*").await?, 2);
    let failed = db
        .table("failed_jobs")
        .order_by_desc("id")
        .first_row()
        .await?
        .expect("跨连接任务应失败");
    let Some(SqlValue::Text(error)) = failed.get("exception") else {
        panic!("终态错误缺失");
    };
    assert!(error.contains(&openrust_ai::AiError::AttachmentsNotSupported.to_string()));
    Ok(())
}

async fn receive_request(
    listener: &TcpListener,
    method: &str,
    path: &str,
    reply: Value,
) -> Result<Value, Box<dyn Error + Send + Sync>> {
    receive_request_with_status(listener, method, path, "200 OK", reply).await
}

async fn receive_request_with_status(
    listener: &TcpListener,
    method: &str,
    path: &str,
    status: &str,
    reply: Value,
) -> Result<Value, Box<dyn Error + Send + Sync>> {
    let (socket, _) = timeout(Duration::from_secs(15), listener.accept()).await??;
    let mut socket = BufReader::new(socket);
    let mut line = String::new();
    socket.read_line(&mut line).await?;
    assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
    let mut content_length = None;
    let mut embedding_scope = None;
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
        if header.eq_ignore_ascii_case("x-api-key") {
            assert_eq!(value.trim(), "anthropic-fixture");
        }
        if header.eq_ignore_ascii_case("x-fixture-scope") {
            embedding_scope = Some(value.trim().to_owned());
        }
    }
    let mut body = vec![0; content_length.unwrap_or_default()];
    socket.read_exact(&mut body).await?;
    let payload = if method == "GET" {
        Value::Null
    } else {
        serde_json::from_slice(&body)?
    };
    let expected_scope =
        (path == "/v1/embeddings" && payload["input"][0] == "left").then_some("worker-scope");
    assert_eq!(embedding_scope.as_deref(), expected_scope);
    let reply = reply.to_string();
    socket.get_mut().write_all(format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
        reply.len()
    ).as_bytes()).await?;
    Ok(payload)
}
