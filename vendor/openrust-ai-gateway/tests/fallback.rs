use std::{collections::BTreeMap, error::Error, fs, path::Path, sync::Arc, time::Duration};

use openrust::{
    config::{ConfigError, Environment},
    contracts::http::Kernel as _,
    http::{Body, StatusCode},
    testing::{TestApp, TestResponse},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinHandle,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn config(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut gateway = openrust_ai_gateway::default_config(env)?;
    gateway["models"] = json!({"public":{
        "provider":"deepseek","model":"primary","endpoints":["chat/completions"],
        "fallbacks":[{"provider":"openai","model":"backup"}],
    }});
    gateway["keys"] =
        json!({"caller":{"key_env":"CALLER_KEY","models":["public"],"requests_per_minute":5}});
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
        ("ai_gateway".into(), gateway),
        (
            "cache".into(),
            json!({"default":"array","stores":{"array":{"driver":"array"}}}),
        ),
        (
            "logging".into(),
            json!({"default":"calls","channels":{"calls":{"driver":"single","path":"calls.log","formatter":"json"}}}),
        ),
    ]))
}

async fn fixture(
    token: &'static str,
    model: &'static str,
    replies: Vec<(&'static str, &'static str, &'static str)>,
) -> (String, JoinHandle<()>) {
    fixture_with_headers(token, model, replies, "").await
}

async fn fixture_with_headers(
    token: &'static str,
    model: &'static str,
    replies: Vec<(&'static str, &'static str, &'static str)>,
    additional_headers: &'static str,
) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/test/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        for (status, kind, payload) in replies {
            let (socket, _) = timeout(Duration::from_secs(30), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), "POST /test/v1/chat/completions HTTP/1.1");
            let mut headers = BTreeMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                headers.insert(key.to_ascii_lowercase(), value.trim().to_owned());
            }
            assert_eq!(headers["authorization"], format!("Bearer {token}"));
            let mut body = vec![0; headers["content-length"].parse().unwrap()];
            socket.read_exact(&mut body).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], model);
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{additional_headers}\r\n",
                payload.len()
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket
                .get_mut()
                .write_all(payload.as_bytes())
                .await
                .unwrap();
        }
    });
    (url, server)
}

async fn send(
    app: &mut TestApp,
    payload: Value,
) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
    app.call(
        http::Request::post("/v1/chat/completions")
            .header("authorization", "Bearer caller-fixture")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string()))?,
    )
    .await
}

