use std::{collections::BTreeMap, error::Error, fs, time::Duration};

use openrust::{
    config::{ConfigError, Environment},
    database::DatabaseManager,
    foundation::configuration::Routing,
    http::{Body, Response, StatusCode},
    json_schema::JsonSchema,
    support::{Str, facades::Route},
    testing::{TestApp, TestResponse},
};
use openrust_ai::{Agent, Ai, Message, agent};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;
const BATCH_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";

fn batch_table_prefix() -> String {
    format!("gib_{}_", Str::random(8).to_ascii_lowercase())
}

async fn migrate_batch(app: &mut TestApp, namespace: &str) -> TestResult {
    app.boot().await?;
    let connection = app
        .app()
        .make::<DatabaseManager>()
        .await?
        .connection(Some("fixture"))?;
    if connection.get_driver_name() == "pgsql" {
        // 每个用例的命名空间由 batch_table_prefix 生成。
        connection
            .statement(&format!("create schema {namespace}"), &[])
            .await?;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    Ok(())
}

fn image_batch_app(
    url: &str,
    database: Option<&std::path::Path>,
    embedding_budget: bool,
    table_prefix: &str,
) -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    let app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut gateway = openrust_ai_gateway::default_config(env)?;
            let image = json!({"provider":"gemini","model":"gemini-3.1-flash-image",
                "endpoints":["batchGenerateContent"],"gemini_image_batches":true});
            gateway["models"] = json!({
                "public-image": image,
                "private-image": image,
                "text-batch": {"provider":"gemini","model":"gemini-2.5-flash",
                    "endpoints":["batchGenerateContent"]}
            });
            gateway["groups"] = json!({"team":{"models":["public-image","text-batch"]}});
            gateway["models"]["embed-batch"] = json!({"provider":"gemini","model":"gemini-embedding-001",
                "endpoints":["asyncBatchEmbedContent"]});
            gateway["groups"]["embed"] = json!({"models":["embed-batch"],
                "budget":{"currency":"USD","daily_limit":"0.04","max_output_tokens":1}});
            gateway["keys"] = json!({
                "caller":{"key_env":"CALLER_KEY","group":"team"},
                "other":{"key_env":"OTHER_KEY","group":"team"},
                "restricted":{"key_env":"RESTRICTED_KEY","group":"team","models":["text-batch"]}
            });
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["keys"]["embed"] = json!({"key_env":"EMBED_BATCH_KEY","group":"embed"});
            if env.get("EMBED_BATCH_BUDGET") == Some("true") {
                gateway["accounts"]["gemini"]["budget"] =
                    json!({"currency":"USD","daily_limit":"0.04","max_output_tokens":1});
            }
            gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"embed-fixture",
                "upstream":{"gemini":{"gemini-embedding-001":{"currency":"USD","input":"1000","output":"0","input_token_limit":20}}},
                "downstream":{"embed-batch":{"currency":"USD","input":"1000","output":"0","input_token_limit":20}}});
            let table_prefix = env.get("IMAGE_BATCH_TEST_TABLE_PREFIX");
            let connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => {
                    json!({"driver":"pgsql","url":url,"search_path":table_prefix})
                }
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":table_prefix}),
                _ => json!({"driver":"sqlite","database":env.get("IMAGE_BATCH_DATABASE")
                    .map_or_else(|| base.join("image-batches.sqlite"), std::path::PathBuf::from)}),
            };
            Ok(BTreeMap::from([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai_gateway".into(), gateway),
                ("filesystems".into(), json!({"default":"local",
                    "disks":{"local":{"driver":"local","root":base.join("batch-storage")}}})),
                (
                    "database".into(),
                    json!({"default":"fixture", "connections":{"fixture":connection}}),
                ),
            ]))
        })
    })?;
    let mut environment = format!(
        "AI_GATEWAY_ENABLED=true\nGEMINI_URL={url}\nGEMINI_API_KEY=server-only\nCALLER_KEY=image-caller\nOTHER_KEY=other-caller\nRESTRICTED_KEY=text-caller\n"
    );
    environment.push_str("EMBED_BATCH_KEY=embed-caller\n");
    environment.push_str(&format!("IMAGE_BATCH_TEST_TABLE_PREFIX={table_prefix}\n"));
    if embedding_budget {
        environment.push_str("EMBED_BATCH_BUDGET=true\n");
    }
    if let Some(database) = database {
        environment.push_str(&format!(
            "IMAGE_BATCH_DATABASE=\"{}\"\n",
            database.display().to_string().replace('\\', "/")
        ));
    }
    fs::write(app.root().join(".env.testing"), environment)?;
    Ok(app)
}

#[tokio::test]
async fn gemini_embedding_batch_bills_only_input_tokens() -> TestResult {
    embedding_batch(EmbeddingOutcome::Success).await
}

#[tokio::test]
async fn gemini_embedding_batch_cancellation_releases_receivable_after_restart() -> TestResult {
    embedding_batch(EmbeddingOutcome::Cancelled).await
}

#[tokio::test]
async fn gemini_embedding_batch_partial_success_retains_cost_hold() -> TestResult {
    embedding_batch(EmbeddingOutcome::Partial).await
}

enum EmbeddingOutcome {
    Success,
    Partial,
    Cancelled,
    File,
}

#[tokio::test]
async fn gemini_embedding_batch_file_download_settles_input_usage() -> TestResult {
    embedding_batch(EmbeddingOutcome::File).await
}

