use std::{error::Error, time::Duration};

use openrust::{
    http::{Body, StatusCode},
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn vertex_image_batch_submission_is_owned_by_its_gateway_key()
-> Result<(), Box<dyn Error + Send + Sync>> {
    exercise_vertex_image_batch(false).await
}

#[tokio::test]
async fn vertex_image_batch_cancellation_settles_completed_images()
-> Result<(), Box<dyn Error + Send + Sync>> {
    exercise_vertex_image_batch(true).await
}

async fn exercise_vertex_image_batch(
    cancel_with_completed_image: bool,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    const JOB: &str = "projects/fixture-project/locations/us-central1/batchPredictionJobs/42";
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    let service = tokio::spawn(async move {
        let mut output = String::new();
        let job_path = format!("/v1/{JOB}");
        let cancel_path = format!("{job_path}:cancel");
        let mut requests: Vec<(&str, &str)> = vec![
            (
                "POST",
                "/upload/storage/v1/b/fixture-bucket/o?uploadType=media&name=images%2F",
            ),
            (
                "POST",
                "/v1/projects/fixture-project/locations/us-central1/batchPredictionJobs",
            ),
            ("GET", &job_path),
            ("GET", &job_path),
            ("GET", &job_path),
            ("GET", &job_path),
            ("POST", &cancel_path),
            ("GET", &job_path),
            ("GET", &job_path),
            ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
            ("GET", "/storage/v1/b/fixture-bucket/o/images%2F"),
            ("GET", &job_path),
            ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
            ("GET", "/storage/v1/b/fixture-bucket/o/images%2F"),
            ("GET", &job_path),
            ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
            ("DELETE", "/storage/v1/b/fixture-bucket/o/images%2F"),
            ("GET", &job_path),
            ("GET", &job_path),
        ];
        if cancel_with_completed_image {
            requests.truncate(8);
            requests.extend([
                ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
                ("GET", job_path.as_str()),
                ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
                ("GET", job_path.as_str()),
                ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
                ("GET", "/storage/v1/b/fixture-bucket/o/images%2F"),
                ("GET", job_path.as_str()),
            ]);
        } else {
            let read_results = [
                ("GET", job_path.as_str()),
                ("GET", "/storage/v1/b/fixture-bucket/o?prefix=images%2F"),
                ("GET", "/storage/v1/b/fixture-bucket/o/images%2F"),
            ];
            requests.splice(11..11, read_results.into_iter().cycle().take(21));
            requests.splice(8..8, read_results.into_iter().take(2));
            requests.insert(8, ("GET", job_path.as_str()));
        }
        for (step, (method, prefix)) in requests.into_iter().enumerate() {
            let (socket, _) = timeout(Duration::from_secs(30), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert!(line.starts_with(&format!("{method} {prefix}")), "{line}");
            let mut headers = std::collections::BTreeMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
            }
            let token = if step < 2 {
                "Bearer vertex-token"
            } else {
                "Bearer rotated-token"
            };
            assert_eq!(headers["authorization"], token);
            let length = headers
                .get("content-length")
                .map(|value| value.parse())
                .transpose()?
                .unwrap_or(0);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if method == "POST" {
                if prefix.starts_with("/upload") {
                    let keys = std::str::from_utf8(&body)?
                        .lines()
                        .map(|line| {
                            serde_json::from_str::<Value>(line)
                                .map(|request| request["key"].clone())
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    assert_eq!(
                        keys,
                        [json!("image.square.square"), json!("image.circle.circle")]
                    );
                } else if !prefix.ends_with(":cancel") {
                    let request: Value = serde_json::from_slice(&body)?;
                    assert_eq!(request["instanceConfig"]["keyField"], "key");
                    output = request["outputConfig"]["gcsDestination"]["outputUriPrefix"]
                        .as_str()
                        .unwrap()
                        .strip_prefix("gs://fixture-bucket/")
                        .unwrap()
                        .to_owned();
                    assert_eq!(
                        request["model"],
                        "publishers/google/models/gemini-3.1-flash-image"
                    );
                    assert!(
                        request["inputConfig"]["gcsSource"]["uris"][0]
                            .as_str()
                            .unwrap()
                            .starts_with("gs://fixture-bucket/images/")
                    );
                }
            }
            let state = if cancel_with_completed_image && step >= 7 {
                "JOB_STATE_CANCELLED"
            } else if !cancel_with_completed_image && step >= 7 {
                "JOB_STATE_SUCCEEDED"
            } else {
                "JOB_STATE_PENDING"
            };
            let body = if (cancel_with_completed_image && matches!(step, 8 | 10))
                || (!cancel_with_completed_image && step == 10)
            {
                json!({"items":[]}).to_string()
            } else if prefix.contains("?prefix=") {
                json!({"items":[{"name":format!("{output}predictions.jsonl")}]}).to_string()
            } else if method == "GET" && prefix.contains("/o/images") {
                let success = json!({"key":"image.square.square","status":"","response":{"candidates":[{"content":{"parts":[
                    {"inlineData":{"mimeType":"image/png","data":PNG}}
                ]}}],"usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":1,"totalTokenCount":3}}})
                .to_string();
                let failure = json!({"key":"image.circle.circle","status":"Bad Request: private fixture","response":{}});
                if cancel_with_completed_image {
                    format!("{success}\n")
                } else if step == 13 {
                    format!("{success}\n{success}\n")
                } else if step == 16 {
                    let mut unrelated: Value = serde_json::from_str(&success)?;
                    unrelated["key"] = "image.other.other".into();
                    format!("{unrelated}\n{failure}\n")
                } else if step == 19 {
                    let missing = json!({"key":"image.circle.circle"});
                    format!("{success}\n{missing}\n")
                } else if step == 22 {
                    let mut success: Value = serde_json::from_str(&success)?;
                    let mut failure = failure;
                    success["metadata"] = json!({"key":"image.circle.circle"});
                    failure["metadata"] = json!({"key":"image.square.square"});
                    format!("{success}\n{failure}\n")
                } else if step == 25 {
                    format!("{failure}\n{success}\n")
                } else {
                    format!("{success}\n{failure}\n")
                }
            } else if state == "JOB_STATE_CANCELLED" {
                json!({"name":JOB,"displayName":"Square","state":state,
                    "completionStats":{"successfulCount":"1","failedCount":"0","incompleteCount":"1"}})
                    .to_string()
            } else {
                json!({"name":JOB,"displayName":"Square","state":state}).to_string()
            };
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    // PostgreSQL 的显式索引名在 schema 内唯一。
    let namespace = format!(
        "vertex_batch_{}_{}",
        std::process::id(),
        if cancel_with_completed_image {
            "cancel"
        } else {
            "submit"
        }
    );
    let create_app = |token: &str,
                      identity: &str,
                      database: Option<&std::path::Path>|
     -> Result<TestApp, Box<dyn Error + Send + Sync>> {
        let app = TestApp::create(|builder| {
            let mut providers = openrust_ai::package_providers();
            providers.extend(openrust_ai_gateway::package_providers());
            builder.with_providers(providers).with_config(|base, env| {
            let mut gateway = openrust_ai_gateway::default_config(env)?;
            gateway["models"] = json!({"image":{"provider":"vertex","model":"gemini-3.1-flash-image",
                "endpoints":["batchGenerateContent"],"gemini_image_batches":true}});
            gateway["keys"] = json!({"a":{"key_env":"KEY_A","models":["image"],"group":"team"},
                "b":{"key_env":"KEY_B","models":["image"]}});
            gateway["groups"]["team"] = json!({"models":["image"],
                "budget":{"currency":"USD","daily_limit":"0.16","max_output_tokens":32}});
            gateway["accounts"]["vertex"]["budget"] =
                json!({"currency":"USD","daily_limit":"0.08","max_output_tokens":32});
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"fixture",
                "upstream":{"vertex":{"gemini-3.1-flash-image":{"currency":"USD",
                    "input":"1","output":"2","batch_image":"0.02","batch_image_max_outputs":2}}},
                "downstream":{"image":{"currency":"USD","input":"1","output":"2","batch_image":"0.04","batch_image_max_outputs":2}}});
            let endpoint = env.get_utf8("VERTEX_URL")?;
            let prefix = if env.get("VERTEX_TEST_CANCEL").is_some() { "vic_" } else { "vib_" };
            let connection = match (env.get("TEST_POSTGRES_URL"),env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => json!({"driver":"pgsql","url":url,
                    "search_path":env.get_utf8("VERTEX_TEST_SCHEMA")?}),
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":prefix}),
                _ => json!({"driver":"sqlite","database":env.get("VERTEX_TEST_DB")
                    .map_or_else(|| base.join("vertex.sqlite"), std::path::PathBuf::from)}),
            };
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai_gateway".into(),gateway),
                ("ai".into(),json!({"providers":{"vertex":{"driver":"vertex","url":endpoint,
                    "storage_url":endpoint,"project":"fixture-project","location":"us-central1",
                    "storage_prefix":"gs://fixture-bucket/images/","key_env":"VERTEX_TOKEN",
                    "credential_identity":env.get_utf8("VERTEX_TEST_IDENTITY")?}}})),
                ("database".into(),json!({"default":"fixture","connections":{"fixture":connection}})),
            ].into())
        })
        })?;
        let mut env = format!(
            "AI_GATEWAY_ENABLED=true\nVERTEX_URL={url}\nVERTEX_TOKEN={token}\nVERTEX_TEST_IDENTITY={identity}\nVERTEX_TEST_SCHEMA={namespace}\nKEY_A=gateway-a\nKEY_B=gateway-b\n"
        );
        if cancel_with_completed_image {
            env.push_str("VERTEX_TEST_CANCEL=true\n");
        }
        if let Some(database) = database {
            env.push_str(&format!(
                "VERTEX_TEST_DB=\"{}\"\n",
                database.display().to_string().replace('\\', "/")
            ));
        }
        std::fs::write(app.root().join(".env.testing"), env)?;
        Ok(app)
    };
    let mut app = create_app("vertex-token", "service-account", None)?;
    app.boot().await?;
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(Some("fixture"))?;
    if db.get_driver_name() == "pgsql" {
        db.unprepared(&format!("CREATE SCHEMA {namespace}")).await?;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let models = app
        .call(
            http::Request::get("/v1/images/batches/models")
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(models.try_json::<Value>()?["data"][0]["provider"], "vertex");
    let submit = || {
        http::Request::post("/v1/images/batches")
            .header("authorization", "Bearer gateway-a")
            .header("content-type", "application/json")
            .header("idempotency-key", "fixture-vertex-batch")
            .body(Body::from(
                json!({"provider":"vertex","model":"image","task_name":"Square",
            "items":[{"custom_id":"square","prompt":"A square"},{"custom_id":"circle","prompt":"A circle"}]})
                .to_string(),
            ))
    };
    let accepted = app.call(submit()?).await?;
    accepted.assert_ok();
    let batch = accepted.try_json::<Value>()?;
    assert_eq!(batch["provider"], "vertex");
    assert!(batch["settled_at"].is_null());
    assert!(batch["actual_cost"].is_null());
    assert_eq!(batch["estimated_cost"], "0.08");
    assert_eq!(batch["hold_amount"], "0.16");
    assert_eq!(batch["currency"], "USD");
    let mut competing = submit()?;
    competing.headers_mut().insert(
        "idempotency-key",
        http::HeaderValue::from_static("competing-batch"),
    );
    assert_eq!(
        app.call(competing).await?.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    let path = format!("/v1/images/batches/{}", batch["id"].as_str().unwrap());
    let database = app.root().join("vertex.sqlite");
    let mut wrong_principal = create_app("rotated-token", "another-account", Some(&database))?;
    let denied = wrong_principal
        .call(
            http::Request::get(&path)
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    let _initial_app = app;
    let mut app = create_app("rotated-token", "service-account", Some(&database))?;
    for (token, status) in [
        ("gateway-b", StatusCode::NOT_FOUND),
        ("gateway-a", StatusCode::OK),
    ] {
        let response = app
            .call(
                http::Request::get(&path)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), status);
        if status == StatusCode::OK {
            assert_eq!(response.try_json::<Value>()?, batch);
        }
    }
    let repeated = app.call(submit()?).await?;
    repeated.assert_ok();
    assert_eq!(repeated.try_json::<Value>()?, batch);
    let list = app
        .call(
            http::Request::get("/v1/images/batches")
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    list.assert_ok();
    assert_eq!(list.try_json::<Value>()?["data"], json!([batch]));
    let cancel = || {
        http::Request::post(format!("{path}/cancel"))
            .header("authorization", "Bearer gateway-a")
            .body(Body::empty())
    };
    let cancelled = app.call(cancel()?).await?;
    cancelled.assert_ok();
    let cancelled = cancelled.try_json::<Value>()?;
    if cancel_with_completed_image {
        assert_eq!(cancelled["status"], "cancelled");
        assert!(cancelled["settled_at"].is_null());
        assert!(cancelled["actual_cost"].is_null());
        let delete = app
            .call(
                http::Request::delete(&path)
                    .header("authorization", "Bearer gateway-a")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(delete.status(), StatusCode::CONFLICT);
        let hold = app.artisan(["ai:gateway:budget:show", "team"]).await;
        hold.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&hold.stdout)?["reserved"],
            "0.16"
        );
        let settled = app.call(cancel()?).await?;
        settled.assert_ok();
        let settled = settled.try_json::<Value>()?;
        assert_eq!(settled["status"], "cancelled");
        assert_eq!(settled["success_count"], 1);
        assert_eq!(settled["actual_cost"], "0.04");
        assert!(settled["settled_at"].is_i64());
        let repeated = app.call(cancel()?).await?;
        repeated.assert_ok();
        assert_eq!(repeated.try_json::<Value>()?, settled);
        for (name, flag, expected) in [
            ("team", None, "0.04"),
            ("vertex", Some("--account"), "0.02"),
        ] {
            let arguments = ["ai:gateway:budget:show", name].into_iter().chain(flag);
            let budget = app.artisan(arguments).await;
            budget.assert_successful();
            let budget: Value = serde_json::from_str(&budget.stdout)?;
            assert_eq!(budget["reserved"], "0");
            assert_eq!(budget["booked_within_limit"], expected);
        }
        service.await??;
        return Ok(());
    }
    assert_eq!(cancelled["status"], "completed");
    let pending_delete = app
        .call(
            http::Request::delete(&path)
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(pending_delete.status(), StatusCode::CONFLICT);
    assert_eq!(
        pending_delete.try_json::<Value>()?["error"]["code"],
        "batch_usage_pending"
    );
    let cleanup = |key: &str| {
        http::Request::delete(format!("{path}/outputs"))
            .header("authorization", format!("Bearer {key}"))
            .body(Body::empty())
    };
    let pending = app.call(cleanup("gateway-a")?).await?;
    assert_eq!(pending.status(), StatusCode::CONFLICT);
    assert_eq!(
        pending.try_json::<Value>()?["error"]["code"],
        "batch_usage_pending"
    );
    for _ in 0..4 {
        let invalid = app
            .call(
                http::Request::get(format!("{path}/items/square/content"))
                    .header("authorization", "Bearer gateway-a")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(invalid.status(), StatusCode::BAD_GATEWAY);
        for (name, flag, reserved) in [
            ("team", None, "0.16"),
            ("vertex", Some("--account"), "0.08"),
        ] {
            let budget = app
                .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
                .await;
            budget.assert_successful();
            let budget: Value = serde_json::from_str(&budget.stdout)?;
            assert_eq!(budget["reserved"], reserved);
            assert_eq!(budget["booked_within_limit"], "0");
        }
    }
    let result = app
        .call(
            http::Request::get(format!("{path}/items/square/content"))
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    result.assert_ok();
    assert_eq!(result.body(), &openrust::support::Str::from_base64(PNG)?);
    let items = |query: &str, token: &str| {
        http::Request::get(format!("{path}/items{query}"))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
    };
    assert_eq!(
        app.call(items("?limit=1", "gateway-b")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    let first = app.call(items("?limit=1", "gateway-a")?).await?;
    first.assert_ok();
    let first = first.try_json::<Value>()?;
    assert_eq!(first["has_more"], true);
    assert_eq!(first["data"].as_array().unwrap().len(), 1);
    assert_eq!(first["data"][0]["custom_id"], "square");
    assert_eq!(first["data"][0]["status"], "succeeded");
    assert_eq!(first["data"][0]["image_count"], 1);
    assert_eq!(first["data"][0]["mime_type"], "image/png");
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = app
        .call(items(&format!("?limit=1&cursor={cursor}"), "gateway-a")?)
        .await?;
    second.assert_ok();
    let second = second.try_json::<Value>()?;
    assert_eq!(second["has_more"], false);
    assert!(second["next_cursor"].is_null());
    assert_eq!(second["data"].as_array().unwrap().len(), 1);
    assert_eq!(second["data"][0]["custom_id"], "circle");
    assert_eq!(second["data"][0]["status"], "failed");
    assert_eq!(second["data"][0]["image_count"], 0);
    assert_eq!(
        second["data"][0]["error"]["code"],
        "image_batch_item_failed"
    );
    let failed = app
        .call(items("?status=failed&limit=1", "gateway-a")?)
        .await?;
    failed.assert_ok();
    assert_eq!(failed.try_json::<Value>()?, second);
    let export = app
        .call(
            http::Request::get(format!("{path}/download"))
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    export.assert_ok();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(export.body()))?;
    let manifest: Value = serde_json::from_reader(archive.by_name("manifest.json")?)?;
    assert_eq!(manifest["files"][0]["custom_id"], "square");
    let mut file = archive.by_name(manifest["files"][0]["filename"].as_str().unwrap())?;
    let mut png = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut png)?;
    assert_eq!(png, openrust::support::Str::from_base64(PNG)?);
    assert_eq!(
        app.call(cleanup("gateway-b")?).await?.status(),
        StatusCode::NOT_FOUND
    );
    let cleaned = app.call(cleanup("gateway-a")?).await?;
    cleaned.assert_ok();
    let cleaned = cleaned.try_json::<Value>()?;
    assert_eq!(cleaned["status"], "output_deleted");
    assert!(cleaned["output_deleted_at"].is_i64());
    assert!(cleaned["settled_at"].is_i64());
    assert_eq!(cleaned["actual_cost"], "0.04");
    assert_eq!(cleaned["hold_amount"], "0.16");
    assert_eq!(cleaned["estimated_cost"], "0.08");
    let budget = app.artisan(["ai:gateway:budget:show", "team"]).await;
    budget.assert_successful();
    let budget: Value = serde_json::from_str(&budget.stdout)?;
    assert_eq!(budget["reserved"], "0");
    assert_eq!(budget["booked_within_limit"], "0.04");
    let account = app
        .artisan(["ai:gateway:budget:show", "vertex", "--account"])
        .await;
    account.assert_successful();
    let account: Value = serde_json::from_str(&account.stdout)?;
    assert_eq!(account["reserved"], "0.08");
    assert_eq!(account["booked_within_limit"], "0");
    let repeated = app.call(cleanup("gateway-a")?).await?;
    repeated.assert_ok();
    assert_eq!(repeated.try_json::<Value>()?, cleaned);
    assert_eq!(
        app.call(
            http::Request::get(format!("{path}/download"))
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?
        )
        .await?
        .status(),
        StatusCode::NOT_FOUND
    );
    let deleted = app
        .call(
            http::Request::delete(&path)
                .header("authorization", "Bearer gateway-a")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    service.await??;
    Ok(())
}