#[tokio::test]
async fn xai_credential_rejection_obeys_account_policy() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new()
        .route(
            "/xai/v1/responses",
            axum::routing::post(|bytes: axum::body::Bytes| async move {
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(request["model"], "grok-fixture");
                let diagnostic = if request["input"] == "invalid" {
                    "Invalid parameter: upstream detail"
                } else {
                    "Incorrect API key: upstream detail"
                };
                (
                    http::StatusCode::BAD_REQUEST,
                    [(http::header::CONTENT_TYPE, "application/json")],
                    json!({"error":diagnostic}).to_string(),
                )
            }),
        )
        .route(
            "/backup/v1/responses",
            axum::routing::post(|bytes: axum::body::Bytes| async move {
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(request["model"], "fallback-fixture");
                assert_eq!(request["input"], "auth");
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    r#"{"model":"fallback-fixture","status":"completed","output":[]}"#,
                )
            }),
        );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    for enabled in [false, true] {
        let mut app = TestApp::create(|builder| {
            let mut providers = openrust_ai::package_providers();
            providers.extend(openrust_ai_gateway::package_providers());
            builder.with_providers(providers).with_config(|base, env| {
                let mut values = config(base, env)?;
                let gateway = values.get_mut("ai_gateway").unwrap();
                gateway["models"]["public"] = json!({
                    "provider":"xai","model":"grok-fixture","endpoints":["responses"],
                    "fallbacks":[{"provider":"openai","model":"fallback-fixture"}]
                });
                gateway["models"]["xai-only"] = json!({
                    "provider":"xai","model":"grok-fixture","endpoints":["responses"]
                });
                gateway["keys"]["caller"]["models"] = json!(["public", "xai-only"]);
                if env.get("XAI_FALLBACK_FIXTURE") == Some("true") {
                    gateway["accounts"]["xai"] =
                        json!({"fallback_on_unauthorized":true,"cooldown_seconds":30});
                }
                Ok(values)
            })
        })?;
        fs::write(
            app.root().join(".env.testing"),
            format!(
                "AI_GATEWAY_ENABLED=true\nXAI_URL=http://{address}/xai/v1\nXAI_API_KEY=fixture-xai\nOPENAI_URL=http://{address}/backup/v1\nOPENAI_API_KEY=fixture-openai\nCALLER_KEY=caller-fixture\nXAI_FALLBACK_FIXTURE={enabled}\n"
            ),
        )?;
        for input in ["invalid", "auth"] {
            let req = http::Request::post("/v1/responses")
                .header("authorization", "Bearer caller-fixture")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"model":"public","input":input}).to_string(),
                ))?;
            let response = app.call(req).await?;
            if enabled && input == "auth" {
                response.assert_ok();
                assert_eq!(response.try_json::<Value>()?["model"], "public");
            } else {
                assert_eq!(response.status(), StatusCode::BAD_REQUEST);
                assert!(
                    !response
                        .try_json::<Value>()?
                        .to_string()
                        .contains("upstream detail")
                );
            }
        }
        if enabled {
            let response = app
                .call(
                    http::Request::post("/v1/responses")
                        .header("authorization", "Bearer caller-fixture")
                        .header("content-type", "application/json")
                        .body(Body::from(
                            json!({"model":"xai-only","input":"auth"}).to_string(),
                        ))?,
                )
                .await?;
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(
                response.try_json::<Value>()?["error"]["code"],
                "upstream_unavailable"
            );
            let remaining: u32 = response.headers()["retry-after"].to_str()?.parse()?;
            assert!((1..=30).contains(&remaining));
        }
        let log = fs::read_to_string(app.root().join("calls.log"))?;
        let rows: Vec<Value> = log
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()?;
        assert_eq!(rows.len(), if enabled { 3 } else { 2 });
        assert_eq!(rows[1]["context"]["status"], 400);
        if enabled {
            assert_eq!(rows[2]["context"]["provider"], "openai");
            assert_eq!(
                rows[1]["context"]["request_id"],
                rows[2]["context"]["request_id"]
            );
        }
    }
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn anthropic_low_balance_switches_without_retrying_other_bad_requests() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/messages",
        axum::routing::post(|headers: http::HeaderMap, body: axum::body::Bytes| async move {
            assert_eq!(headers["x-api-key"], "anthropic-primary-key");
            let body: Value = serde_json::from_slice(&body).unwrap();
            let detail = match body["messages"][0]["content"][0]["text"].as_str()
                .or_else(|| body["messages"][0]["content"].as_str()) {
                Some("balance") => "Your credit balance is too low to access the Anthropic API.",
                Some("invalid") => "Insufficient permissions for this field.",
                request => panic!("未知夹具输入：{request:?}"),
            };
            (
                http::StatusCode::BAD_REQUEST,
                [(http::header::CONTENT_TYPE, "application/json")],
                json!({"type":"error","error":{"type":"invalid_request_error","message":detail}}).to_string(),
            )
        }),
    );
    let primary = tokio::spawn(async move { axum::serve(listener, router).await });
    let (backup, backup_requests) = fixture("backup-key", "backup", vec![(
        "200 OK",
        "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"fallback"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#,
    )]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            values.get_mut("ai_gateway").unwrap()["models"]["public"] = json!({
                "provider":"anthropic", "model":"primary", "endpoints":["chat/completions"],
                "fallbacks":[{"provider":"openai","model":"backup"}]
            });
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nANTHROPIC_URL=http://{address}/v1\nANTHROPIC_API_KEY=anthropic-primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let response = send(
        &mut app,
        json!({"model":"public","messages":[{"role":"user","content":"balance"}]}),
    )
    .await?;
    response.assert_ok();
    assert_eq!(
        response.try_json::<Value>()?["choices"][0]["message"]["content"],
        "fallback"
    );
    let response = send(
        &mut app,
        json!({"model":"public","messages":[{"role":"user","content":"invalid"}]}),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let error = response.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "upstream_error");
    assert!(!error.to_string().contains("Insufficient permissions"));
    backup_requests.await?;
    let log = fs::read_to_string(app.root().join("calls.log"))?;
    let attempts: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[0]["context"]["status"], 400);
    assert_eq!(
        attempts[0]["context"]["request_id"],
        attempts[1]["context"]["request_id"]
    );
    assert_eq!(attempts[1]["context"]["provider"], "openai");
    assert_eq!(attempts[2]["context"]["status"], 400);
    primary.abort();
    Ok(())
}