async fn embedding_batch(outcome: EmbeddingOutcome) -> TestResult {
    let cancel = matches!(outcome, EmbeddingOutcome::Cancelled);
    let partial = matches!(outcome, EmbeddingOutcome::Partial);
    let file = matches!(outcome, EmbeddingOutcome::File);
    let receivable = match outcome {
        EmbeddingOutcome::Success | EmbeddingOutcome::File => "0.012",
        EmbeddingOutcome::Partial => "0.005",
        EmbeddingOutcome::Cancelled => "0",
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/v1beta", listener.local_addr()?);
    let upload_url = format!(
        "http://{}/upload/v1beta/files?session=embed",
        listener.local_addr()?
    );
    let mut job = json!({"name":"batches/embed-fixture","done":true,
    "metadata":{"state":"BATCH_STATE_SUCCEEDED"},
    "response":{"inlinedResponses":{"inlinedResponses":[
        {"response":{"embedding":{"values":[0.25]},"usageMetadata":{"promptTokenCount":5}}},
        {"response":{"embedding":{"values":[0.5]},"usageMetadata":{"promptTokenCount":7}}}
    ]}}});
    if partial {
        job["response"]["inlinedResponses"]["inlinedResponses"][1] =
            json!({"error":{"code":13,"message":"item failed"}});
    }
    if file {
        job["response"] = json!({"responsesFile":"files/embed-results"});
    }
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancel_state = cancelled.clone();
    let downloads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let full_downloads = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let job_reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let deletes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let deleted = deletes.clone();
    let router = axum::Router::new()
        .route("/upload/v1beta/files", axum::routing::post(move |headers: http::HeaderMap, bytes: axum::body::Bytes| {
            let upload_url = upload_url.clone();
            async move {
                assert!(file);
                if headers["x-goog-upload-command"] == "start" {
                    assert_eq!(headers["x-goog-upload-header-content-type"], "application/jsonl");
                    return ([( "x-goog-upload-url", upload_url)], String::new());
                }
                assert_eq!(headers["x-goog-upload-command"], "upload, finalize");
                let rows: Vec<Value> = std::str::from_utf8(&bytes).unwrap().lines()
                    .map(|line| serde_json::from_str(line).unwrap()).collect();
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0]["key"], "first");
                assert_eq!(rows[0]["request"]["content"]["parts"][0]["text"], "first");
                assert_eq!(rows[1]["key"], "second");
                ([("content-type", "application/json".into())], json!({"file":{"name":"files/embed-input"}}).to_string())
            }
        }))
        .route("/v1beta/models/gemini-embedding-001:asyncBatchEmbedContent", axum::routing::post(
            move |bytes: axum::body::Bytes| async move {
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                if file {
                    assert_eq!(body["batch"]["inputConfig"], json!({"fileName":"files/embed-input"}));
                } else {
                    assert_eq!(body["batch"]["inputConfig"]["requests"]["requests"].as_array().unwrap().len(), 2);
                }
                ([("content-type", "application/json"), ("x-request-id", "embed-submit")],
                 json!({"name":"batches/embed-fixture","metadata":{"state":"BATCH_STATE_PENDING"}}).to_string())
            }))
        .route("/v1beta/batches/embed-fixture:cancel", axum::routing::post(move || async move {
            assert!(cancel);
            assert!(!cancel_state.swap(true, std::sync::atomic::Ordering::SeqCst));
            ([(http::header::CONTENT_TYPE, "application/json")], "{}")
        }))
        .route("/download/v1beta/files/embed-results:download", axum::routing::get(move || {
            let downloads = downloads.clone();
            let full_downloads = full_downloads.clone();
            async move {
            assert!(file);
            let (status, body) = match downloads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                1 => (StatusCode::SERVICE_UNAVAILABLE, ""),
                2 => (StatusCode::OK, "{\"embedding\":{\"values\":[0.25]},\"usageMetadata\":{\"promptTokenCount\":5}}\n"),
                3 | 4 => {
                    timeout(Duration::from_secs(8), full_downloads.wait()).await.unwrap();
                    (StatusCode::OK, concat!(
                        "{\"embedding\":{\"values\":[0.25]},\"usageMetadata\":{\"promptTokenCount\":5}}\n",
                        "{\"embedding\":{\"values\":[0.5]},\"usageMetadata\":{\"promptTokenCount\":7}}\n",
                    ))
                }
                _ => (StatusCode::NOT_FOUND, ""),
            };
            (status, [("content-type", "application/jsonl")], body)
            }
        }))
        .route("/v1beta/batches/embed-fixture", axum::routing::get(move || {
            let mut job = job.clone();
            if file && job_reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                job.as_object_mut().unwrap().remove("response");
            }
            let cancelled = cancelled.clone();
            async move {
                let job = if cancel && cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                    json!({"name":"batches/embed-fixture","done":true,"metadata":{"state":"BATCH_STATE_CANCELLED"},
                        "error":{"code":1,"message":"cancelled"}})
                } else if cancel {
                    json!({"name":"batches/embed-fixture","done":false,
                        "metadata":{"state":"BATCH_STATE_RUNNING"}})
                } else { job };
                ([(http::header::CONTENT_TYPE, "application/json")], job.to_string())
            }
        }).delete(move || {
            let deleted = deleted.clone();
            async move {
                assert!(file);
                deleted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                ([(http::header::CONTENT_TYPE, "application/json")], "{}")
            }
        }));
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("embedding-batch.sqlite");
    fs::File::create(&database)?;
    let table_prefix = batch_table_prefix();
    let mut app = image_batch_app(&url, Some(&database), true, &table_prefix)?;
    migrate_batch(&mut app, &table_prefix).await?;
    let create = "/v1beta/models/embed-batch:asyncBatchEmbedContent";
    let key = Some("embed-caller");
    let mut request = json!({"batch":{"inputConfig":{"requests":{"requests":[
        {"request":{"content":{"parts":[{"text":"first"}]}}},
        {"request":{"content":{"parts":[{"text":"second"}]}}}
    ]}}}});
    if file {
        let rows = concat!(
            "{\"key\":\"first\",\"request\":{\"content\":{\"parts\":[{\"text\":\"first\"}]}}}\n",
            "{\"key\":\"second\",\"request\":{\"content\":{\"parts\":[{\"text\":\"second\"}]}}}\n",
        );
        let rows = format!("{}{rows}", " ".repeat(3 * 1024 * 1024));
        let started = app
            .call(
                http::Request::post("/upload/v1beta/files")
                    .header("x-goog-api-key", "embed-caller")
                    .header("x-goog-upload-command", "start")
                    .header("x-goog-upload-protocol", "resumable")
                    .header("x-goog-upload-header-content-type", "application/jsonl")
                    .header(
                        "x-goog-upload-header-content-length",
                        rows.len().to_string(),
                    )
                    .body(Body::from(r#"{"file":{"displayName":"embeddings.jsonl"}}"#))?,
            )
            .await?;
        started.assert_ok();
        let location = url::Url::parse(started.headers()["x-goog-upload-url"].to_str()?)?;
        let path = format!("{}?{}", location.path(), location.query().unwrap());
        let finalized = app
            .call(
                http::Request::post(path)
                    .header("x-goog-api-key", "embed-caller")
                    .header("x-goog-upload-command", "upload, finalize")
                    .header("x-goog-upload-offset", "0")
                    .header("content-length", rows.len().to_string())
                    .body(Body::from(rows))?,
            )
            .await?;
        finalized.assert_ok();
        let source = finalized.try_json::<Value>()?;
        request["batch"]["inputConfig"] = json!({"fileName": source["file"]["name"]});
    }
    let accepted = send(&mut app, create, key, Some(request.clone())).await?;
    assert_eq!(
        accepted.status(),
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(accepted.body())
    );
    let created = accepted.try_json::<Value>()?;
    let name = created["name"].as_str().unwrap();
    let balance = app.artisan(["ai:gateway:budget:show", "embed"]).await;
    balance.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
        "0.04"
    );
    assert_eq!(
        send(&mut app, create, key, Some(request)).await?.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    drop(app);
    let mut app = image_batch_app(&url, Some(&database), true, &table_prefix)?;
    let delete_batch = || {
        http::Request::delete(format!("/v1beta/{name}"))
            .header("x-goog-api-key", "embed-caller")
            .body(Body::empty())
    };
    let cancel_path = format!("/v1beta/{name}:cancel");
    if file {
        for _ in 0..2 {
            let pending = app.call(delete_batch()?).await?;
            assert_eq!(pending.status(), StatusCode::CONFLICT);
            assert_eq!(pending.try_json::<Value>()?["error"]["status"], "ABORTED");
        }
        assert_eq!(deletes.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
    if cancel {
        let denied = send(
            &mut app,
            &cancel_path,
            Some("other-caller"),
            Some(json!({})),
        )
        .await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        for _ in 0..2 {
            send(&mut app, &cancel_path, key, Some(json!({})))
                .await?
                .assert_ok();
        }
        let balance = app.artisan(["ai:gateway:budget:show", "embed"]).await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0.04"
        );
    }
    if !cancel {
        send(&mut app, &cancel_path, key, Some(json!({})))
            .await?
            .assert_ok();
    }
    if file {
        let result = send(&mut app, &format!("/v1beta/{name}"), key, None).await?;
        result.assert_ok();
        let job = result.try_json::<Value>()?;
        assert_eq!(job["done"], true);
        let local_file = job["response"]["responsesFile"].as_str().unwrap();
        assert_ne!(local_file, "files/embed-results");
        let path = format!("/download/v1beta/{local_file}:download?alt=media");
        let denied = send(&mut app, &path, Some("other-caller"), None).await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        let unavailable = send(&mut app, &path, key, None).await?;
        assert!(unavailable.status().is_server_error());
        let truncated = send(&mut app, &path, key, None).await;
        let Err(error) = truncated else {
            panic!("缺少结果项时应中止下载流");
        };
        assert!(error.to_string().contains("批任务结果文件无效"), "{error}");
        for (name, flag) in [("embed", None), ("gemini", Some("--account"))] {
            let balance = app
                .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
                .await;
            balance.assert_successful();
            assert_eq!(
                serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
                "0.04"
            );
        }
        let mut peer = image_batch_app(&url, Some(&database), true, &table_prefix)?;
        let (first, second) = tokio::join!(
            send(&mut app, &path, key, None),
            send(&mut peer, &path, key, None)
        );
        for downloaded in [first?, second?] {
            downloaded.assert_ok();
            let rows = std::str::from_utf8(downloaded.streamed_content())?
                .lines()
                .map(serde_json::from_str::<Value>)
                .collect::<Result<Vec<_>, _>>()?;
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0]["usageMetadata"]["promptTokenCount"], 5);
            assert_eq!(rows[1]["usageMetadata"]["promptTokenCount"], 7);
        }
    } else {
        for _ in 0..2 {
            let result = send(&mut app, &format!("/v1beta/{name}"), key, None).await?;
            result.assert_ok();
            assert_eq!(result.try_json::<Value>()?["done"], true);
        }
    }
    if file {
        app.call(delete_batch()?).await?.assert_ok();
        assert_eq!(deletes.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            send(&mut app, &format!("/v1beta/{name}"), key, None)
                .await?
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    let ledger = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    ledger.assert_successful();
    let ledger: Value = serde_json::from_str(&ledger.stdout)?;
    assert_eq!(ledger["usage"].as_array().unwrap().len(), 1);
    assert_eq!(ledger["usage"][0]["upstream_request_id"], "embed-submit");
    assert_eq!(
        ledger["usage"][0]["input_tokens"],
        match outcome {
            EmbeddingOutcome::Success | EmbeddingOutcome::File => json!(12),
            EmbeddingOutcome::Partial => json!(5),
            EmbeddingOutcome::Cancelled => Value::Null,
        }
    );
    assert!(ledger["usage"][0]["output_tokens"].is_null());
    let charges = ledger["charges"].as_array().unwrap();
    assert_eq!(charges.len(), 2);
    for charge in charges {
        let amount = if (cancel || partial) && charge["direction"] == "cost" {
            assert_eq!(charge["state"], "awaiting_usage");
            Value::Null
        } else {
            json!(receivable)
        };
        assert_eq!(charge["amount"], amount);
    }
    let balance = app.artisan(["ai:gateway:budget:show", "embed"]).await;
    balance.assert_successful();
    let balance: Value = serde_json::from_str(&balance.stdout)?;
    assert_eq!(balance["reserved"], "0");
    assert_eq!(balance["booked_within_limit"], receivable);
    let account = app
        .artisan(["ai:gateway:budget:show", "gemini", "--account"])
        .await;
    account.assert_successful();
    let account: Value = serde_json::from_str(&account.stdout)?;
    assert_eq!(
        account["reserved"],
        if cancel || partial { "0.04" } else { "0" }
    );
    assert_eq!(
        account["booked_within_limit"],
        if cancel || partial { "0" } else { "0.012" }
    );
    if cancel {
        let attempt = ledger["usage"][0]["id"].as_str().unwrap();
        let dispatched = ledger["usage"][0]["dispatch_started_at"].as_i64().unwrap();
        let invoice = files.path().join("invoice.json");
        fs::write(
            &invoice,
            serde_json::to_vec(&json!({
                "source":"fixture-invoice","statement_id":"gemini-embedding","revision":1,
                "complete":true,"starts_at":dispatched,"ends_at":dispatched+60,
                "entries":[{"id":"embed-batch-cost","provider":"gemini","upstream_request_id":"embed-submit",
                    "currency":"USD","amount":"0.006"}]
            }))?,
        )?;
        let imported = app
            .artisan([
                "ai:gateway:billing:import",
                invoice.to_str().unwrap(),
                "--actor=fixture",
            ])
            .await;
        imported.assert_successful();
        let imported: Value = serde_json::from_str(&imported.stdout)?;
        assert_eq!(imported["entries"][0]["state"], "matched");
        assert_eq!(imported["entries"][0]["attempt_id"], attempt);
        for _ in 0..2 {
            app.artisan([
                "ai:gateway:budget:reconcile",
                attempt,
                "--direction=cost",
                "--reference=embed-batch-cost",
                "--actor=fixture",
            ])
            .await
            .assert_successful();
        }
        let account = app
            .artisan(["ai:gateway:budget:show", "gemini", "--account"])
            .await;
        account.assert_successful();
        let account: Value = serde_json::from_str(&account.stdout)?;
        assert_eq!(account["reserved"], "0");
        assert_eq!(account["booked_within_limit"], "0.006");
    }
    upstream.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "由图片批次验收启动新的测试进程"]
async fn image_batch_read_process_fixture() -> TestResult {
    let url = std::env::var("IMAGE_BATCH_TEST_UPSTREAM")?;
    let database = std::path::PathBuf::from(std::env::var_os("IMAGE_BATCH_TEST_DATABASE").unwrap());
    let id = std::env::var("IMAGE_BATCH_TEST_ID")?;
    let table_prefix = std::env::var("IMAGE_BATCH_TEST_TABLE_PREFIX")?;
    let mut app = image_batch_app(&url, Some(&database), false, &table_prefix)?;
    let response = app
        .call(
            http::Request::get(format!("/v1/images/batches/{id}"))
                .header("authorization", "Bearer image-caller")
                .body(Body::empty())?,
        )
        .await?;
    response.assert_ok();
    let job = response.try_json::<Value>()?;
    assert_eq!(job["id"], id);
    assert_eq!(job["status"], "running");
    assert_eq!(job["task_name"], "Square");
    Ok(())
}

#[tokio::test]
async fn image_batch_catalog_and_native_submission_enforce_model_permissions() -> TestResult {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/v1beta", upstream.local_addr()?);
    let table_prefix = batch_table_prefix();
    let mut app = image_batch_app(&url, None, false, &table_prefix)?;
    let path = "/v1/images/batches/models";
    assert_eq!(app.get(path).await?.status(), StatusCode::UNAUTHORIZED);
    for (token, expected) in [
        (
            "Bearer image-caller",
            json!([{"id":"public-image","object":"image.batch.model","provider":"gemini_api"}]),
        ),
        ("Bearer text-caller", json!([])),
    ] {
        let response = app
            .call(
                http::Request::builder()
                    .uri(path)
                    .header("authorization", token)
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.try_json::<Value>()?,
            json!({"object":"list","data":expected})
        );
    }
    migrate_batch(&mut app, &table_prefix).await?;
    let payload = json!({"batch":{"inputConfig":{"requests":{"requests":[{
        "request":{"contents":[{"parts":[{"text":"A blue square"}]}],
            "generationConfig":{"responseModalities":["IMAGE"]}},
        "metadata":{"key":"square"}
    }]}}}});
    for (model, token) in [
        ("public-image", "text-caller"),
        ("text-batch", "image-caller"),
    ] {
        let rejected = send(
            &mut app,
            &format!("/v1beta/models/{model}:batchGenerateContent"),
            Some(token),
            Some(payload.clone()),
        )
        .await?;
        assert_eq!(rejected.status(), StatusCode::NOT_FOUND);
    }
    assert!(
        timeout(Duration::from_millis(100), upstream.accept())
            .await
            .is_err()
    );

    let upload_url = format!(
        "http://{}/upload/v1beta/files?session=batch",
        upstream.local_addr()?
    );
    let fixture = tokio::spawn(async move {
        for operation in [
            "native",
            "upload-fails",
            "upload-start",
            "upload-first",
            "public",
            "get",
            "upload-start",
            "upload-second",
            "public-second",
            "get-second",
            "file-job",
            "file-body-duplicate",
            "file-job",
            "file-body-foreign",
            "file-job",
            "file-body-truncated",
            "file-job-pending",
            "file-job-pending",
            "file-job",
            "file-body-pending",
            "file-job",
            "file-body",
            "content",
            "get",
            "content",
            "content",
            "content",
            "content",
            "content",
            "get",
            "get",
            "get",
            "get",
            "cancel",
            "cancelled",
            "cancelled",
            "cancelled",
            "file-job",
            "delete-output",
            "file-job",
            "file-job",
            "upload-start",
            "upload-retry",
            "public-retry",
            "file-job",
        ] {
            let (socket, _) = timeout(Duration::from_secs(8), upstream.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            let expected = match operation {
                "get" | "cancelled" => "GET /v1beta/batches/private-public HTTP/1.1",
                "get-second" | "content" | "file-job" | "file-job-pending" => {
                    "GET /v1beta/batches/private-second HTTP/1.1"
                }
                "file-body"
                | "file-body-pending"
                | "file-body-duplicate"
                | "file-body-foreign"
                | "file-body-truncated" => {
                    "GET /download/v1beta/files/image-results:download?alt=media HTTP/1.1"
                }
                "delete-output" => "DELETE /v1beta/files/image-results HTTP/1.1",
                "cancel" => "POST /v1beta/batches/private-public:cancel HTTP/1.1",
                "upload-start" | "upload-fails" => "POST /upload/v1beta/files HTTP/1.1",
                "upload-first" | "upload-second" | "upload-retry" => {
                    "POST /upload/v1beta/files?session=batch HTTP/1.1"
                }
                _ => "POST /v1beta/models/gemini-3.1-flash-image:batchGenerateContent HTTP/1.1",
            };
            assert_eq!(line.trim_end(), expected);
            let mut headers = BTreeMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').expect("有效 HTTP 标头");
                headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
            }
            assert_eq!(headers["x-goog-api-key"], "server-only");
            if operation == "file-body-pending" {
                socket
                    .get_mut()
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await?;
                continue;
            }
            if operation == "delete-output" {
                socket
                    .get_mut()
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await?;
                continue;
            }
            if operation == "upload-fails" {
                socket.get_mut().write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ).await?;
                continue;
            }
            if operation == "upload-start" {
                assert_eq!(headers["x-goog-upload-command"], "start");
                assert_eq!(
                    headers["x-goog-upload-header-content-type"],
                    "application/jsonl"
                );
                socket.get_mut().write_all(format!(
                    "HTTP/1.1 200 OK\r\nX-Goog-Upload-URL: {upload_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ).as_bytes()).await?;
                continue;
            }
            if matches!(operation, "upload-first" | "upload-second" | "upload-retry") {
                assert_eq!(headers["x-goog-upload-command"], "upload, finalize");
                let mut body = vec![0; headers["content-length"].parse()?];
                socket.read_exact(&mut body).await?;
                let rows = std::str::from_utf8(&body)?
                    .lines()
                    .map(serde_json::from_str::<Value>)
                    .collect::<Result<Vec<_>, _>>()?;
                if operation == "upload-retry" {
                    assert_eq!(rows.len(), 1);
                    assert_eq!(rows[0]["key"], "image.triangle.triangle");
                    assert_eq!(
                        rows[0]["request"]["contents"][0]["parts"][0]["text"],
                        "A triangle"
                    );
                } else {
                    assert_eq!(rows.len(), if operation == "upload-second" { 3 } else { 2 });
                    assert_eq!(rows[0]["key"], "image.square.square_01");
                    assert_eq!(rows[1]["key"], "image.square.square_02");
                    assert_eq!(
                        rows[0]["request"]["generationConfig"]["responseModalities"],
                        json!(["TEXT", "IMAGE"])
                    );
                    assert_eq!(
                        rows[0]["request"]["generationConfig"]["imageConfig"]["aspectRatio"],
                        "1:1"
                    );
                    assert_eq!(
                        rows[0]["request"]["contents"][0]["parts"][0]["text"],
                        "A blue square"
                    );
                }
                let name = match operation {
                    "upload-second" => "files/source-second",
                    "upload-retry" => "files/source-retry",
                    _ => "files/source-first",
                };
                let body = json!({"file":{"name":name}}).to_string();
                socket.get_mut().write_all(format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
                ).as_bytes()).await?;
                continue;
            }
            if matches!(
                operation,
                "file-body" | "file-body-duplicate" | "file-body-foreign" | "file-body-truncated"
            ) {
                let content = json!({"candidates":[{"content":{"parts":[
                    {"inlineData":{"mimeType":"image/png","data":BATCH_PNG}}
                ]}}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":1}});
                let second_key = match operation {
                    "file-body-duplicate" => "image.square.square_01",
                    "file-body-foreign" => "image.foreign.foreign",
                    _ => "image.square.square_02",
                };
                let rows = [
                    json!({"key":"image.square.square_01","response":content}),
                    json!({"key":second_key,"response":content}),
                    json!({"key":"image.triangle.triangle","status":{"code":13,"message":"private failure"}}),
                ];
                let count = if operation == "file-body-truncated" {
                    2
                } else {
                    rows.len()
                };
                let body = rows[..count]
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n");
                socket.get_mut().write_all(format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/jsonl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ).as_bytes()).await?;
                continue;
            }
            if matches!(
                operation,
                "native" | "public" | "public-second" | "public-retry"
            ) {
                let mut body = vec![0; headers["content-length"].parse()?];
                socket.read_exact(&mut body).await?;
                let data: Value = serde_json::from_slice(&body)?;
                if operation == "native" {
                    let item = &data["batch"]["inputConfig"]["requests"]["requests"][0];
                    assert_eq!(
                        item["request"]["generationConfig"]["responseModalities"],
                        json!(["IMAGE"])
                    );
                    assert_eq!(
                        item["request"]["contents"][0]["parts"][0]["text"],
                        "A blue square"
                    );
                    assert_eq!(item["metadata"]["key"], "square");
                } else {
                    let source = match operation {
                        "public-second" => "files/source-second",
                        "public-retry" => "files/source-retry",
                        _ => "files/source-first",
                    };
                    assert_eq!(data["batch"]["inputConfig"], json!({"fileName":source}));
                }
            }
            let id = match operation {
                "native" => "batches/private-batch",
                "public-retry" => "batches/private-retry",
                "public-second" | "get-second" | "content" | "file-job" | "file-job-pending" => {
                    "batches/private-second"
                }
                _ => "batches/private-public",
            };
            let state = match operation {
                "get" => "JOB_STATE_RUNNING",
                "cancelled" => "JOB_STATE_CANCELLED",
                "content" | "file-job" | "file-job-pending" => "JOB_STATE_SUCCEEDED",
                _ => "JOB_STATE_PENDING",
            };
            let mut result = json!({"name":id,
            "metadata":{"state":state,"name":id,"displayName":"Square",
                "createTime":"2026-11-28T00:00:00.123456Z",
                "batchStats":{"successfulRequestCount":"1","failedRequestCount":0},
                "model":"models/gemini-3.1-flash-image"}});
            if operation == "content" {
                result["response"] = json!({"inlinedResponses":{"inlinedResponses":[
                    {"metadata":{"key":"square_01","original_custom_id":"square"},"response":{"candidates":[{"content":{"parts":[
                        {"text":"square"},{"inlineData":{"mimeType":"image/png","data":BATCH_PNG}}
                    ]}}]}},
                    {"metadata":{"key":"square_02","original_custom_id":"square"},"response":{"candidates":[{"content":{"parts":[
                        {"inlineData":{"mimeType":"image/png","data":BATCH_PNG}}
                    ]}}]}},
                    {"metadata":{"key":"triangle","original_custom_id":"triangle"},"error":{"code":13,"message":"private failure"}}
                ]}});
            }
            if operation == "file-job" {
                result["response"] = json!({"responsesFile":"files/image-results"});
            }
            let result = result.to_string();
            socket.get_mut().write_all(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{result}",
            result.len()
        ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let accepted = send(
        &mut app,
        "/v1beta/models/public-image:batchGenerateContent",
        Some("image-caller"),
        Some(payload),
    )
    .await?;
    accepted.assert_ok();
    let batch = accepted.try_json::<Value>()?;
    let name = batch["name"].as_str().expect("返回本地批次名称");
    assert_eq!(name.strip_prefix("batches/").map(str::len), Some(26));
    assert_eq!(batch["metadata"]["name"], name);
    assert_eq!(batch["metadata"]["model"], "models/public-image");
    assert_eq!(
        send(
            &mut app,
            &format!("/v1beta/{name}"),
            Some("text-caller"),
            None
        )
        .await?
        .status(),
        StatusCode::NOT_FOUND
    );
    let image_request = json!({"model":"public-image","task_name":"Square","provider":"gemini_api",
        "aspect_ratio":"1:1","items":[{"custom_id":"square","prompt":"A blue square","output_count":2}]});
    let keyed = |input: &Value| {
        http::Request::post("/v1/images/batches")
            .header("authorization", "Bearer image-caller")
            .header("idempotency-key", "square-batch")
            .header("content-type", "application/json")
            .body(Body::from(input.to_string()))
    };
    let failed = app.call(keyed(&image_request)?).await?;
    assert_eq!(failed.status(), StatusCode::BAD_GATEWAY);
    let submitted = app.call(keyed(&image_request)?).await?;
    submitted.assert_ok();
    let submitted = submitted.try_json::<Value>()?;
    assert_eq!(submitted["status"], "submitted");
    assert_eq!(submitted["item_count"], 2);
    assert_eq!(submitted.get("estimated_cost"), Some(&Value::Null));
    assert_eq!(submitted["model"], "public-image");
    assert_eq!(submitted["submitted_at"], 1_795_824_000_i64);
    assert_eq!(submitted["success_count"], 1);
    assert_eq!(submitted["fail_count"], 0);
    let created = submitted["created_at"].as_i64().expect("返回创建时间");
    let id = submitted["id"].as_str().unwrap();
    assert_eq!(id.len(), 26);
    let replay = app.call(keyed(&image_request)?).await?;
    replay.assert_ok();
    assert_eq!(replay.try_json::<Value>()?["id"], id);
    let mut changed = image_request.clone();
    changed["items"][0]["prompt"] = "A green square".into();
    let conflict = app.call(keyed(&changed)?).await?;
    assert_eq!(conflict.status(), StatusCode::CONFLICT);
    assert_eq!(
        conflict.try_json::<Value>()?["error"]["code"],
        "idempotency_conflict"
    );
    tokio::time::sleep(Duration::from_millis(20)).await;
    let retry = |token: &str| {
        http::Request::post("/v1/images/batches")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"model":"public-image","task_name":"Square","provider":"gemini_api",
            "parent_batch_id":id,
            "aspect_ratio":"1:1","items":[{"custom_id":"square","prompt":"A blue square","output_count":2},
                {"custom_id":"triangle","prompt":"A triangle"}]}).to_string()))
    };
    assert_eq!(
        app.call(retry("other-caller")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    let second = app.call(retry("image-caller")?).await?;
    second.assert_ok();
    let second = second.try_json::<Value>()?;
    let second_id = second["id"].as_str().unwrap();
    assert_eq!(second["parent_batch_id"], id);
    let page = app
        .call(
            http::Request::get(format!(
                "/v1/images/batches?limit=1&status=queued&task_name=squ&from={created}"
            ))
            .header("authorization", "Bearer image-caller")
            .body(Body::empty())?,
        )
        .await?
        .try_json::<Value>()?;
    assert_eq!(page["has_more"], true);
    assert_eq!(page["data"][0]["id"], second_id);
    assert_eq!(page["data"][0]["parent_batch_id"], id);
    assert_eq!(page["next_cursor"], second_id);
    let second_path = format!("/v1/images/batches/{second_id}");
    let delete_record = || {
        http::Request::delete(&second_path)
            .header("authorization", "Bearer image-caller")
            .body(Body::empty())
    };
    let output_path = format!("{second_path}/outputs");
    let delete = |token: &str| {
        http::Request::delete(&output_path)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
    };
    let export = |token: &str| {
        http::Request::get(format!(
            "/v1/images/batches/{second_id}/download?max_items=1"
        ))
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
    };
    assert_eq!(
        app.call(export("text-caller")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    for request in [
        delete("image-caller")?,
        export("image-caller")?,
        delete("image-caller")?,
    ] {
        assert_eq!(app.call(request).await?.status(), StatusCode::BAD_GATEWAY);
    }
    let pending_record = app.call(delete_record()?).await?;
    assert_eq!(pending_record.status(), StatusCode::CONFLICT);
    assert_eq!(
        pending_record.try_json::<Value>()?["error"]["code"],
        "batch_usage_pending"
    );
    for _ in 0..2 {
        let pending = app.call(delete("image-caller")?).await?;
        assert_eq!(pending.status(), StatusCode::CONFLICT);
        assert_eq!(
            pending.try_json::<Value>()?["error"]["code"],
            "batch_usage_pending"
        );
    }
    let archive = app.call(export("image-caller")?).await?;
    archive.assert_ok();
    assert_eq!(archive.headers()["content-type"], "application/zip");
    assert_eq!(archive.headers()["cache-control"], "private, no-store");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive.body()))?;
    let manifest: Value = serde_json::from_reader(zip.by_name("manifest.json")?)?;
    let errors: Value = serde_json::from_reader(zip.by_name("errors.json")?)?;
    assert_eq!(manifest["batch_id"], second_id);
    assert_eq!(manifest["item_count"], 2);
    assert_eq!(manifest["success_count"], 1);
    assert_eq!(manifest["fail_count"], 1);
    assert_eq!(errors[0]["custom_id"], "triangle");
    let files = manifest["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    for (index, file) in files.iter().enumerate() {
        assert_eq!(file["custom_id"], "square");
        assert_eq!(file["image_index"], index);
        let mut png = Vec::new();
        std::io::Read::read_to_end(
            &mut zip.by_name(file["filename"].as_str().unwrap())?,
            &mut png,
        )?;
        assert_eq!(png, openrust::support::Str::from_base64(BATCH_PNG)?);
    }
    for (filter, expected) in [("true", second_id), ("false", id)] {
        let filtered = app
            .call(
                http::Request::get(format!("/v1/images/batches?downloaded={filter}&limit=1"))
                    .header("authorization", "Bearer image-caller")
                    .body(Body::empty())?,
            )
            .await?;
        filtered.assert_ok();
        let page = filtered.try_json::<Value>()?;
        assert_eq!(page["has_more"], false);
        assert_eq!(page["data"][0]["id"], expected);
        assert_eq!(
            page["data"][0]["downloaded_at"].as_i64().is_some(),
            filter == "true"
        );
    }
    let items_path = format!("/v1/images/batches/{second_id}/items");
    let items = |query: &str, token: &str| {
        http::Request::get(format!("{items_path}{query}"))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
    };
    let denied = app.call(items("", "text-caller")?).await?;
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    let page = app.call(items("?limit=1", "image-caller")?).await?;
    page.assert_ok();
    let page = page.try_json::<Value>()?;
    assert_eq!(page["has_more"], true);
    assert_eq!(page["next_cursor"], "1");
    assert_eq!(
        page["data"],
        json!([{"custom_id":"square","status":"succeeded",
        "mime_type":"image/png","file_extension":"png","image_count":2,"error":null}])
    );
    let next = app
        .call(items("?limit=1&cursor=1", "image-caller")?)
        .await?;
    next.assert_ok();
    let next = next.try_json::<Value>()?;
    assert_eq!(next["has_more"], false);
    assert_eq!(next["data"][0]["custom_id"], "triangle");
    assert_eq!(next["data"][0]["status"], "failed");
    assert_eq!(next["data"][0]["error"]["code"], "image_batch_item_failed");
    let filtered = app.call(items("?status=failed", "image-caller")?).await?;
    filtered.assert_ok();
    assert_eq!(filtered.try_json::<Value>()?["data"], next["data"]);
    for (token, custom_id, expected) in [
        ("text-caller", "square", StatusCode::NOT_FOUND),
        ("image-caller", "square", StatusCode::OK),
        ("image-caller", "triangle", StatusCode::NOT_FOUND),
    ] {
        let response = app
            .call(
                http::Request::get(format!(
                    "/v1/images/batches/{second_id}/items/{custom_id}/content?image_index=1"
                ))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), expected);
        if expected == StatusCode::OK {
            assert_eq!(response.headers()["content-type"], "image/png");
            assert_eq!(response.headers()["cache-control"], "no-store");
            assert_eq!(
                response.body(),
                &openrust::support::Str::from_base64(BATCH_PNG)?
            );
        }
    }
    let page = app
        .call(
            http::Request::get(format!(
                "/v1/images/batches?limit=1&cursor={second_id}&status=running&from=2020-01-01&to=2100-01-01T00:00:00Z"
            ))
            .header("authorization", "Bearer image-caller")
            .body(Body::empty())?,
        )
        .await?
        .try_json::<Value>()?;
    assert_eq!(page["has_more"], false);
    assert_eq!(page["data"][0]["id"], id);
    let historical = app
        .call(
            http::Request::get("/v1/images/batches?to=2000-01-01")
                .header("authorization", "Bearer image-caller")
                .body(Body::empty())?,
        )
        .await?;
    historical.assert_ok();
    assert_eq!(historical.try_json::<Value>()?["data"], json!([]));
    let denied = app
        .call(
            http::Request::get("/v1/images/batches")
                .header("authorization", "Bearer text-caller")
                .body(Body::empty())?,
        )
        .await?
        .try_json::<Value>()?;
    assert_eq!(denied["data"], json!([]));
    let path = format!("/v1/images/batches/{id}");
    assert_eq!(
        send(
            &mut app,
            &format!("/v1beta/batches/{id}"),
            Some("image-caller"),
            None
        )
        .await?
        .status(),
        StatusCode::NOT_FOUND
    );
    let denied = app
        .call(
            http::Request::get(&path)
                .header("authorization", "Bearer text-caller")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    let mut reader = tokio::process::Command::new(std::env::current_exe()?)
        .kill_on_drop(true)
        .args(["--ignored", "--exact", "image_batch_read_process_fixture"])
        .env("IMAGE_BATCH_TEST_UPSTREAM", &url)
        .env(
            "IMAGE_BATCH_TEST_DATABASE",
            app.root().join("image-batches.sqlite"),
        )
        .env("IMAGE_BATCH_TEST_ID", id)
        .env("IMAGE_BATCH_TEST_TABLE_PREFIX", &table_prefix)
        .spawn()?;
    assert!(
        timeout(Duration::from_secs(12), reader.wait())
            .await??
            .success()
    );
    for (token, expected) in [
        ("text-caller", StatusCode::NOT_FOUND),
        ("image-caller", StatusCode::CONFLICT),
    ] {
        let response = app
            .call(
                http::Request::delete(&path)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), expected);
    }
    for (token, expected) in [
        ("text-caller", StatusCode::NOT_FOUND),
        ("image-caller", StatusCode::OK),
        ("image-caller", StatusCode::OK),
    ] {
        let response = app
            .call(
                http::Request::post(format!("{path}/cancel"))
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), expected);
        if expected == StatusCode::OK {
            assert_eq!(response.try_json::<Value>()?["status"], "cancelled");
        }
    }
    for (method, expected) in [
        (http::Method::DELETE, StatusCode::NO_CONTENT),
        (http::Method::GET, StatusCode::NOT_FOUND),
        (http::Method::DELETE, StatusCode::NOT_FOUND),
    ] {
        let response = app
            .call(
                http::Request::builder()
                    .method(method)
                    .uri(&path)
                    .header("authorization", "Bearer image-caller")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), expected);
    }
    assert_eq!(
        app.call(keyed(&image_request)?).await?.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.call(delete("text-caller")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    let removed = app.call(delete("image-caller")?).await?;
    removed.assert_ok();
    let removed = removed.try_json::<Value>()?;
    assert_eq!(removed["status"], "output_deleted");
    assert!(removed["output_deleted_at"].is_i64());
    assert_eq!(
        app.call(export("image-caller")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    let repeated = app.call(delete("image-caller")?).await?;
    repeated.assert_ok();
    assert_eq!(
        repeated.try_json::<Value>()?["output_deleted_at"],
        removed["output_deleted_at"]
    );
    let cleaned = app
        .call(
            http::Request::get("/v1/images/batches?status=output_deleted")
                .header("authorization", "Bearer image-caller")
                .body(Body::empty())?,
        )
        .await?;
    cleaned.assert_ok();
    let cleaned = cleaned.try_json::<Value>()?;
    assert_eq!(cleaned["data"].as_array().unwrap().len(), 1);
    assert_eq!(cleaned["data"][0]["id"], second_id);
    assert_eq!(cleaned["data"][0]["status"], "output_deleted");
    let retried = app
        .call(
            http::Request::post("/v1/images/batches")
                .header("authorization", "Bearer image-caller")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"model":"public-image","parent_batch_id":second_id,
            "items":[{"custom_id":"triangle","prompt":"A triangle"}]})
                    .to_string(),
                ))?,
        )
        .await?;
    retried.assert_ok();
    let retried = retried.try_json::<Value>()?;
    assert_eq!(retried["parent_batch_id"], id);
    assert_eq!(retried["item_count"], 1);
    assert_ne!(retried["id"], second_id);
    assert_eq!(
        app.call(delete_record()?).await?.status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.call(export("image-caller")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    fixture.await??;
    Ok(())
}

fn config(_: &std::path::Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut gateway = openrust_ai_gateway::default_config(env)?;
    gateway["models"] = json!({"public-gemini":{"provider":"gemini","model":"private.gemini"}});
    gateway["keys"] = json!({"caller":{"key_env":"CALLER_KEY","models":["public-gemini"]}});
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
        ("ai_gateway".into(), gateway),
    ]))
}

async fn send(
    app: &mut TestApp,
    path: &str,
    key: Option<&str>,
    body: Option<Value>,
) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
    let mut request = http::Request::builder().uri(path);
    if let Some(key) = key {
        request = request.header("x-goog-api-key", key);
    }
    let request = if let Some(body) = body {
        request
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?
    } else {
        request.body(Body::empty())?
    };
    app.call(request).await
}

#[tokio::test]
async fn gemini_sdk_and_google_native_routes() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/google/v1beta", listener.local_addr()?);
    let fixture = tokio::spawn(async move {
        let text = json!({
            "modelVersion":"private.gemini",
            "candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"内容"}]}}],
            "usageMetadata":{"promptTokenCount":8, "candidatesTokenCount":2}
        });
        let mut structured = text.clone();
        structured["candidates"][0]["content"]["parts"][0]["text"] =
            json!({"a":"b"}).to_string().into();
        let structured = structured.to_string();
        let content = text.to_string();
        let sse = [
            json!({"modelVersion":"private.gemini","candidates":[{"content":{"parts":[{"text":"内"}]}}]}),
            json!({"modelVersion":"private.gemini","candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"容"}]}}], "usageMetadata":{"promptTokenCount":8,"candidatesTokenCount":2}})
        ].map(|value| format!("data: {value}\n\n")).join("");
        let tool_part = json!({
            "functionCall":{"id":"call_fixture","name":"lookup","args":{"item":"demo"}},
            "thoughtSignature":"c2lnbmF0dXJl"
        });
        let tool_frame = json!({
            "modelVersion":"private.gemini",
            "candidates":[{"finishReason":"STOP","content":{"role":"model","parts":[tool_part]}}],
            "usageMetadata":{"promptTokenCount":8,"candidatesTokenCount":2,"thoughtsTokenCount":1}
        });
        for (path, kind, payload) in [
            ("/google/v1beta/models/private.gemini:generateContent", "application/json", content.clone()),
            ("/google/v1beta/models/private.gemini:streamGenerateContent?alt=sse", "text/event-stream", sse.clone()),
            ("/google/v1beta/models/private.gemini:generateContent", "application/json", structured.clone()),
            ("/google/v1beta/models", "application/json", json!({"models":[{"name":"models/private.gemini","displayName":"Private Gemini"}],"nextPageToken":"two"}).to_string()),
            ("/google/v1beta/models?pageToken=two", "application/json", json!({"models":[{"name":"models/second"}]}).to_string()),
            ("/google/v1beta/models/private.gemini:generateContent", "application/json", content),
            ("/google/v1beta/models/private.gemini:streamGenerateContent?alt=sse", "text/event-stream", sse.clone()),
            ("/google/v1beta/models/private.gemini:streamGenerateContent?alt=sse", "text/event-stream", sse),
            ("/google/v1beta/models/private.gemini:countTokens", "application/json", json!({"totalTokens":8}).to_string()),
            ("/google/v1beta/models/private.gemini:streamGenerateContent?alt=sse", "text/event-stream", format!("data: {tool_frame}\n\n")),
            ("/google/v1beta/models/private.gemini:generateContent", "application/json", structured.clone()),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            let method = if path.contains(":") { "POST" } else { "GET" };
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut headers = BTreeMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" { break; }
                let (key, value) = line.split_once(':').unwrap();
                headers.insert(key.to_ascii_lowercase(), value.trim().to_owned());
            }
            assert_eq!(headers["x-goog-api-key"], "server-gemini");
            assert!(!headers.contains_key("authorization"));
            if method == "POST" {
                let mut body = vec![0; headers["content-length"].parse().unwrap()];
                socket.read_exact(&mut body).await.unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let contents = body["contents"].as_array().unwrap();
                assert_eq!(contents.last().unwrap()["parts"].as_array().unwrap().last().unwrap()["text"], "Hi.");
                if body.get("systemInstruction").is_some() {
                    assert_eq!(contents[0], json!({"role":"user","parts":[{"text":"Earlier"}]}));
                    assert_eq!(contents[1], json!({"role":"model","parts":[{"text":"Earlier reply"}]}));
                }
                if payload == structured {
                    assert_eq!(body["generationConfig"]["responseMimeType"], "application/json");
                    assert_eq!(body["generationConfig"]["responseJsonSchema"]["properties"]["a"]["type"], "string");
                }
                if body["tools"].is_array() {
                    assert_eq!(body["tools"][0]["functionDeclarations"][0]["name"], "lookup");
                    if payload == structured {
                        assert_eq!(contents[1]["parts"][0], tool_part);
                        assert_eq!(contents[2]["parts"][0]["functionResponse"]["id"], "call_fixture");
                    }
                }
                assert!(body.get("model").is_none());
            }
            let headers = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", payload.len());
            socket.get_mut().write_all(headers.as_bytes()).await.unwrap();
            socket.get_mut().write_all(payload.as_bytes()).await.unwrap();
        }
    });
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder
            .with_providers(providers)
            .with_config(config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/sdk-gemini", || async {
                    let response = agent("Please reply.")
                        .with_messages([
                            Message::user("Earlier"),
                            Message::assistant("Earlier reply"),
                        ])
                        .prompt("Hi.")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "内容");
                    assert_eq!(response.usage.prompt_tokens, Some(8));
                    Ok::<_, openrust::http::HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/sdk-gemini-stream", || async {
                    Ok::<_, openrust::http::HttpError>(
                        agent("").stream("Hi.").await.unwrap().to_response(),
                    )
                })?;
                Route::get("/sdk-gemini-structured", || async {
                    let schema = JsonSchema::object([("a", JsonSchema::string().into())]);
                    let response = agent("").with_schema(schema).prompt("Hi.").await.unwrap();
                    Response::json(StatusCode::OK, response)
                })?;
                Route::get("/sdk-gemini-models", || async {
                    let models = Ai::models(Some("gemini")).await.unwrap();
                    assert!(models.discovery_error.is_none());
                    assert_eq!(models.models[0].name.as_deref(), Some("Private Gemini"));
                    assert_eq!(models.models[1].id, "second");
                    assert!(models.models[0].configured && models.models[0].discovered);
                    Ok::<_, openrust::http::HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nAI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_API_KEY=server-gemini\nGEMINI_MODEL=models/private.gemini\nCALLER_KEY=downstream-gemini\n"
        ),
    )?;
    assert_eq!(app.get("/sdk-gemini").await?.status(), StatusCode::OK);
    let sdk = app.get("/sdk-gemini-stream").await?;
    assert!(std::str::from_utf8(sdk.streamed_content())?.contains("\"completion_tokens\":2"));
    assert_eq!(
        app.get("/sdk-gemini-structured")
            .await?
            .try_json::<Value>()?,
        json!({"a":"b"})
    );
    assert_eq!(
        app.get("/sdk-gemini-models").await?.status(),
        StatusCode::OK
    );
    let key = Some("downstream-gemini");
    for (path, payload) in [
        (
            "/v1/chat/completions",
            json!({"messages":[{"role":"user","content":"Hi."}]}),
        ),
        ("/v1/responses", json!({"input":"Hi."})),
        (
            "/v1/messages",
            json!({"messages":[{"role":"user","content":"Hi."}],"max_tokens":8}),
        ),
    ] {
        for stream in [false, true] {
            let mut payload = payload.clone();
            payload["model"] = "public-gemini".into();
            payload["stream"] = stream.into();
            let auth = if path == "/v1/messages" {
                ("x-api-key", "downstream-gemini")
            } else {
                ("authorization", "Bearer downstream-gemini")
            };
            let request = http::Request::post(path)
                .header(auth.0, auth.1)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))?;
            let rejection = app.call(request).await?;
            assert_eq!(rejection.status(), StatusCode::BAD_REQUEST, "{path}");
            let error = rejection.try_json::<Value>()?;
            if path == "/v1/messages" {
                assert_eq!(error["error"]["type"], "invalid_request_error");
            } else {
                assert_eq!(error["error"]["code"], "unsupported_endpoint");
            }
        }
    }
    let denied = send(&mut app, "/v1beta/models", Some("server-gemini"), None).await?;
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        denied.try_json::<Value>()?["error"]["status"],
        "UNAUTHENTICATED"
    );
    let models = send(&mut app, "/v1beta/models", key, None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(models["models"][0]["name"], "models/public-gemini");
    let model = send(&mut app, "/v1beta/models/public-gemini", key, None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(model["name"], "models/public-gemini");
    let input = json!({"contents":[{"role":"user","parts":[{"text":"Hi."}]}]});
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:generateContent",
        key,
        Some(input.clone()),
    )
    .await?;
    assert_eq!(
        response.try_json::<Value>()?["modelVersion"],
        "public-gemini"
    );
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:streamGenerateContent?alt=sse",
        key,
        Some(input.clone()),
    )
    .await?;
    let text = std::str::from_utf8(response.streamed_content())?;
    assert!(text.contains("public-gemini") && !text.contains("private.gemini"));
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:streamGenerateContent?alt=proto",
        key,
        Some(input.clone()),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:streamGenerateContent",
        key,
        Some(input.clone()),
    )
    .await?;
    let chunks: Vec<Value> = serde_json::from_slice(response.streamed_content())?;
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0]["modelVersion"], "public-gemini");
    assert_eq!(
        chunks[0]["candidates"][0]["content"]["parts"][0]["text"],
        "内"
    );
    assert_eq!(chunks[1]["candidates"][0]["finishReason"], "STOP");
    assert_eq!(chunks[1]["usageMetadata"]["candidatesTokenCount"], 2);
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:countTokens",
        key,
        Some(input),
    )
    .await?;
    assert_eq!(response.try_json::<Value>()?["totalTokens"], 8);
    let mut tools = json!({
        "contents":[{"role":"user","parts":[{"text":"Hi."}]}],
        "tools":[{"functionDeclarations":[{"name":"lookup","parameters":{"type":"object","properties":{"item":{"type":"string"}}}}]}]
    });
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:streamGenerateContent?alt=sse",
        key,
        Some(tools.clone()),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let event = std::str::from_utf8(response.streamed_content())?
        .lines()
        .find_map(|line| line.strip_prefix("data: "))
        .ok_or("缺少 Gemini 工具调用事件")?;
    let event: Value = serde_json::from_str(event)?;
    assert_eq!(event["usageMetadata"]["thoughtsTokenCount"], 1);
    let turn = event["candidates"][0]["content"].clone();
    assert_eq!(turn["parts"][0]["thoughtSignature"], "c2lnbmF0dXJl");
    assert_eq!(turn["parts"][0]["functionCall"]["id"], "call_fixture");
    tools["contents"].as_array_mut().unwrap().extend([
        turn,
        json!({"role":"user","parts":[{"functionResponse":{"id":"call_fixture","name":"lookup","response":{"found":true}}},{"text":"Hi."}]}),
    ]);
    tools["generationConfig"] = json!({
        "responseMimeType":"application/json",
        "responseJsonSchema":{"type":"object","properties":{"a":{"type":"string"}}}
    });
    let response = send(
        &mut app,
        "/v1beta/models/public-gemini:generateContent",
        key,
        Some(tools),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let response = response.try_json::<Value>()?;
    assert_eq!(response["modelVersion"], "public-gemini");
    assert_eq!(
        response["candidates"][0]["content"]["parts"][0]["text"],
        "{\"a\":\"b\"}"
    );
    fixture.await?;
    Ok(())
}