#[tokio::test]
async fn upstream_payment_required_switches_only_replayable_requests() -> TestResult {
    let no_credit = (
        "402 Payment Required",
        "application/json",
        r#"{"error":{"message":"private account balance"}}"#,
    );
    let (primary, primary_requests) = fixture("primary-key", "primary", vec![no_credit; 2]).await;
    let (backup, backup_requests) = fixture("backup-key", "backup", vec![(
        "200 OK", "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"fallback"}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#,
    )]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(config)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let mut payload = json!({"model":"public","messages":[{"role":"user","content":"hello"}]});
    let response = send(&mut app, payload.clone()).await?;
    response.assert_ok();
    assert_eq!(
        response.try_json::<Value>()?["choices"][0]["message"]["content"],
        "fallback"
    );
    payload["tools"] = json!([{"type":"function","function":{"name":"lookup"}}]);
    let response = send(&mut app, payload).await?;
    assert_eq!(response.status(), StatusCode::PAYMENT_REQUIRED);
    let error = response.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "upstream_error");
    assert!(!error.to_string().contains("private account balance"));

    primary_requests.await?;
    backup_requests.await?;
    let log = fs::read_to_string(app.root().join("calls.log"))?;
    let attempts: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(attempts.len(), 3);
    let first = &attempts[0]["context"];
    let second = &attempts[1]["context"];
    let third = &attempts[2]["context"];
    assert_eq!(first["request_id"], second["request_id"]);
    assert_ne!(first["request_id"], third["request_id"]);
    assert_eq!(first["status"], 402);
    assert_eq!(first["outcome"], "upstream_error");
    assert_eq!(second["provider"], "openai");
    assert_eq!(second["input_tokens"], 5);
    assert_eq!(third["status"], 402);
    Ok(())
}

#[tokio::test]
async fn groq_flex_capacity_only_falls_back_for_groq_connections() -> TestResult {
    let capacity = (
        "498 Flex Tier Capacity Exceeded",
        "application/json",
        r#"{"error":{"message":"unpublished capacity diagnostic"}}"#,
    );
    let (groq, groq_requests) = fixture("groq-fixture", "primary", vec![capacity; 3]).await;
    let (deepseek, deepseek_requests) =
        fixture("deepseek-fixture", "primary", vec![capacity]).await;
    let (backup, backup_requests) = fixture("backup-fixture", "backup", vec![
        ("200 OK", "application/json", r#"{"model":"backup","choices":[{"message":{"content":"fallback"}}]}"#),
        ("200 OK", "text/event-stream", "data: {\"model\":\"backup\",\"choices\":[{\"delta\":{\"content\":\"fallback stream\"}}]}\n\ndata: [DONE]\n\n"),
    ]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["models"]["groq-fallback"] = gateway["models"]["public"].clone();
            gateway["models"]["groq-fallback"]["provider"] = "groq".into();
            gateway["models"]["groq-only"] = json!({"provider":"groq","model":"primary"});
            gateway["keys"]["caller"]["models"] = json!(["public", "groq-fallback", "groq-only"]);
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nGROQ_URL={groq}\nGROQ_API_KEY=groq-fixture\nDEEPSEEK_URL={deepseek}\nDEEPSEEK_API_KEY=deepseek-fixture\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-fixture\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let mut body = json!({"model":"groq-fallback","messages":[{"role":"user","content":"hello"}]});
    let response = send(&mut app, body.clone()).await?;
    response.assert_ok();
    assert_eq!(
        response.try_json::<Value>()?["choices"][0]["message"]["content"],
        "fallback"
    );
    body["stream"] = true.into();
    let response = send(&mut app, body.clone()).await?;
    response.assert_ok();
    assert!(std::str::from_utf8(response.streamed_content())?.contains("fallback stream"));
    body["stream"] = false.into();
    for model in ["groq-only", "public"] {
        body["model"] = model.into();
        let response = send(&mut app, body.clone()).await?;
        assert_eq!(response.status().as_u16(), 498);
        let error = response.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "upstream_error");
        assert!(
            !error
                .to_string()
                .contains("unpublished capacity diagnostic")
        );
    }
    groq_requests.await?;
    deepseek_requests.await?;
    backup_requests.await?;
    Ok(())
}

#[tokio::test]
async fn sdk_does_not_repeat_an_exhausted_gateway_fallback() -> TestResult {
    sdk_gateway_fallback_billing("503 Service Unavailable", 503, "srf_").await
}

#[tokio::test]
async fn sdk_gateway_fallback_preserves_payment_required_billing() -> TestResult {
    sdk_gateway_fallback_billing("402 Payment Required", 402, "srf_balance_").await
}

async fn sdk_gateway_fallback_billing(
    primary_status: &'static str,
    expected_status: u16,
    prefix: &'static str,
) -> TestResult {
    use openrust::database::Value as SqlValue;

    let unavailable = ("503 Service Unavailable", "application/json", "{}");
    let success = (
        "200 OK",
        "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"backup"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#,
    );
    let primary_failure = (primary_status, "application/json", "{}");
    let (primary, first) = fixture("primary-key", "primary", vec![primary_failure; 2]).await;
    let (backup, second) = fixture_with_headers(
        "backup-key",
        "backup",
        vec![unavailable, success],
        "Retry-After: 0\r\n",
    )
    .await;
    let mut gateway = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut values = config(path, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"fixture",
                "upstream":{
                    "deepseek":{"primary":{"currency":"USD","input":"1","output":"2"}},
                    "openai":{"backup":{"currency":"USD","input":"1","output":"2"}}
                },
                "downstream":{"public":{"currency":"USD","input":"2","output":"3"}}
            });
            let prefix = env.get("FALLBACK_BILLING_PREFIX");
            let database = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => {
                    json!({"driver":"pgsql","url":url,"search_path":prefix})
                }
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":prefix}),
                _ => json!({"driver":"sqlite","database":path.join("sdk-retry.sqlite")}),
            };
            values.insert(
                "database".into(),
                json!({"default":"fixture","connections":{"fixture":database}}),
            );
            Ok(values)
        })
    })?;
    fs::write(
        gateway.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\nFALLBACK_BILLING_PREFIX={prefix}\n"
        ),
    )?;
    gateway.boot().await?;
    let db = gateway
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    if db.get_driver_name() == "pgsql" {
        // 显式命名的索引在同一 schema 内共享名称，两个计费场景需独立迁移。
        db.unprepared(&format!("CREATE SCHEMA {prefix}")).await?;
    }
    gateway
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let mut kernel = gateway.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut sdk = TestApp::create(|builder| {
        use openrust::{foundation::configuration::Routing, support::facades::Route};
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    (
                        "ai".into(),
                        json!({"providers":{"gateway":{
                            "driver":"openai-compatible","url":env.get_utf8("SDK_GATEWAY_URL")?,
                            "key_env":"SDK_GATEWAY_KEY"
                        }}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/run", || async {
                    let provider = openrust_ai::Ai::text_provider(Some("gateway")).unwrap();
                    let result = provider
                        .generate_text(openrust_ai::TextPrompt {
                            instructions: "",
                            prompt: "fixture",
                            model: "public",
                            timeout: Some(Duration::from_secs(15)),
                        })
                        .await;
                    let status = if result.is_ok() {
                        StatusCode::OK
                    } else {
                        StatusCode::BAD_GATEWAY
                    };
                    Ok::<_, openrust::http::HttpError>(openrust::http::Response::new((
                        status,
                        Body::empty(),
                    )))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        sdk.root().join(".env.testing"),
        format!("SDK_GATEWAY_URL=http://{address}/v1\nSDK_GATEWAY_KEY=caller-fixture\n"),
    )?;
    assert_eq!(sdk.get("/run").await?.status(), StatusCode::BAD_GATEWAY);
    sdk.get("/run").await?.assert_ok();
    server.abort();
    first.await?;
    second.await?;
    let calls = fs::read_to_string(gateway.root().join("calls.log"))?;
    let mut rows: Vec<Value> = calls
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    // 同一通道还会写入 HTTP 访问日志，只统计上游调用。
    rows.retain(|row| row["message"] == "ai_gateway.call");
    assert_eq!(rows.len(), 4);
    assert_ne!(
        rows[0]["context"]["request_id"],
        rows[2]["context"]["request_id"]
    );
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 4);
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 8);
    for (pair, backup_outcome) in rows
        .as_chunks::<2>()
        .0
        .iter()
        .zip(["upstream_error", "completed"])
    {
        let request_id = pair[0]["context"]["request_id"].as_str().unwrap();
        assert_eq!(pair[1]["context"]["request_id"], request_id);
        assert_eq!(pair[0]["context"]["status"], expected_status);
        for (provider, outcome) in [("deepseek", "upstream_error"), ("openai", backup_outcome)] {
            let attempt = db
                .table("ai_gateway_usage")
                .r#where("request_id", "=", request_id)
                .r#where("provider", "=", provider)
                .first_row()
                .await?
                .unwrap();
            assert_eq!(attempt.get("outcome"), Some(&outcome.into()));
            let Some(SqlValue::Text(id)) = attempt.get("id") else {
                panic!("用量记录缺少尝试 ID");
            };
            let receivable = db
                .table("ai_gateway_charges")
                .r#where("attempt_id", "=", id.as_str())
                .r#where("direction", "=", "receivable")
                .first_row()
                .await?
                .unwrap();
            let (state, amount) = if outcome == "completed" {
                ("priced", "0.000016")
            } else {
                ("not_billable", "0")
            };
            assert_eq!(receivable.get("state"), Some(&state.into()));
            assert_eq!(receivable.get("amount"), Some(&amount.into()));
            if outcome == "completed" {
                let cost = db
                    .table("ai_gateway_charges")
                    .r#where("attempt_id", "=", id.as_str())
                    .r#where("direction", "=", "cost")
                    .first_row()
                    .await?
                    .unwrap();
                assert_eq!(cost.get("state"), Some(&"priced".into()));
                assert_eq!(cost.get("amount"), Some(&"0.000009".into()));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn chat_error_event_with_done_payload_settles_as_upstream_error() -> TestResult {
    let (primary, upstream) = fixture("primary-key", "primary", vec![(
        "200 OK", "text/event-stream",
        "data: {\"model\":\"primary\",\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\nevent: error\ndata: [DONE]\n\n",
    )]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(config)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={primary}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let response = send(
        &mut app,
        json!({"model":"public","stream":true,"messages":[{"role":"user","content":"hello"}]}),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let body = std::str::from_utf8(response.streamed_content())?;
    assert!(
        body.contains("partial") && body.contains("event: error") && !body.contains("[DONE]"),
        "{body}"
    );
    upstream.await?;
    let logs = fs::read_to_string(app.root().join("calls.log"))?;
    let rows = logs
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let mut calls = rows
        .iter()
        .filter(|row| row["message"] == "ai_gateway.call");
    assert_eq!(
        calls.next().unwrap()["context"]["outcome"],
        "upstream_error"
    );
    assert!(calls.next().is_none());
    Ok(())
}

#[tokio::test]
async fn fallback_is_ordered_and_stops_before_replaying_tools_or_a_started_stream() -> TestResult {
    let (primary, first) = fixture_with_headers("primary-key", "primary", vec![
        ("429 Too Many Requests", "application/json", r#"{"error":{"message":"first credential"}}"#),
        ("400 Bad Request", "application/json", "{}"),
        ("200 OK", "text/event-stream", "data: {\"model\":\"primary\",\"choices\":[{\"delta\":{\"content\":\"starts\"}}]}\n\n"),
        ("429 Too Many Requests", "application/json", "{}"),
        ("503 Service Unavailable", "application/json", "{}"),
    ], "Retry-After: 0\r\n").await;
    let (backup, second) = fixture("backup-key", "backup", vec![
        ("200 OK", "application/json", r#"{"model":"backup","choices":[{"message":{"content":"backup"}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#),
        ("200 OK", "text/event-stream", "data: {\"model\":\"backup\",\"choices\":[{\"delta\":{\"content\":\"fallback stream\"}}]}\n\ndata: [DONE]\n\n"),
    ]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(config)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let mut payload = json!({"model":"public","messages":[{"role":"user","content":"hello"}]});
    let response = send(&mut app, payload.clone()).await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.try_json::<Value>()?["model"], "public");
    assert_eq!(response.try_json::<Value>()?["usage"]["prompt_tokens"], 5);

    let response = send(&mut app, payload.clone()).await?;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    payload["stream"] = true.into();
    let response = send(&mut app, payload.clone()).await?;
    let body = std::str::from_utf8(response.streamed_content())?;
    assert!(body.contains("starts") && body.contains("event: error"));

    let mut tool_request = payload.clone();
    tool_request["tools"] = json!([{"type":"function","function":{"name":"example"}}]);
    let response = send(&mut app, tool_request).await?;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    response
        .assert_header("retry-after", "0")
        .assert_header("x-should-retry", "false");
    assert_eq!(
        response.try_json::<Value>()?["error"]["code"],
        "upstream_error"
    );

    let response = send(&mut app, payload.clone()).await?;
    assert!(std::str::from_utf8(response.streamed_content())?.contains("fallback stream"));
    let response = send(&mut app, payload).await?;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        response.try_json::<Value>()?["error"]["code"],
        "rate_limit_exceeded"
    );

    first.await?;
    second.await?;
    let logs = fs::read_to_string(app.root().join("calls.log"))?;
    let rows: Vec<Value> = logs
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 7);
    assert_eq!(
        rows[0]["context"]["request_id"],
        rows[1]["context"]["request_id"]
    );
    assert_eq!(rows[0]["context"]["provider"], "deepseek");
    assert_eq!(rows[1]["context"]["provider"], "openai");
    assert_eq!(rows[1]["context"]["input_tokens"], 5);
    assert_eq!(rows[3]["context"]["outcome"], "incomplete_stream");
    assert_ne!(
        rows[4]["context"]["request_id"],
        rows[5]["context"]["request_id"]
    );
    assert_eq!(
        rows[5]["context"]["request_id"],
        rows[6]["context"]["request_id"]
    );
    assert!(
        !logs.contains("caller-fixture")
            && !logs.contains("primary-key")
            && !logs.contains("backup-key")
    );
    Ok(())
}

fn cooldown_config(path: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut config = config(path, env)?;
    let gateway = config.get_mut("ai_gateway").unwrap();
    gateway["models"]["second-alias"] = json!({"provider":"deepseek","model":"different"});
    gateway["keys"]["caller"]["models"] = json!(["public", "second-alias"]);
    gateway["accounts"]["deepseek"] = json!({"cooldown_seconds":5});
    Ok(config)
}

#[tokio::test]
async fn account_cooldown_is_shared_across_aliases_and_obeys_retry_after() -> TestResult {
    let (primary, first) = fixture_with_headers(
        "primary-key",
        "primary",
        vec![(
            "429 Too Many Requests",
            "application/json",
            r#"{"error":{"message":"private provider detail"}}"#,
        )],
        "Retry-After: 20\r\n",
    )
    .await;
    let reply = (
        "200 OK",
        "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"backup"}}]}"#,
    );
    let (backup, second) = fixture("backup-key", "backup", vec![reply, reply]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder
            .with_providers(providers)
            .with_config(cooldown_config)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    let mut body = json!({"model":"public","messages":[{"role":"user","content":"hello"}]});
    let first_call = send(&mut app, body.clone()).await?;
    assert_eq!(first_call.status(), StatusCode::OK);
    let fallback = send(&mut app, body.clone()).await?;
    assert_eq!(fallback.status(), StatusCode::OK);
    assert_eq!(
        fallback.try_json::<Value>()?["choices"][0]["message"]["content"],
        "backup"
    );
    body["model"] = "second-alias".into();
    let response = send(&mut app, body).await?;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.try_json::<Value>()?["error"]["code"],
        "upstream_unavailable"
    );
    let seconds = response.headers()["retry-after"].to_str()?.parse::<u64>()?;
    assert!((6..=20).contains(&seconds), "{seconds}");
    first.await?;
    second.await?;
    let logs = fs::read_to_string(app.root().join("calls.log"))?;
    assert_eq!(logs.lines().count(), 3);
    Ok(())
}

fn group_config(path: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut config = config(path, env)?;
    let gateway = config.get_mut("ai_gateway").unwrap();
    gateway["models"]["hidden"] = json!({"provider":"openai","model":"backup"});
    gateway["groups"] = json!({
        "primary-team":{"models":["public"],"providers":["deepseek"]},
        "backup-team":{"models":["public","hidden"],"providers":["openai"]},
    });
    gateway["keys"] = json!({
        "caller":{"key_env":"CALLER_KEY","group":"primary-team"},
        "backup":{"key_env":"BACKUP_CALLER_KEY","group":"backup-team","models":["public"]},
    });
    Ok(config)
}

#[tokio::test]
async fn account_model_grants_and_credential_rejection_filter_targets() -> TestResult {
    let (primary, first) = fixture(
        "primary-key",
        "primary",
        vec![("401 Unauthorized", "application/json", "{}")],
    )
    .await;
    let reply = (
        "200 OK",
        "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"backup"}}]}"#,
    );
    let (backup, second) = fixture("backup-key", "backup", vec![reply, reply, reply]).await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut values = config(path, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["accounts"]["deepseek"] = json!({
                "models":["primary"], "fallback_on_unauthorized":true, "cooldown_seconds":30
            });
            gateway["models"]["other"] = json!({
                "provider":"deepseek","model":"unsubscribed","endpoints":["chat/completions"],
                "fallbacks":[{"provider":"openai","model":"backup"}]
            });
            gateway["keys"]["caller"]["models"] = json!(["other", "public"]);
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            let database = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => {
                    json!({"driver":"pgsql","url":url,"prefix":"agm_","prefix_indexes":true})
                }
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":"agm_"}),
                _ => json!({"driver":"sqlite","database":path.join("account-grants.sqlite")}),
            };
            values.insert(
                "database".into(),
                json!({"default":"fixture","connections":{"fixture":database}}),
            );
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for model in ["other", "public", "public"] {
        let response = send(
            &mut app,
            json!({"model":model,"messages":[{"role":"user","content":"fixture"}]}),
        )
        .await?;
        response.assert_ok();
        assert_eq!(
            response.try_json::<Value>()?["choices"][0]["message"]["content"],
            "backup"
        );
    }
    first.await?;
    second.await?;
    let calls = fs::read_to_string(app.root().join("calls.log"))?;
    assert_eq!(calls.lines().count(), 4);
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("provider", "=", "deepseek")
            .r#where("outcome", "=", "upstream_error")
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("provider", "=", "openai")
            .r#where("outcome", "=", "completed")
            .count_column("*")
            .await?,
        3
    );
    Ok(())
}

#[tokio::test]
async fn gateway_group_filters_catalogue_targets_and_fallbacks() -> TestResult {
    let (primary, first) = fixture(
        "primary-key",
        "primary",
        vec![("429 Too Many Requests", "application/json", "{}")],
    )
    .await;
    let (backup, second) = fixture(
        "backup-key",
        "backup",
        vec![(
            "200 OK",
            "application/json",
            r#"{"model":"backup","choices":[{"message":{"content":"backup only"}}]}"#,
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(group_config)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\nBACKUP_CALLER_KEY=caller-backup\n"
        ),
    )?;
    let first_body = json!({"model":"public","messages":[{"role":"user","content":"hello"}]});
    let blocked = send(&mut app, first_body.clone()).await?;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        blocked.try_json::<Value>()?["error"]["code"],
        "upstream_error"
    );

    for token in ["caller-fixture", "caller-backup"] {
        let listing = app
            .call(
                http::Request::get("/v1/models")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())?,
            )
            .await?;
        let list = listing.try_json::<Value>()?;
        assert_eq!(list["data"].as_array().unwrap().len(), 1);
        assert_eq!(list["data"][0]["id"], "public");
        let hidden = app
            .call(
                http::Request::get("/v1/models/hidden")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(hidden.status(), StatusCode::NOT_FOUND);
    }
    let allowed = app
        .call(
            http::Request::post("/v1/chat/completions")
                .header("authorization", "Bearer caller-backup")
                .header("content-type", "application/json")
                .body(Body::from(first_body.to_string()))?,
        )
        .await?;
    assert_eq!(allowed.status(), StatusCode::OK);
    assert_eq!(
        allowed.try_json::<Value>()?["choices"][0]["message"]["content"],
        "backup only"
    );
    first.await?;
    second.await?;
    let logs = fs::read_to_string(app.root().join("calls.log"))?;
    let calls: Vec<Value> = logs
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["context"]["group"], "primary-team");
    assert_eq!(calls[1]["context"]["group"], "backup-team");
    Ok(())
}

#[tokio::test]
async fn session_affinity_follows_success_and_is_scoped_to_key_and_model() -> TestResult {
    let primary_reply = (
        "200 OK",
        "application/json",
        r#"{"model":"primary","choices":[{"message":{"content":"primary"}}]}"#,
    );
    let backup_reply = (
        "200 OK",
        "application/json",
        r#"{"model":"backup","choices":[{"message":{"content":"backup"}}]}"#,
    );
    let (primary, first) = fixture(
        "primary-key",
        "primary",
        vec![
            ("429 Too Many Requests", "application/json", "{}"),
            primary_reply,
            primary_reply,
            primary_reply,
            primary_reply,
        ],
    )
    .await;
    let (backup, second) = fixture(
        "backup-key",
        "backup",
        vec![
            backup_reply,
            backup_reply,
            ("503 Service Unavailable", "application/json", "{}"),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut configuration = config(path, env)?;
            let gateway = configuration.get_mut("ai_gateway").unwrap();
            gateway["account_session_ttl"] = 60.into();
            gateway["models"]["second"] = gateway["models"]["public"].clone();
            gateway["keys"] = json!({
                "caller":{"key_env":"CALLER_KEY","models":["public","second"]},
                "second":{"key_env":"SECOND_KEY","models":["public"]},
            });
            Ok(configuration)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL={primary}\nDEEPSEEK_API_KEY=primary-key\nOPENAI_URL={backup}\nOPENAI_API_KEY=backup-key\nCALLER_KEY=caller-fixture\nSECOND_KEY=second-fixture\n"
        ),
    )?;
    let request = |key: &str, model: &str, sessions: &[&str]| {
        let mut request = http::Request::post("/v1/chat/completions")
            .header("authorization", format!("Bearer {key}"))
            .header("content-type", "application/json");
        for session in sessions {
            request = request.header("x-session-id", *session);
        }
        request.body(Body::from(
            json!({
                "model":model,
                "messages":[{"role":"user","content":"request"}],
            })
            .to_string(),
        ))
    };
    let invalid = app
        .call(request("caller-fixture", "public", &["case", "other"])?)
        .await?;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        invalid.try_json::<Value>()?["error"]["code"],
        "invalid_session_id"
    );
    let invalid = app
        .call(request("caller-fixture", "public", &["with space"])?)
        .await?;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

    for (key, model, sessions, provider) in [
        ("caller-fixture", "public", &["case"][..], "backup"),
        ("caller-fixture", "public", &["case"], "backup"),
        ("second-fixture", "public", &["case"], "primary"),
        ("caller-fixture", "second", &["case"], "primary"),
        ("caller-fixture", "public", &["case"], "primary"),
        ("caller-fixture", "public", &["case"], "primary"),
    ] {
        let response = app.call(request(key, model, sessions)?).await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.try_json::<Value>()?["choices"][0]["message"]["content"],
            provider
        );
    }
    first.await?;
    second.await?;
    Ok(())
}
