use std::{collections::BTreeMap, error::Error, fs, time::Duration};

use openrust::{
    config::{ConfigError, Environment},
    http::{Body, StatusCode},
    json_schema::JsonSchema,
    testing::{TestApp, TestResponse},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

#[tokio::test]
async fn openai_cost_pull_localizes_upstream_failures() -> TestResult {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust::{
        contracts::{
            container::{BindingResolutionError, Container as _},
            foundation::Application as _,
        },
        http::client::{Error as HttpError, Factory, Response, TransportRequest as Request},
    };

    let files = tempfile::tempdir()?;
    let database = files.path().join("costs.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        concat!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_ADMIN_API_KEY=fixture\n",
            "CALLER_GENERAL=general\nCALLER_LIMITED=limited\nCALLER_OTHER=other\n",
            "BACKGROUND_TEST_PREFIX=ocl_\n",
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    let overrides = app.app().lang_path("vendor/ai-gateway/fr");
    fs::create_dir_all(&overrides)?;
    let french = "Le service de coûts a renvoyé le code :status.";
    let credentials_french = "Les identifiants de coûts sont indisponibles.";
    fs::write(
        overrides.join("errors.json"),
        json!({
            "billing_upstream_status": french,
            "billing_openai_credentials_unreadable": credentials_french,
        })
        .to_string(),
    )?;
    migrate_fixture(&mut app).await?;
    let initialize_calls = Arc::new(AtomicUsize::new(0));
    let observed = initialize_calls.clone();
    app.app().make::<Factory>().await?.fake(move |request: &Request| {
        assert_eq!(request.url().host_str(), Some("api.openai.com"));
        assert_eq!(request.url().path(), "/v1/organization/costs");
        let parameters: BTreeMap<_, _> = request.url().query_pairs().collect();
        let (status, body) = match parameters["project_ids[]"].as_ref() {
            "status" => (StatusCode::TOO_MANY_REQUESTS, "private upstream diagnostic"),
            "invalid" => (StatusCode::OK, "private upstream diagnostic"),
            "cursor" => (StatusCode::OK, r#"{"data":[],"has_more":true,"next_page":null}"#),
            "transport" => {
                return Some(Err(HttpError::ResponseBody(std::io::Error::other(
                    "private upstream diagnostic",
                ))));
            }
            "initialize" => {
                observed.fetch_add(1, Ordering::Relaxed);
                assert!(!parameters.contains_key("page"));
                (
                    StatusCode::OK,
                    r#"{"data":[{"start_time":86400,"end_time":172800,"results":[{"project_id":"initialize","amount":{"currency":"usd","value":0.25}}]}],"has_more":false,"next_page":null}"#,
                )
            }
            project => panic!("意外的测试项目 {project}"),
        };
        Some(Ok(Response::new(status, http::HeaderMap::new(), body)))
    });

    for (revision, locale) in [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant", "sv",
    ]
    .into_iter()
    .enumerate()
    {
        app.app().set_locale(locale).await?;
        let resource_locale = if locale == "sv" { "en" } else { locale };
        let resources: Value = serde_json::from_slice(&fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("lang")
                .join(resource_locale)
                .join("errors.json"),
        )?)?;
        let revision = format!("--revision={}", revision + 1);
        for (project, key) in [
            ("status", "billing_upstream_status"),
            ("invalid", "billing_upstream_invalid"),
            ("cursor", "billing_upstream_cursor_invalid"),
            ("transport", "billing_upstream_fetch_failed"),
        ] {
            let expected = if locale == "fr" && project == "status" {
                french
            } else {
                resources[key].as_str().unwrap()
            };
            let result = app
                .artisan([
                    "ai:gateway:billing:pull-openai",
                    "86400",
                    project,
                    "openai",
                    "--actor=fixture",
                    &revision,
                ])
                .await;
            assert_eq!(result.status, 1, "{locale} {project}");
            assert_eq!(
                result.stderr.trim(),
                expected.replace(":status", "429"),
                "{locale} {project}"
            );
        }
    }
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        76
    );

    let factory = app.app().make::<Factory>().await?;
    app.app()
        .container()
        .bind::<Factory, _>(|_| Err(BindingResolutionError::ScopeClosed))?;
    let initialize = [
        "ai:gateway:billing:pull-openai",
        "86400",
        "initialize",
        "openai",
        "--actor=fixture",
    ];
    let environment = app.app().make::<Environment>().await?;
    app.app()
        .container()
        .bind::<Environment, _>(|_| Err(BindingResolutionError::ScopeClosed))?;
    for (locale, expected) in [
        ("ja", "組織コスト用の認証情報の設定を読み取れませんでした。"),
        ("fr", credentials_french),
        (
            "sv",
            "Unable to read the organization cost credential configuration.",
        ),
    ] {
        app.app().set_locale(locale).await?;
        let rejected = app.artisan(initialize).await;
        assert_eq!(rejected.status, 1);
        assert_eq!(rejected.stderr.trim(), expected);
    }
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        76
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(initialize_calls.load(Ordering::Relaxed), 0);
    app.app().container().instance(environment)?;
    for locale in ["ja", "zh-Hant", "sv"] {
        app.app().set_locale(locale).await?;
        let rejected = app.artisan(initialize).await;
        assert_eq!(rejected.status, 1);
        let expected = match locale {
            "ja" => "組織コストレポートのクライアントを初期化できませんでした。",
            "zh-Hant" => "無法初始化組織報表用戶端",
            _ => "Unable to initialize the organization cost report client.",
        };
        assert_eq!(rejected.stderr.trim(), expected);
    }
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        77
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(initialize_calls.load(Ordering::Relaxed), 0);
    app.app().container().instance(factory)?;
    let recovered = app.artisan(initialize).await;
    recovered.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&recovered.stdout)?["totals"][0]["reported"],
        "0.25"
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        76
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(initialize_calls.load(Ordering::Relaxed), 1);

    let input = files.path().join("manual.json");
    let command = [
        "ai:gateway:billing:import",
        input.to_str().unwrap(),
        "--actor=fixture",
    ];
    let original = json!({
        "source":"manual", "statement_id":"fixture", "revision":1,
        "complete":false, "starts_at":0, "ends_at":1,
    });
    fs::write(&input, original.to_string())?;
    app.artisan(command).await.assert_successful();
    let mut invalid = original.clone();
    invalid["revision"] = json!(0);
    fs::write(&input, invalid.to_string())?;
    app.app().set_locale("ja").await?;
    let rejected = app.artisan(command).await;
    assert_eq!(rejected.status, 1);
    assert_eq!(
        rejected.stderr.trim(),
        "請求書 ID、改訂番号、または対象期間が無効です。"
    );
    let entry = json!({
        "id":"item", "provider":"openai", "upstream_request_id":"request",
        "currency":"USD", "amount":"0.25",
    });
    invalid = original.clone();
    invalid["entries"] = json!([entry, entry]);
    fs::write(&input, invalid.to_string())?;
    let rejected = app.artisan(command).await;
    assert_eq!(rejected.status, 1);
    assert_eq!(
        rejected.stderr.trim(),
        "請求明細が無効または重複しています。"
    );
    invalid = original;
    invalid["complete"] = json!(true);
    fs::write(&input, invalid.to_string())?;
    let rejected = app.artisan(command).await;
    assert_eq!(rejected.status, 1);
    assert_eq!(
        rejected.stderr.trim(),
        "同じ請求書の改訂番号に異なるデータが含まれています。"
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        2
    );

    if db.get_driver_name() == "sqlite" {
        let mut report = json!({
            "source":"manual", "statement_id":"write-check", "revision":1,
            "complete":false, "starts_at":0, "ends_at":1,
            "entries":[entry],
            "totals":[{"id":"usd","provider":"openai","currency":"USD","amount":"0.25"}],
        });
        let tables = [
            "ai_gateway_cost_reports",
            "ai_gateway_cost_evidence",
            "ai_gateway_cost_totals",
            "ai_gateway_cost_uploads",
            "ai_gateway_cost_pages",
        ];
        let mut counts = Vec::new();
        for table in tables {
            counts.push(db.table(table).count_column("*").await?);
        }
        for (table, expected) in [
            (tables[0], "請求書を保存できませんでした。"),
            (tables[1], "請求明細を保存できませんでした。"),
            (tables[2], "請求書の集計項目を保存できませんでした。"),
            (
                tables[3],
                "請求書ページのアップロードを保存できませんでした。",
            ),
            (
                tables[4],
                "請求書ページのアップロードを保存できませんでした。",
            ),
        ] {
            if table == tables[3] || table == tables[4] {
                report["page"] = json!({"number":1,"total":1});
            }
            fs::write(&input, report.to_string())?;
            db.unprepared(&format!(
                "CREATE TRIGGER omit_bill_write BEFORE INSERT ON {table} BEGIN SELECT RAISE(IGNORE); END"
            )).await?;
            let rejected = app.artisan(command).await;
            db.unprepared("DROP TRIGGER omit_bill_write").await?;
            assert_eq!(rejected.status, 1, "{table}");
            assert_eq!(rejected.stderr.trim(), expected, "{table}");
            for (tracked, before) in tables.into_iter().zip(counts.iter()) {
                assert_eq!(
                    db.table(tracked).count_column("*").await?,
                    *before,
                    "{table}: {tracked}"
                );
            }
        }
        app.artisan(command).await.assert_successful();
        for (table, before) in tables.into_iter().zip(counts.iter()) {
            assert_eq!(
                db.table(table).count_column("*").await?,
                *before + 1,
                "{table}"
            );
        }

        for (table, expected) in [
            (tables[1], "請求明細を保存できませんでした。"),
            (tables[2], "請求書の集計項目を保存できませんでした。"),
        ] {
            report["statement_id"] = json!(table);
            fs::write(&input, report.to_string())?;
            let imported = app.artisan(command).await;
            imported.assert_successful();
            let imported: Value = serde_json::from_str(&imported.stdout)?;
            let id = imported["report_id"].as_str().unwrap();
            assert_eq!(
                db.table(table)
                    .r#where("report_id", "=", id)
                    .delete()
                    .await?,
                1
            );
            let rejected = app.artisan(command).await;
            assert_eq!(rejected.status, 1, "{table}");
            assert_eq!(rejected.stderr.trim(), expected, "{table}");
            assert_eq!(
                db.table(table)
                    .r#where("report_id", "=", id)
                    .count_column("*")
                    .await?,
                0
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn openai_cost_pull_retries_a_day_and_imports_corrections() -> TestResult {
    use openrust::http::client::{Factory, Response, TransportRequest as Request};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let files = tempfile::tempdir()?;
    let database = files.path().join("costs.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        "AI_GATEWAY_ENABLED=true\nOPENAI_ADMIN_API_KEY=cost-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nBACKGROUND_TEST_PREFIX=ocp_\n",
    )?;
    let mut app = background_app_with_schedule(&env_file, &database, true)?;
    migrate_fixture(&mut app).await?;
    let factory = app.app().make::<Factory>().await?;
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let cost_pages = move |request: &Request| {
        assert_eq!(request.url().host_str(), Some("api.openai.com"));
        assert_eq!(request.url().path(), "/v1/organization/costs");
        assert_eq!(request.headers()["authorization"], "Bearer cost-fixture");
        let parameters: BTreeMap<_, _> = request.url().query_pairs().collect();
        if parameters
            .get("project_ids[]")
            .is_some_and(|project| project == "proj_schedule")
        {
            return None;
        }
        assert_eq!(parameters["start_time"], "86400");
        assert_eq!(parameters["end_time"], "172800");
        assert_eq!(parameters["bucket_width"], "1d");
        assert_eq!(parameters["project_ids[]"], "proj_fixture");
        assert_eq!(parameters["group_by[]"], "project_id");
        let call = observed.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            parameters.get("page").map(|value| value.as_ref()),
            matches!(call, 1 | 2 | 4 | 6 | 8 | 10 | 12..=14).then_some("next")
        );
        let (status, amount, currency, next) = match call {
            1 => (StatusCode::SERVICE_UNAVAILABLE, "0", "usd", false),
            0 | 3 | 5 => (StatusCode::OK, "1.25001e-1", "usd", true),
            2 | 4 => (StatusCode::OK, "0.02", "eur", false),
            6 => (StatusCode::OK, "0.012", "usd", false),
            7 => (StatusCode::OK, "0.5", "usd", true),
            8 => (StatusCode::BAD_REQUEST, "0", "usd", false),
            9 => (StatusCode::OK, "0.1", "usd", true),
            10 => (StatusCode::OK, "0.2", "usd", false),
            11 => (StatusCode::OK, "0.4", "usd", true),
            12 => (StatusCode::OK, "0.9", "usd", true),
            13 => (StatusCode::OK, "0.9", "usd", false),
            14 => (StatusCode::OK, "0.35", "usd", false),
            15 => (StatusCode::OK, "0.9", "usd", false),
            16 => (StatusCode::OK, "0.7", "usd", false),
            _ => panic!("意外的组织成本请求"),
        };
        let cursor = if next { r#""next""# } else { "null" };
        let project = if call == 13 {
            "proj_unrelated"
        } else {
            "proj_fixture"
        };
        let credit = if call == 14 {
            r#",{"project_id":"proj_fixture","amount":{"currency":"usd","value":-5e-2}}"#
        } else {
            ""
        };
        let body = format!(
            r#"{{"data":[{{"start_time":86400,"end_time":172800,"results":[{{"project_id":"{project}","amount":{{"currency":"{currency}","value":{amount}}}}}{credit}]}}],"has_more":{next},"next_page":{cursor}}}"#
        );
        Some(Ok(Response::new(status, http::HeaderMap::new(), body)))
    };
    factory.fake(cost_pages.clone());
    let run = [
        "ai:gateway:billing:pull-openai",
        "86400",
        "proj_fixture",
        "openai",
        "--actor=fixture",
        "--complete",
    ];
    let failed = app.artisan(run).await;
    assert_ne!(failed.status, 0);
    assert_eq!(
        failed.stderr.trim(),
        "The OpenAI organization costs endpoint returned HTTP 503."
    );
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        1
    );
    drop(db);
    drop(factory);
    drop(app);
    let mut app = background_app_with_schedule(&env_file, &database, true)?;
    app.boot().await?;
    let factory = app.app().make::<Factory>().await?;
    factory.fake(cost_pages);
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    let imported = app.artisan(run).await;
    imported.assert_successful();
    let imported: Value = serde_json::from_str(&imported.stdout)?;
    assert_eq!(imported["complete"], true);
    assert_eq!(imported["totals"].as_array().unwrap().len(), 2);
    assert_eq!(imported["totals"][1]["reported"], "0.125001");
    let replay = app.artisan(run).await;
    replay.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&replay.stdout)?["duplicate"],
        true
    );
    let corrected = app.artisan(run.into_iter().chain(["--revision=2"])).await;
    corrected.assert_successful();
    let corrected: Value = serde_json::from_str(&corrected.stdout)?;
    assert_ne!(corrected["report_id"], imported["report_id"]);
    assert_eq!(corrected["totals"][0]["reported"], "0.137001");
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        2
    );
    assert_eq!(calls.load(Ordering::SeqCst), 7);
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        0
    );
    assert_ne!(
        app.artisan(run.into_iter().chain(["--revision=3"]))
            .await
            .status,
        0
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        2
    );
    let restarted = app
        .artisan(run.into_iter().chain(["--revision=3", "--restart"]))
        .await;
    restarted.assert_successful();
    let restarted: Value = serde_json::from_str(&restarted.stdout)?;
    assert_eq!(restarted["totals"][0]["reported"], "0.3");
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        3
    );
    assert_eq!(calls.load(Ordering::SeqCst), 11);
    let cycle = app.artisan(run.into_iter().chain(["--revision=4"])).await;
    assert_ne!(cycle.status, 0);
    assert_eq!(
        cycle.stderr.trim(),
        "The OpenAI organization cost report pagination cursor is invalid."
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        3
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        1
    );
    let foreign = app.artisan(run.into_iter().chain(["--revision=4"])).await;
    assert_ne!(foreign.status, 0);
    assert_eq!(
        foreign.stderr.trim(),
        "The OpenAI organization cost report contains an invalid time bucket, project, or amount."
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        3
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        1
    );
    let recovered = app.artisan(run.into_iter().chain(["--revision=4"])).await;
    recovered.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&recovered.stdout)?["totals"][0]["reported"],
        "0.7"
    );
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        4
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        0
    );
    assert_eq!(calls.load(Ordering::SeqCst), 15);
    let revision = || run.into_iter().chain(["--revision=4"]);
    for _ in 0..2 {
        let conflict = app.artisan(revision()).await;
        assert_ne!(conflict.status, 0);
        assert_eq!(
            conflict.stderr.trim(),
            "The same bill revision contains different data."
        );
        assert_eq!(calls.load(Ordering::SeqCst), 16);
        assert_eq!(
            db.table("ai_gateway_cost_pull_checkpoints")
                .count_column("*")
                .await?,
            1
        );
    }
    let retry = app.artisan(revision().chain(["--restart"])).await;
    retry.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&retry.stdout)?["duplicate"],
        true
    );
    assert_eq!(calls.load(Ordering::SeqCst), 17);
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .count_column("*")
            .await?,
        4
    );
    assert_eq!(
        db.table("ai_gateway_cost_pull_checkpoints")
            .count_column("*")
            .await?,
        0
    );
    let expected = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs()
        / 86_400
        * 86_400
        - 86_400;
    factory.fake(move |request| {
        let parameters: BTreeMap<_, _> = request.url().query_pairs().collect();
        assert_eq!(parameters["start_time"].parse::<u64>().unwrap(), expected);
        assert_eq!(
            parameters["end_time"].parse::<u64>().unwrap(),
            expected + 86_400
        );
        assert_eq!(parameters["project_ids[]"], "proj_schedule");
        Some(Ok(Response::new(
            StatusCode::OK,
            http::HeaderMap::new(),
            r#"{"data":[],"has_more":false,"next_page":null}"#,
        )))
    });
    app.artisan(["schedule:run"]).await.assert_successful();
    assert_eq!(
        db.table("ai_gateway_cost_reports")
            .r#where("starts_at", "=", expected as i64)
            .r#where("complete", "=", false)
            .count_column("*")
            .await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn realtime_preserves_forwarded_text_and_cumulative_audio_on_disconnect() -> TestResult {
    use axum::extract::ws::{Message, WebSocketUpgrade};
    use axum::response::IntoResponse;
    use futures_util::{SinkExt, StreamExt};
    use openrust::contracts::http::Kernel as _;
    use openrust::http::client::{Factory, WebSocketConfig, WebSocketMessage};
    use std::sync::Arc;

    let upstream_listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream_address = upstream_listener.local_addr()?;
    let connections = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = connections.clone();
    let fixture = axum::Router::new().route(
        "/v1/realtime",
        axum::routing::get(move |ws: WebSocketUpgrade| {
            let connection = observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move {
                if connection == 1 {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                }
                if connection == 2 {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "private upstream diagnostic",
                    )
                        .into_response();
                }
                ws.on_upgrade(move |mut socket| async move {
                    if connection == 3 {
                        let _ = socket.recv().await;
                        let _ = socket.recv().await;
                        return;
                    }
                    for item_type in ["message", "message", "function_call_output", "message"] {
                        let Some(Ok(Message::Text(frame))) = socket.recv().await else {
                            return;
                        };
                        let event: Value = serde_json::from_str(frame.as_str()).unwrap();
                        assert_eq!(event["item"]["type"], item_type);
                    }
                    for seconds in [1, 2, 2, 1] {
                        let event = json!({"type":"response.done","response":{
                        "model":"private-voice","usage":{"billable_audio_seconds":seconds}}});
                        socket
                            .send(Message::Text(event.to_string().into()))
                            .await
                            .unwrap();
                    }
                    socket
                        .send(Message::Text(
                            r#"{"type":"error","error":{"message":"private upstream diagnostic"}}"#
                                .into(),
                        ))
                        .await
                        .unwrap();
                    let _ = socket.recv().await;
                })
            }
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(upstream_listener, fixture).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("realtime.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        format!(
            "AI_GATEWAY_ENABLED=true\nREALTIME_FIXTURE_URL=http://{upstream_address}/v1\nVOICE_KEY=voice-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nBACKGROUND_TEST_PREFIX=xrt_\n"
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let unpriced = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("ja"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice-unpriced"),
            WebSocketConfig::default(),
        )
        .await;
    match unpriced {
        Err(openrust::http::client::Error::Status(response)) => {
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            let error = response.json::<Value>()?;
            assert_eq!(error["error"]["code"], "budget_unbounded");
            assert_eq!(
                error["error"]["message"],
                "現在の予算またはクォータでは Realtime セッションの使用量を予約できません。"
            );
        }
        _ => panic!("未配置费率的实时会话应在出站前被拒绝"),
    }
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 0);
    let mut client = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("ja"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice"),
            WebSocketConfig::default(),
        )
        .await?;
    client
        .send(WebSocketMessage::Text(
            r#"{"type":"unsupported.fixture"}"#.into(),
        ))
        .await?;
    let rejected = timeout(Duration::from_secs(5), client.next())
        .await?
        .unwrap()?;
    let rejected: Value = serde_json::from_str(rejected.to_text()?)?;
    assert_eq!(rejected["error"]["code"], "invalid_realtime_event");
    assert_eq!(
        rejected["error"]["message"],
        "この Realtime イベントまたはリソースは利用できません。"
    );
    for item in [
        json!({"type":"message","content":[{"type":"input_text","text":"one"}]}),
        json!({"type":"message","content":[{"type":"input_audio","audio":"AAAA"}]}),
        json!({"type":"function_call_output","call_id":"tool","output":"{}"}),
        json!({"type":"message","content":[{"type":"input_text","text":"two"}]}),
    ] {
        let event = json!({"type":"conversation.item.create","item":item});
        client
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
    }
    for _ in 0..4 {
        let message = timeout(Duration::from_secs(5), client.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(message.to_text()?)?;
        assert_eq!(event["response"]["model"], "voice");
    }
    let message = timeout(Duration::from_secs(5), client.next())
        .await?
        .unwrap()?;
    let error: Value = serde_json::from_str(message.to_text()?)?;
    assert_eq!(
        error,
        json!({"type":"error","error":{
            "code":"upstream_error",
            "message":"上流サービスが Realtime イベントを拒否しました。"
        }})
    );
    let budget = app.artisan(["ai:gateway:budget:show", "voice"]).await;
    budget.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
        "36.008"
    );
    let concurrent = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("ja"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice"),
            WebSocketConfig::default(),
        )
        .await;
    match concurrent {
        Err(openrust::http::client::Error::Status(response)) => {
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            let error = response.json::<Value>()?;
            assert_eq!(error["error"]["code"], "budget_exceeded");
            assert_eq!(
                error["error"]["message"],
                "グループの予算が不足しています。"
            );
            assert!(response.headers().contains_key(http::header::RETRY_AFTER));
        }
        _ => panic!("并发实时会话应因预算不足而被拒绝"),
    }
    let extra = json!({"type":"conversation.item.create","item":{
        "type":"message","content":[{"type":"input_text","text":"over limit"}]}});
    client
        .send(WebSocketMessage::Text(extra.to_string().into()))
        .await?;
    let message = timeout(Duration::from_secs(5), client.next())
        .await?
        .unwrap()?;
    let error: Value = serde_json::from_str(message.to_text()?)?;
    assert_eq!(error["error"]["code"], "realtime_text_limit");
    assert_eq!(
        error["error"]["message"],
        "Realtime セッションのテキストイベント数が上限に達しました。"
    );
    let usage = app.artisan(["ai:gateway:usage:list"]).await;
    usage.assert_successful();
    let evidence = json!({"forwarded_text_input_events":2,"billable_audio_duration_ms":2000});
    assert_eq!(
        serde_json::from_str::<Value>(&usage.stdout)?["usage"][0]["resource_usage"],
        evidence
    );
    drop(client);
    timeout(Duration::from_secs(5), async {
        loop {
            let usage = app.artisan(["ai:gateway:usage:list"]).await;
            usage.assert_successful();
            let usage: Value = serde_json::from_str(&usage.stdout)?;
            let row = &usage["usage"][0];
            if row["outcome"] == "client_disconnected" {
                assert_eq!(row["resource_usage"], evidence);
                assert_eq!(row["usage_state"], "partial");
                assert_eq!(usage["usage"].as_array().unwrap().len(), 1);
                break Ok::<_, serde_json::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    for (direction, state, amount) in [
        ("receivable", "priced", Some("0.028")),
        ("cost", "awaiting_usage", None),
    ] {
        use openrust::database::Value as DbValue;
        let row = db
            .table("ai_gateway_charges")
            .r#where("direction", "=", direction)
            .first_row()
            .await?
            .expect("缺少实时会话费用记录");
        assert_eq!(row.get("state"), Some(&DbValue::Text(state.into())));
        assert_eq!(
            row.get("amount"),
            Some(&amount.map_or(DbValue::Null, |amount| DbValue::Text(amount.into())))
        );
    }
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 2);
    let budget = app.artisan(["ai:gateway:budget:show", "voice"]).await;
    budget.assert_successful();
    let budget: Value = serde_json::from_str(&budget.stdout)?;
    assert_eq!(budget["reserved"], "0");
    assert_eq!(budget["booked_within_limit"], "0.028");
    let rejected = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("fr"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice"),
            WebSocketConfig::default(),
        )
        .await;
    match rejected {
        Err(openrust::http::client::Error::Status(response)) => {
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            let error = response.json::<Value>()?;
            assert_eq!(error["error"]["code"], "upstream_error");
            assert_eq!(
                error["error"]["message"],
                "Le fournisseur a atteint sa limite de sessions Realtime."
            );
        }
        _ => panic!("第二次出站握手应由上游拒绝"),
    }
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 2);
    let failed = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("fr"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice"),
            WebSocketConfig::default(),
        )
        .await;
    match failed {
        Err(openrust::http::client::Error::Status(response)) => {
            assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
            let error = response.json::<Value>()?;
            assert_eq!(error["error"]["code"], "upstream_error");
            assert_eq!(
                error["error"]["message"],
                "La négociation Realtime avec le fournisseur a échoué."
            );
            assert!(!error.to_string().contains("private upstream diagnostic"));
        }
        _ => panic!("上游握手失败应返回 502"),
    }
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 3);
    let after_rejection = app.artisan(["ai:gateway:budget:show", "voice"]).await;
    after_rejection.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&after_rejection.stdout)?,
        budget
    );
    let factory = app.app().make::<Factory>().await?;
    let inject_timeout = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let pending_timeout = inject_timeout.clone();
    factory.fake(move |request| {
        if request.url().path() == "/v1/realtime"
            && pending_timeout.swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            Some(Err(openrust::http::client::Error::Timeout))
        } else {
            None
        }
    });
    let timed_out = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .with_header(
            http::header::ACCEPT_LANGUAGE,
            http::HeaderValue::from_static("ja"),
        )
        .connect_websocket(
            &format!("ws://{address}/v1/realtime?model=voice"),
            WebSocketConfig::default(),
        )
        .await;
    match timed_out {
        Err(openrust::http::client::Error::Status(response)) => {
            assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
            let error = response.json::<Value>()?;
            assert_eq!(error["error"]["code"], "upstream_timeout");
            assert_eq!(
                error["error"]["message"],
                "上流サービスとの Realtime ハンドシェイクがタイムアウトしました。"
            );
        }
        _ => panic!("上游握手超时应返回 504"),
    }
    assert!(!inject_timeout.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 3);
    let after_timeout = app.artisan(["ai:gateway:budget:show", "voice"]).await;
    after_timeout.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&after_timeout.stdout)?,
        budget
    );
    if db.get_driver_name() == "sqlite" {
        let before = db.table("ai_gateway_usage").count_column("*").await?;
        db.unprepared(concat!(
            "CREATE TRIGGER reject_realtime_admission BEFORE INSERT ON ai_gateway_usage ",
            "BEGIN SELECT RAISE(ABORT, 'private storage diagnostic'); END"
        ))
        .await?;
        let unavailable = Factory::new()?
            .pending_request()
            .with_token("first-caller")
            .with_header(
                http::header::ACCEPT_LANGUAGE,
                http::HeaderValue::from_static("ja"),
            )
            .connect_websocket(
                &format!("ws://{address}/v1/realtime?model=voice"),
                WebSocketConfig::default(),
            )
            .await;
        db.unprepared("DROP TRIGGER reject_realtime_admission")
            .await?;
        match unavailable {
            Err(openrust::http::client::Error::Status(response)) => {
                assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
                assert_eq!(
                    response.json::<Value>()?["error"],
                    json!({
                        "type":"server_error","code":"usage_unavailable","param":null,
                        "message":"Realtime セッションの使用量ストレージは現在利用できません。"
                    })
                );
            }
            _ => panic!("用量登记失败应返回 503"),
        }
        assert_eq!(
            db.table("ai_gateway_usage").count_column("*").await?,
            before
        );
        assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 3);
        let after_storage_failure = app.artisan(["ai:gateway:budget:show", "voice"]).await;
        after_storage_failure.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&after_storage_failure.stdout)?,
            budget
        );

        let mut client = Factory::new()?
            .pending_request()
            .with_token("first-caller")
            .with_header(
                http::header::ACCEPT_LANGUAGE,
                http::HeaderValue::from_static("fr"),
            )
            .connect_websocket(
                &format!("ws://{address}/v1/realtime?model=voice"),
                WebSocketConfig::default(),
            )
            .await?;
        let charges = db.table("ai_gateway_charges").count_column("*").await?;
        db.unprepared(concat!(
            "CREATE TRIGGER reject_realtime_usage BEFORE UPDATE ON ai_gateway_usage ",
            "BEGIN SELECT RAISE(ABORT, 'private storage diagnostic'); END"
        ))
        .await?;
        client
            .send(WebSocketMessage::Text(
                json!({"type":"conversation.item.create","item":{
                    "type":"message","content":[{"type":"input_text","text":"fixture"}]
                }})
                .to_string()
                .into(),
            ))
            .await?;
        let message = timeout(Duration::from_secs(5), client.next())
            .await?
            .unwrap()?;
        let error: Value = serde_json::from_str(message.to_text()?)?;
        assert_eq!(
            error,
            json!({"type":"error","error":{
                "code":"usage_unavailable",
                "message":"Impossible d’enregistrer l’utilisation de la session Realtime."
            }})
        );
        assert!(matches!(
            timeout(Duration::from_secs(5), client.next()).await?,
            Some(Ok(WebSocketMessage::Close(_)))
        ));
        db.unprepared("DROP TRIGGER reject_realtime_usage").await?;
        assert_eq!(
            db.table("ai_gateway_charges").count_column("*").await?,
            charges
        );
        assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 4);
    }
    server.abort();
    upstream.abort();
    Ok(())
}

fn config(_: &std::path::Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut gateway = openrust_ai_gateway::default_config(env)?;
    gateway["models"] = json!({
        "public-chat": {"provider": "deepseek", "model": "private-chat", "endpoints":["chat/completions"]},
        "public-responses": {"provider": "openai", "model": "private-responses"}
    });
    gateway["keys"] = json!({
        "general": {"key_env":"CALLER_GENERAL", "models":["public-chat", "public-responses"]},
        "limited": {"key_env":"CALLER_LIMITED", "models":["public-chat"], "requests_per_minute":2}
    });
    gateway["usage_channel"] = "ai-usage".into();
    Ok(BTreeMap::from([
        ("ai_gateway".to_owned(), gateway),
        ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
        (
            "cache".to_owned(),
            json!({"default":"array","stores":{"array":{"driver":"array"}}}),
        ),
        (
            "logging".to_owned(),
            json!({
                "default": "ai-usage",
                "channels": {"ai-usage":{"driver":"single", "path":"gateway.log", "formatter":"json"}}
            }),
        ),
    ]))
}

fn fixture() -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(config)
    })
}

#[tokio::test]
async fn sdk_child_trace_links_gateway_attempts_without_sharing_history() -> TestResult {
    use openrust::{
        contracts::http::Kernel as _,
        foundation::configuration::Routing,
        http::client::{Factory, Response},
        support::facades::Route,
    };
    use openrust_ai::{Agent, AgentTool, Message, agent};
    use std::sync::{Arc, Mutex};

    struct Child;
    impl Agent for Child {
        fn instructions(&self) -> &str {
            "Child instructions"
        }
    }

    let mut gateway = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut values = config(path, env)?;
            values.get_mut("ai_gateway").unwrap()["usage"] =
                json!({"enabled":true,"connection":"fixture"});
            values.insert(
                "database".into(),
                json!({"default":"fixture","connections":{
                    "fixture":{"driver":"sqlite","database":path.join("trace.sqlite")}
                }}),
            );
            Ok(values)
        })
    })?;
    fs::write(
        gateway.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nOPENAI_API_KEY=upstream-fixture\nOPENAI_URL=https://trace.fixture.invalid/v1\n",
    )?;
    gateway
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let factory = gateway.app().make::<Factory>().await?;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let observed = requests.clone();
    factory.fake(move |request| {
        assert_eq!(request.url().path(), "/v1/responses");
        assert_eq!(request.headers()["authorization"], "Bearer upstream-fixture");
        let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        let mut observed = observed.lock().unwrap();
        let index = observed.len();
        observed.push(body);
        let output = match index {
            0 => json!([{"type":"function_call","call_id":"child-call","name":"Child",
                "arguments":"{\"task\":\"Child task\"}"}]),
            1 => json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Child answer"}]}]),
            2 => json!([{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Parent answer"}]}]),
            _ => panic!("意外的上游请求"),
        };
        let payload = json!({"status":"completed","model":"private-responses","output":output,
            "usage":{"input_tokens":index+3,"output_tokens":index+1}});
        Some(Ok(Response::new(StatusCode::OK, http::HeaderMap::new(), payload.to_string())))
    });

    let mut kernel = gateway.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = kernel.clone();
        async move {
            let response = kernel.handle_transport(request).await;
            if !response.status().is_success() {
                let (parts, body) = response.into_parts();
                let body = axum::body::to_bytes(body, 65536).await.unwrap();
                eprintln!(
                    "网关夹具返回 {} {}",
                    parts.status,
                    String::from_utf8_lossy(&body)
                );
                return axum::response::Response::from_parts(parts, body.into());
            }
            response
        }
    });
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut sdk = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["openai"]["forward_usage_context"] = true.into();
                ai["providers"]["openai"]["store"] = false.into();
                Ok([
                    ("ai".into(), ai),
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/delegate", || async {
                    let response = agent("Parent instructions")
                        .with_messages([
                            Message::user("Parent history"),
                            Message::assistant("Parent context"),
                        ])
                        .with_tools(vec![Arc::new(AgentTool::new(Child))])
                        .prompt("Parent task")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "Parent answer");
                    assert_eq!(response.tool_results[0].text(), "Child answer");
                    assert_eq!(response.usage.prompt_tokens, Some(8));
                    assert_eq!(response.usage.completion_tokens, Some(4));
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        sdk.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=openai\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=first-caller\nOPENAI_MODEL=public-responses\n"
        ),
    )?;
    let result = timeout(Duration::from_secs(10), sdk.get("/delegate")).await?;
    server.abort();
    result?.assert_ok();
    {
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[0]["input"].to_string().contains("Parent history"));
        assert_eq!(requests[1]["instructions"], "Child instructions");
        assert_eq!(requests[1]["input"], "Child task");
        assert_eq!(
            requests[2]["input"].as_array().unwrap().last().unwrap()["output"],
            "Child answer"
        );
    }

    let listed = gateway.artisan(["ai:gateway:usage:list"]).await;
    listed.assert_successful();
    let report: Value = serde_json::from_str(&listed.stdout)?;
    let rows = report
        .as_array()
        .or_else(|| report["usage"].as_array())
        .unwrap();
    assert_eq!(rows.len(), 3);
    let attempt = |input_tokens| {
        rows.iter()
            .find(|row| row["input_tokens"] == input_tokens)
            .unwrap()
    };
    let parent = attempt(3);
    let child = attempt(4);
    let resumed = attempt(5);
    assert_eq!(child["parent_invocation"], parent["consumer_invocation"]);
    assert_eq!(child["parent_invocation_scope"], parent["invocation_scope"]);
    assert_eq!(child["parent_model_turn"], parent["model_turn"]);
    assert_eq!(child["model_turn"], 0);
    assert!(openrust::support::Str::is_ulid(
        child["parent_tool_invocation"].as_str().unwrap()
    ));
    assert_ne!(child["consumer_invocation"], parent["consumer_invocation"]);
    assert_eq!(
        resumed["consumer_invocation"],
        parent["consumer_invocation"]
    );
    assert_eq!(resumed["model_turn"], 1);
    assert!(resumed["parent_invocation"].is_null());
    Ok(())
}

async fn send(
    app: &mut TestApp,
    path: &str,
    token: Option<&str>,
    json: Option<Value>,
) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
    let mut request = http::Request::builder().uri(path);
    if let Some(token) = token {
        request = request.header("authorization", token);
    }
    app.call(if let Some(json) = json {
        request
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from(json.to_string()))?
    } else {
        request.body(Body::empty())?
    })
    .await
}

#[tokio::test]
async fn responses_localizes_state_validation_before_forwarding() -> TestResult {
    use openrust::http::client::Factory;

    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["models"]["public-responses"]["endpoints"] = json!([
                "responses",
                "responses/compact",
                "responses/input_tokens",
                "messages",
                "messages/count_tokens",
                "chat/completions",
            ]);
            gateway["models"]["public-gemini"] = json!({
                "provider":"gemini", "model":"private-gemini", "endpoints":["countTokens"]
            });
            gateway["keys"]["general"]["models"] =
                json!(["public-chat", "public-responses", "public-gemini"]);
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-fixture\nCALLER_LIMITED=limited-fixture\nOPENAI_API_KEY=upstream-fixture\nGEMINI_API_KEY=gemini-fixture\n",
    )?;
    app.boot().await?;
    app.app().make::<Factory>().await?.fake(|_| {
        panic!("无效的 Responses 请求不应转发");
    });
    let cases = [
        (json!({"background":"true"}), "response_background_boolean"),
        (
            json!({"background":true,"background_options":{"unknown":true}}),
            "response_background_options_unknown",
        ),
        (
            json!({"background":true,"background_options":{"completion_window":"1h"}}),
            "response_completion_window_invalid",
        ),
        (
            json!({"background":true,"background_options":{"continuation_id":""}}),
            "response_continuation_id_invalid",
        ),
        (
            json!({"background":false,"background_options":{}}),
            "response_background_options_invalid",
        ),
        (
            json!({"background":true,"background_options":{"completion_window":"2h"},"stream":true}),
            "response_completion_window_stream",
        ),
        (
            json!({"background":true,"background_options":{"completion_window":"8h"},"service_tier":"priority"}),
            "response_completion_window_tier",
        ),
        (json!({"store":"true"}), "response_store_boolean"),
        (
            json!({"previous_response_id":"upstream-private-id"}),
            "response_previous_id_invalid",
        ),
        (json!({"store":true}), "response_state_disabled"),
    ];
    let compact = [
        (
            json!({"conversation":"fixture"}),
            "response_stateless_required",
        ),
        (
            json!({"previous_response_id":"fixture"}),
            "response_stateless_required",
        ),
        (json!({"background":true}), "response_stateless_required"),
    ];
    let protocol_errors = [
        (
            "/v1/chat/completions",
            json!({"messages":[{"role":"user","content":[{"type":"file","file":{"file_id":"fixture"}}]}]}),
            "unsupported_state",
            "chat_inline_attachments_required",
        ),
        (
            "/v1/chat/completions",
            json!({"messages":[{"role":"assistant","audio":{"id":"fixture"}},{"role":"user","content":"fixture"}]}),
            "unsupported_state",
            "chat_inline_attachments_required",
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":[{"role":"user","content":[{"type":"input_file","file_id":"fixture"}]}]}),
            "unsupported_count_input",
            "response_count_input_unsupported",
        ),
        (
            "/v1/messages",
            json!({"messages":[{"role":"user","content":"fixture"}],"max_tokens":32,"container":"fixture"}),
            "invalid_request_error",
            "messages_inline_attachments_required",
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":[{"type":"document","source":{"type":"file","file_id":"fixture"}}]}]}),
            "invalid_request_error",
            "messages_inline_attachments_required",
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":[{"type":"compaction","encrypted_content":"fixture"}]}),
            "unsupported_state",
            "response_compact_context_unsupported",
        ),
        (
            "/v1/responses",
            json!({"tools":[{"type":"file_search","vector_store_ids":["fixture"]}]}),
            "unsupported_state",
            "response_tools_unsupported",
        ),
        (
            "/v1/responses",
            json!({"input":[{"type":"tool_search_output","tools":[{"type":"file_search","vector_store_ids":["fixture"]}]}]}),
            "unsupported_state",
            "response_tools_unsupported",
        ),
        (
            "/v1/responses/compact",
            json!({"stream":true}),
            "invalid_stream",
            "response_compact_sync_required",
        ),
        (
            "/v1/responses",
            json!({"context_management":[{"type":"compaction","compact_threshold":0}]}),
            "invalid_request",
            "response_compact_threshold_invalid",
        ),
        (
            "/v1/responses",
            json!({"input":[{"type":"compaction_trigger"},{"role":"user","content":"fixture"}]}),
            "invalid_request",
            "response_compact_trigger_invalid",
        ),
        (
            "/v1/responses",
            json!({"input":[{"type":"compaction_trigger"},{"type":"compaction_trigger"}]}),
            "invalid_request",
            "response_compact_trigger_invalid",
        ),
    ];
    let catalogs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("lang");
    for locale in [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant", "sv",
    ] {
        let catalog = if locale == "sv" { "en" } else { locale };
        let messages: Value =
            serde_json::from_slice(&fs::read(catalogs.join(catalog).join("errors.json"))?)?;
        let requests =
            cases
                .iter()
                .map(|(fields, key)| ("/v1/responses", fields, "unsupported_state", *key))
                .chain(compact.iter().map(|(fields, key)| {
                    ("/v1/responses/compact", fields, "unsupported_state", *key)
                }))
                .chain(
                    protocol_errors
                        .iter()
                        .map(|(path, fields, code, key)| (*path, fields, *code, *key)),
                );
        for (path, fields, code, key) in requests {
            let mut body = json!({"model":"public-responses","input":"fixture"});
            body.as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            let request = http::Request::post(path)
                .header("authorization", "Bearer caller-fixture")
                .header("accept-language", locale)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let reply = app.call(request).await?;
            assert_eq!(
                reply.status(),
                StatusCode::BAD_REQUEST,
                "{path} {locale} {key}"
            );
            let error = reply.try_json::<Value>()?;
            let error_kind = if path.starts_with("/v1/messages") {
                "type"
            } else {
                "code"
            };
            assert_eq!(error["error"][error_kind], code, "{path} {locale} {key}");
            let expected = messages[key]
                .as_str()
                .filter(|msg| !msg.is_empty())
                .unwrap();
            assert_eq!(error["error"]["message"], expected, "{locale} {key}");
        }
        for (body, status, code, key) in [
            (
                "[]",
                StatusCode::BAD_REQUEST,
                "invalid_json",
                "request_json_object_required",
            ),
            (
                "{}",
                StatusCode::BAD_REQUEST,
                "missing_model",
                "model_required",
            ),
            (
                r#"{"model":"missing"}"#,
                StatusCode::NOT_FOUND,
                "model_not_found",
                "model_unavailable",
            ),
            (
                r#"{"model":"public-chat"}"#,
                StatusCode::BAD_REQUEST,
                "unsupported_endpoint",
                "model_endpoint_unsupported",
            ),
        ] {
            let request = http::Request::post("/v1/responses")
                .header("authorization", "Bearer caller-fixture")
                .header("accept-language", locale)
                .header("content-type", "application/json")
                .body(Body::from(body))?;
            let reply = app.call(request).await?;
            assert_eq!(reply.status(), status, "{locale} {key}");
            let error = reply.try_json::<Value>()?;
            assert_eq!(error["error"]["code"], code, "{locale} {key}");
            let expected = messages[key]
                .as_str()
                .filter(|msg| !msg.is_empty())
                .unwrap();
            assert_eq!(error["error"]["message"], expected, "{locale} {key}");
        }
        for (header, token, kind, code) in [
            (
                "authorization",
                "Bearer limited-fixture",
                "code",
                "model_not_found",
            ),
            ("x-api-key", "limited-fixture", "type", "not_found_error"),
        ] {
            let mut errors = Vec::new();
            for model in ["missing", "public-responses"] {
                let request = http::Request::get(format!("/v1/models/{model}"))
                    .header(header, token)
                    .header("accept-language", locale)
                    .body(Body::empty())?;
                let reply = app.call(request).await?;
                assert_eq!(reply.status(), StatusCode::NOT_FOUND, "{locale} {model}");
                let error = reply.try_json::<Value>()?;
                assert_eq!(error["error"][kind], code, "{locale} {model}");
                assert_eq!(error["error"]["message"], messages["model_unavailable"]);
                errors.push(error);
            }
            assert_eq!(errors[0], errors[1], "{locale} {header}");
        }
        for model in ["missing", "public-gemini"] {
            let request = http::Request::get(format!("/v1beta/models/{model}"))
                .header("x-goog-api-key", "limited-fixture")
                .header("accept-language", locale)
                .body(Body::empty())?;
            let reply = app.call(request).await?;
            assert_eq!(reply.status(), StatusCode::NOT_FOUND, "{locale} {model}");
            assert_eq!(
                reply.try_json::<Value>()?,
                json!({"error":{"code":404,"status":"NOT_FOUND","message":messages["model_unavailable"]}}),
                "{locale} {model}",
            );
        }
    }
    for (header, token, kind) in [
        ("authorization", "Bearer caller-fixture", "object"),
        ("x-api-key", "caller-fixture", "type"),
    ] {
        let request = http::Request::get("/v1/models/public-responses")
            .header(header, token)
            .body(Body::empty())?;
        let reply = app.call(request).await?;
        reply.assert_ok();
        let model = reply.try_json::<Value>()?;
        assert_eq!(model["id"], "public-responses");
        assert_eq!(model[kind], "model");
    }
    let request = http::Request::get("/v1beta/models/public-gemini")
        .header("x-goog-api-key", "caller-fixture")
        .body(Body::empty())?;
    let reply = app.call(request).await?;
    reply.assert_ok();
    assert_eq!(
        reply.try_json::<Value>()?,
        json!({
            "name":"models/public-gemini", "displayName":"public-gemini",
            "supportedGenerationMethods":["countTokens"]
        })
    );
    Ok(())
}

#[tokio::test]
async fn responses_localizes_invalid_upstream_responses() -> TestResult {
    use openrust::http::client::{Factory, Response};

    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            values.get_mut("app").unwrap()["key"] = "01234567890123456789012345678901".into();
            values.get_mut("ai_gateway").unwrap()["models"]["public-responses"]["endpoints"] =
                json!(["responses", "responses/compact"]);
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-fixture\nCALLER_LIMITED=limited-fixture\nOPENAI_API_KEY=upstream-fixture\n",
    )?;
    app.boot().await?;
    app.app().make::<Factory>().await?.fake(|request| {
        if request.url().path() == "/v1/responses" {
            return Some(Ok(Response::new(
                StatusCode::OK,
                http::HeaderMap::new(),
                "private upstream diagnostic",
            )));
        }
        assert_eq!(request.url().path(), "/v1/responses/compact");
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["model"], "private-responses");
        let output = match body["input"].as_str().unwrap() {
            "valid" => json!([{"type":"compaction","id":"fixture","encrypted_content":"fixture-secret"}]),
            "empty" => json!([{"type":"compaction","id":"fixture","encrypted_content":""}]),
            _ => unreachable!(),
        };
        Some(Ok(Response::new(
            StatusCode::OK,
            http::HeaderMap::new(),
            json!({"id":"fixture","object":"response.compaction","model":"private-responses","output":output})
                .to_string(),
        )))
    });
    for (locale, compact_message, json_message) in [
        (
            "ja",
            "上流サービスは有効な圧縮コンテキストを返しませんでした。",
            "上流サービスは有効な JSON を返しませんでした。",
        ),
        (
            "fr",
            "Le fournisseur n’a pas renvoyé de contexte de compression valide.",
            "Le fournisseur n’a pas renvoyé de JSON valide.",
        ),
        (
            "sv",
            "The upstream service did not return a valid compaction context.",
            "The upstream service did not return valid JSON.",
        ),
    ] {
        for (path, message) in [
            ("/v1/responses/compact", compact_message),
            ("/v1/responses", json_message),
        ] {
            let request = http::Request::post(path)
                .header("authorization", "Bearer caller-fixture")
                .header("accept-language", locale)
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"model":"public-responses","input":"empty"}).to_string(),
                ))?;
            let reply = app.call(request).await?;
            assert_eq!(reply.status(), StatusCode::BAD_GATEWAY, "{path} {locale}");
            let error = reply.try_json::<Value>()?;
            assert_eq!(error["error"]["code"], "invalid_upstream_response");
            assert_eq!(error["error"]["message"], message);
            assert!(!String::from_utf8_lossy(reply.body()).contains("private upstream diagnostic"));
        }
    }
    let valid = send(
        &mut app,
        "/v1/responses/compact",
        Some("Bearer caller-fixture"),
        Some(json!({"model":"public-responses","input":"valid"})),
    )
    .await?;
    valid.assert_ok();
    let body = valid.try_json::<Value>()?;
    assert_eq!(body["model"], "public-responses");
    assert!(
        body["output"][0]["encrypted_content"]
            .as_str()
            .unwrap()
            .starts_with("compact-replay-v1.")
    );
    Ok(())
}

#[tokio::test]
async fn xai_gateway_rejects_unapproved_collections_and_reused_containers() -> TestResult {
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut configuration = config(base, env)?;
            let gateway = configuration.get_mut("ai_gateway").unwrap();
            gateway["models"]["public-responses"] = json!({
                "provider":"xai", "model":"grok-fixture",
                "server_tools":["file_search","code_interpreter"],
                "file_search_collections":["collection-allowed"],
            });
            Ok(configuration)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-fixture\nCALLER_LIMITED=caller-limited\n",
    )?;
    for tool in [
        json!({"type":"file_search","vector_store_ids":["collection-allowed","collection-other"]}),
        json!({"type":"code_interpreter","container":"container-other"}),
    ] {
        let response = send(
            &mut app,
            "/v1/responses",
            Some("Bearer caller-fixture"),
            Some(json!({"model":"public-responses","input":"fixture","tools":[tool]})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "unsupported_state"
        );
    }
    Ok(())
}

#[tokio::test]
async fn xai_responses_continue_with_gateway_bound_response_ids() -> TestResult {
    use openrust::http::client::{Error as ClientError, Factory, Response};
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    const ROOT: &str = "6622e6fd-731d-9e8d-a8f1-9d721316e2a5";
    const FOLLOWUP: &str = "ad5663da-63e6-86c6-e0be-ff15effa8357";
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut values = config(path, env)?;
            values.get_mut("app").unwrap()["key"] = "01234567890123456789012345678901".into();
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["models"]["public-responses"] = json!({
                "provider":"xai","model":"grok-fixture","endpoints":["responses"],
                "responses_state":true
            });
            gateway["accounts"]["xai"] = json!({"max_concurrent_requests":1});
            gateway["keys"]["other"] = json!({
                "key_env":"CALLER_OTHER","models":["public-responses"]
            });
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nXAI_API_KEY=fixture\nXAI_URL=https://xai.fixture.invalid/v1\n",
    )?;
    app.boot().await?;
    let factory = app.app().make::<Factory>().await?;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let observed = requests.clone();
    let reads = AtomicUsize::new(0);
    factory.fake(move |request| {
        assert_eq!(request.headers()["authorization"], "Bearer fixture");
        let path = request.url().path();
        let payload = if request.method() == http::Method::GET {
            assert_eq!(path, format!("/v1/responses/{ROOT}"));
            let failure = match reads.fetch_add(1, Ordering::Relaxed) {
                0 => None,
                1 => Some(StatusCode::TOO_MANY_REQUESTS),
                2 => Some(StatusCode::OK),
                3 => return Some(Err(ClientError::Timeout)),
                4 => return Some(Err(ClientError::connection_failed())),
                _ => panic!("意外的上游响应读取请求"),
            };
            if let Some(status) = failure {
                return Some(Ok(Response::new(
                    status,
                    http::HeaderMap::new(),
                    json!({"id":"private-other-id","error":{"message":"private upstream diagnostic"}})
                        .to_string(),
                )));
            }
            json!({"id":ROOT,"model":"grok-fixture","status":"completed","output":[]})
        } else {
            assert_eq!(path, "/v1/responses");
            let body: Value =
                serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
            let previous = body["previous_response_id"].clone();
            let id = if body["input"] == "start" {
                ROOT
            } else {
                FOLLOWUP
            };
            let response = json!({"id":id,"model":"grok-fixture","status":"completed",
                "store":body["store"],"previous_response_id":previous,"output":[],
                "usage":{"input_tokens":4,"output_tokens":2}});
            observed.lock().unwrap().push(body);
            response
        };
        Some(Ok(Response::new(
            StatusCode::OK,
            http::HeaderMap::new(),
            payload.to_string(),
        )))
    });

    let caller = "Bearer first-caller";
    let first = send(
        &mut app,
        "/v1/responses",
        Some(caller),
        Some(json!({
            "model":"public-responses","input":"start","store":true
        })),
    )
    .await?;
    assert_eq!(
        first.status(),
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(first.body())
    );
    let first = first.try_json::<Value>()?;
    let id = first["id"].as_str().unwrap();
    assert_ne!(id, ROOT);

    let cache = app.app().make::<openrust::cache::CacheManager>().await?;
    let account_digest = format!("{:x}", Sha256::digest("xai"));
    let lease = cache
        .store(None)?
        .funnel(format!("ai-gateway:account:concurrency:{account_digest}:"))?
        .limit(1)
        .release_after(120)
        .block(0)
        .acquire()
        .await?
        .expect("测试夹具应可占用唯一的上游槽位");
    let create = http::Request::post("/v1/responses")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"model":"public-responses","input":"busy","store":true}).to_string(),
        ))?;
    let read = http::Request::get(format!("/v1/responses/{id}")).body(Body::empty())?;
    for mut request in [create, read] {
        request
            .headers_mut()
            .insert("authorization", caller.parse()?);
        request
            .headers_mut()
            .insert("accept-language", "ja".parse()?);
        let reply = app.call(request).await?;
        assert_eq!(reply.status(), StatusCode::SERVICE_UNAVAILABLE);
        let error = reply.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "upstream_busy");
        assert_eq!(
            error["error"]["message"],
            "上流接続の同時リクエスト数が上限に達しました。"
        );
    }
    lease.release().await?;

    let resource = send(&mut app, &format!("/v1/responses/{id}"), Some(caller), None).await?;
    resource.assert_ok();
    assert_eq!(resource.try_json::<Value>()?["id"], id);

    for (status, code, message) in [
        (
            StatusCode::TOO_MANY_REQUESTS,
            "upstream_error",
            "上流サービスは保存済みレスポンスのリクエストを処理できませんでした。",
        ),
        (
            StatusCode::BAD_GATEWAY,
            "invalid_upstream_response",
            "上流サービスは有効な保存済みレスポンスリソースを返しませんでした。",
        ),
        (
            StatusCode::GATEWAY_TIMEOUT,
            "upstream_timeout",
            "上流サービスへのリクエストがタイムアウトしました。",
        ),
        (
            StatusCode::BAD_GATEWAY,
            "upstream_error",
            "上流サービスへの接続に失敗しました。",
        ),
    ] {
        let request = http::Request::get(format!("/v1/responses/{id}"))
            .header("authorization", caller)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let reply = app.call(request).await?;
        assert_eq!(reply.status(), status);
        let error = reply.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code);
        assert_eq!(error["error"]["message"], message);
        let body = String::from_utf8_lossy(reply.body());
        assert!(!body.contains("private upstream diagnostic"));
        assert!(!body.contains("private-other-id"));
    }

    for (locale, message) in [
        ("ja", "レスポンスを利用できません。"),
        ("fr", "La réponse est indisponible."),
        ("en", "The response is unavailable."),
    ] {
        let request = http::Request::get(format!("/v1/responses/{id}"))
            .header("authorization", "Bearer other-caller")
            .header("accept-language", locale)
            .body(Body::empty())?;
        let reply = app.call(request).await?;
        assert_eq!(reply.status(), StatusCode::NOT_FOUND);
        let error = reply.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "response_not_found");
        assert_eq!(error["error"]["message"], message);
    }

    for request in [
        http::Request::post(format!("/v1/responses/{id}/cancel?stream=true")),
        http::Request::delete(format!("/v1/responses/{id}?stream=true")),
    ] {
        let request = request
            .header("authorization", caller)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let rejected = app.call(request).await?;
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let error = rejected.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "unsupported_parameter");
        assert_eq!(
            error["error"]["message"],
            "このレスポンス操作はクエリパラメーターに対応していません。"
        );
    }

    let cancel = http::Request::post(format!("/v1/responses/{id}/cancel"))
        .header("authorization", caller)
        .header("accept-language", "ja")
        .body(Body::empty())?;
    let rejected = app.call(cancel).await?;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    let error = rejected.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "unsupported_state");
    assert_eq!(
        error["error"]["message"],
        "バックグラウンドレスポンスのみキャンセルできます。"
    );

    let continuation = |parent: &str, store| {
        json!({
            "model":"public-responses","input":"more","previous_response_id":parent,"store":store
        })
    };
    let forbidden = send(
        &mut app,
        "/v1/responses",
        Some("Bearer other-caller"),
        Some(continuation(id, true)),
    )
    .await?;
    assert_eq!(forbidden.status(), StatusCode::BAD_REQUEST);
    let raw = send(
        &mut app,
        "/v1/responses",
        Some(caller),
        Some(continuation(ROOT, true)),
    )
    .await?;
    assert_eq!(raw.status(), StatusCode::BAD_REQUEST);

    let next = send(
        &mut app,
        "/v1/responses",
        Some(caller),
        Some(continuation(id, false)),
    )
    .await?;
    next.assert_ok();
    let next = next.try_json::<Value>()?;
    assert_eq!(next["previous_response_id"], id);
    assert_eq!(next["store"], false);
    assert_eq!(next["id"], FOLLOWUP);
    let unavailable = send(
        &mut app,
        "/v1/responses",
        Some(caller),
        Some(continuation(next["id"].as_str().unwrap(), true)),
    )
    .await?;
    assert_eq!(unavailable.status(), StatusCode::BAD_REQUEST);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["store"], true);
    assert_eq!(requests[1]["store"], false);
    assert_eq!(requests[1]["previous_response_id"], ROOT);
    assert_eq!(requests[1]["input"], "more");
    Ok(())
}

#[tokio::test]
async fn xai_standalone_search_uses_request_rate_and_reported_cost() -> TestResult {
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|path, env| {
            let mut values = config(path, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["models"]["public-responses"] = json!({
                "provider":"xai","model":"grok-fixture",
                "endpoints":["web_search","x_search","responses","tts","realtime"],
                "server_tools":["web_search","x_search"]
            });
            gateway["models"]["public-alpha"] = json!({"provider":"openai","model":"alpha-fixture",
                "endpoints":["alpha/search"],"server_tools":["web_search"]});
            gateway["models"]["public-search-alternate"] = json!({
                "provider":"xai","model":"grok-fixture",
                "endpoints":["web_search","tts","realtime"],"server_tools":["web_search"]
            });
            gateway["keys"]["ambiguous"] = json!({
                "key_env":"CALLER_AMBIGUOUS","models":["public-responses","public-search-alternate"]
            });
            gateway["groups"]["search-budget"] = json!({
                "models":["public-responses"],
                "budget":{"currency":"USD","daily_limit":"0.01","max_output_tokens":5}
            });
            gateway["keys"]["search-budget"] = json!({
                "key_env":"CALLER_SEARCH_BUDGET","group":"search-budget"
            });
            gateway["models"]["public-alpha-bridge"] = json!({"provider":"alpha-bridge","model":"alpha-fixture",
                "endpoints":["alpha/search"],"server_tools":["web_search"]});
            gateway["keys"]["general"]["models"] = json!(["public-responses","public-alpha","public-alpha-bridge"]);
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"search-fixture",
                "upstream":{
                    "xai":{"grok-fixture":{"currency":"USD","input":"1","output":"1","input_token_limit":20000}},
                    "openai":{"alpha-fixture":{"currency":"USD","input":"1","output":"1"}},
                    "alpha-bridge":{"alpha-fixture":{"currency":"USD","input":"1","output":"1"}}
                },
                "downstream":{
                    "public-responses":{"currency":"USD","input":"1","output":"1","search_per_request":"0.03"},
                    "public-alpha":{"currency":"USD","input":"1","output":"1","search_per_request":"0.05"},
                    "public-alpha-bridge":{"currency":"USD","input":"1","output":"1","search_per_request":"0.05"}
                }
            });
            let mut ai = openrust_ai::default_config(env)?;
            ai["providers"]["alpha-bridge"] = json!({"driver":"openai","alpha_search":"responses",
                "url":"https://alpha-bridge.fixture.invalid/v1","key_env":"OPENAI_API_KEY"});
            values.insert("ai".into(), ai);
            let database = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => json!({"driver":"pgsql","url":url,"prefix":"xsb_","prefix_indexes":true,"search_path":"xsb_"}),
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":"xsb_"}),
                _ => json!({"driver":"sqlite","database":path.join("search.sqlite")}),
            };
            values.insert("database".into(), json!({"default":"fixture","connections":{"fixture":database}}));
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_AMBIGUOUS=ambiguous-caller\nCALLER_SEARCH_BUDGET=search-budget-caller\nXAI_API_KEY=fixture\nXAI_URL=https://xai.fixture.invalid/v1\nOPENAI_API_KEY=fixture\nOPENAI_URL=https://alpha.fixture.invalid/v1\n",
    )?;
    migrate_fixture(&mut app).await?;
    let factory = app.app().make::<openrust::http::client::Factory>().await?;
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = attempts.clone();
    factory.fake(move |request| {
        if request.url().path() == "/v1/alpha/search" {
            let attempt = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let payload = if attempt == 5 {
                json!({"output":"summary","usage":{"input_tokens":14,"output_tokens":5}})
            } else {
                assert_eq!(attempt, 6);
                json!({"usage":{"input_tokens":14,"output_tokens":5}})
            };
            return Some(Ok(openrust::http::client::Response::new(
                StatusCode::OK,
                http::HeaderMap::new(),
                payload.to_string(),
            )));
        }
        assert_eq!(request.url().path(), "/v1/responses");
        let attempt = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if matches!(attempt, 7 | 10..=12) {
            let mut event = json!({"type":"response.completed","response":{
                "status":"completed","model":"alpha-fixture","output":[],
                "usage":{"input_tokens":14,"output_tokens":5}
            }});
            let kind = if attempt == 10 { "error" } else { "response.completed" };
            if attempt == 11 {
                event["error"] = json!({"message":"private search detail"});
            } else if attempt == 12 {
                event["response"]["error"] = json!({"message":"private search detail"});
            }
            let mut headers = http::HeaderMap::new();
            headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
            return Some(Ok(openrust::http::client::Response::new(StatusCode::OK, headers,
                format!("event: {kind}\ndata: {event}\n\n"))));
        }
        if attempt == 8 {
            let mut headers = http::HeaderMap::new();
            headers.insert(http::header::RETRY_AFTER, http::HeaderValue::from_static("0"));
            return Some(Ok(openrust::http::client::Response::new(
                StatusCode::TOO_MANY_REQUESTS,
                headers,
                r#"{"error":{"message":"fixture rate limit"}}"#,
            )));
        }
        if matches!(attempt, 3 | 4) {
            assert!(!request.headers().contains_key(openrust_ai::INVOCATION_HEADER));
            let second_turn = attempt == 4;
            let kind = if second_turn { "response.incomplete" } else { "response.completed" };
            let status = if second_turn { "incomplete" } else { "completed" };
            let mut event = json!({"type":kind,"response":{
                "id":format!("resp_search_{attempt}"),"object":"response","status":status,"model":"grok-fixture","output":[],
                "usage":{"input_tokens":10,"output_tokens":2,"cost_in_usd_ticks":if second_turn {300000000} else {200000000},
                    "num_server_side_tools_used":if second_turn {3} else {2},
                    "server_side_tool_usage_details":{"document_search_calls":if second_turn {2} else {0},
                        "x_search_calls":if second_turn {0} else {1}}}
            }});
            if second_turn {
                event["response"]["incomplete_details"] = json!({"reason":"max_output_tokens"});
            }
            let frame = format!("event: {kind}\ndata: {event}\n\n");
            let mut headers = http::HeaderMap::new();
            headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
            return Some(Ok(openrust::http::client::Response::new(StatusCode::OK, headers, frame.repeat(2))));
        }
        let (status, payload) = match attempt {
            0 | 9 => (
                StatusCode::OK,
                json!({"status":"completed","model":"grok-fixture","output":[],
                "usage":{"input_tokens":10,"output_tokens":2,"cost_in_usd_ticks":200000000,
                    "num_server_side_tools_used":2}}),
            ),
            1 => (
                StatusCode::OK,
                json!({"status":"completed","model":"grok-fixture","output":[],
                "usage":{"input_tokens":10,"output_tokens":2,"num_server_side_tools_used":1,
                    "server_side_tool_usage_details":{"x_posts_fetched":5,"x_users_fetched":0,"x_search_calls":1,
                        "document_search_calls":-1}}}),
            ),
            _ => (
                StatusCode::BAD_REQUEST,
                json!({"error":{"message":"fixture"}}),
            ),
        };
        Some(Ok(openrust::http::client::Response::new(
            status,
            http::HeaderMap::new(),
            payload.to_string(),
        )))
    });
    for (token, status, code, expected) in [
        (
            "limited-caller",
            StatusCode::NOT_FOUND,
            "model_not_found",
            "モデルを利用できません。",
        ),
        (
            "ambiguous-caller",
            StatusCode::BAD_REQUEST,
            "missing_model",
            "複数のモデルが利用可能です。公開モデル名を指定してください。",
        ),
    ] {
        for request in [
            http::Request::post("/v1/web_search")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"query":"fixture"}"#))?,
            http::Request::post("/v1/custom-voices").body(Body::empty())?,
            http::Request::get("/v1/realtime").body(Body::empty())?,
        ] {
            let mut request = request;
            let path = request.uri().path().to_owned();
            request
                .headers_mut()
                .insert("authorization", format!("Bearer {token}").parse()?);
            request
                .headers_mut()
                .insert("accept-language", "ja".parse()?);
            let reply = app.call(request).await?;
            assert_eq!(reply.status(), status, "{path}");
            let error = reply.try_json::<Value>()?;
            assert_eq!(error["error"]["code"], code, "{path}");
            assert_eq!(error["error"]["message"], expected, "{path}");
        }
    }
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
    for (path, status, code, message) in [
        (
            "/v1/realtime?other=fixture",
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Realtime では model クエリパラメーターのみを指定できます。",
        ),
        (
            "/v1/realtime?model=",
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "Realtime の model が無効です。",
        ),
        (
            "/v1/realtime?model=missing",
            StatusCode::NOT_FOUND,
            "model_not_found",
            "Realtime モデルを利用できません。",
        ),
        (
            "/v1/realtime?model=public-responses",
            StatusCode::UPGRADE_REQUIRED,
            "websocket_upgrade_required",
            "Realtime には WebSocket で接続してください。",
        ),
    ] {
        let request = http::Request::get(path)
            .header("authorization", "Bearer first-caller")
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let reply = app.call(request).await?;
        assert_eq!(reply.status(), status, "{path}");
        let error = reply.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code, "{path}");
        assert_eq!(error["error"]["message"], message, "{path}");
    }
    let request = http::Request::post("/v1/responses")
        .header("authorization", "Bearer search-budget-caller")
        .header("accept-language", "ja")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"model":"public-responses","input":"fixture","max_output_tokens":5}"#,
        ))?;
    let denied = app.call(request).await?;
    assert_eq!(
        denied.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        String::from_utf8_lossy(denied.body()),
    );
    assert!(denied.headers().contains_key(http::header::RETRY_AFTER));
    let error = denied.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "budget_exceeded");
    assert_eq!(
        error["error"]["message"],
        "グループの予算が不足しています。"
    );
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 0);
    for (endpoint, expected) in [
        ("web_search", StatusCode::OK),
        ("x_search", StatusCode::OK),
        ("web_search", StatusCode::BAD_REQUEST),
    ] {
        let response = send(
            &mut app,
            &format!("/v1/{endpoint}"),
            Some("Bearer first-caller"),
            Some(json!({"model":"public-responses","query":"fixture"})),
        )
        .await?;
        assert_eq!(response.status(), expected);
    }
    let invocation = openrust::support::Str::ulid().to_string();
    let child_invocation = openrust::support::Str::ulid().to_string();
    let tool_invocation = openrust::support::Str::ulid().to_string();
    for (turn, input) in [
        ("0", json!("Find evidence for the first question.")),
        (
            "1",
            json!([{"role":"user","content":"Find evidence for the first question."},
            {"role":"assistant","content":"Here is the initial summary."},
            {"role":"user","content":"Now find a second source."}]),
        ),
    ] {
        let mut request = http::Request::post("/v1/responses")
            .header("authorization", "Bearer first-caller")
            .header("content-type", "application/json")
            .header(
                openrust_ai::INVOCATION_HEADER,
                if turn == "0" {
                    invocation.as_str()
                } else {
                    child_invocation.as_str()
                },
            )
            .header(openrust_ai::MODEL_TURN_HEADER, turn);
        if turn == "1" {
            request = request
                .header(openrust_ai::PARENT_INVOCATION_HEADER, invocation.as_str())
                .header(openrust_ai::PARENT_MODEL_TURN_HEADER, "0")
                .header(
                    openrust_ai::PARENT_TOOL_INVOCATION_HEADER,
                    tool_invocation.as_str(),
                );
        }
        let streamed = app
            .call(
                request.body(Body::from(
                    json!({
                        "model":"public-responses","input":input,"stream":true,
                        "tools":[{"type":"web_search"}]
                    })
                    .to_string(),
                ))?,
            )
            .await?;
        streamed.assert_ok();
        let content = streamed.streamed_content();
        let streamed = std::str::from_utf8(content)?;
        let terminal = if turn == "0" {
            "response.completed"
        } else {
            "response.incomplete"
        };
        assert!(streamed.contains(&format!("event: {terminal}")));
        if turn == "1" {
            assert!(streamed.contains("max_output_tokens"));
        }
    }
    for (model, status) in [
        ("public-alpha", StatusCode::OK),
        ("public-alpha", StatusCode::BAD_GATEWAY),
        ("public-alpha-bridge", StatusCode::OK),
    ] {
        let reply = send(
            &mut app,
            "/v1/alpha/search",
            Some("Bearer first-caller"),
            Some(json!({"model":model,"input":"fixture"})),
        )
        .await?;
        assert_eq!(reply.status(), status);
    }
    for (status, outbound_count) in [(StatusCode::TOO_MANY_REQUESTS, 9), (StatusCode::OK, 10)] {
        let response = send(
            &mut app,
            "/v1/web_search",
            Some("Bearer first-caller"),
            Some(json!({"model":"public-responses","query":"retry fixture"})),
        )
        .await?;
        assert_eq!(response.status(), status);
        assert_eq!(
            attempts.load(std::sync::atomic::Ordering::SeqCst),
            outbound_count
        );
    }
    for _ in 0..3 {
        let response = send(
            &mut app,
            "/v1/alpha/search",
            Some("Bearer first-caller"),
            Some(json!({"model":"public-alpha-bridge","input":"fixture"})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        let error = response.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "invalid_upstream_response");
        assert!(!error.to_string().contains("private search detail"));
    }
    let output = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    output.assert_successful();
    let report: Value = serde_json::from_str(&output.stdout)?;
    let usages = report["usage"].as_array().unwrap();
    let charges = report["charges"].as_array().unwrap();
    assert_eq!(usages.len(), 13);
    assert_eq!(charges.len(), 26);
    assert_eq!(
        usages
            .iter()
            .filter(|usage| usage["provider"] == "alpha-bridge"
                && usage["outcome"] == "incomplete_stream")
            .count(),
        3
    );
    let throttled = usages.iter().find(|usage| usage["status"] == 429).unwrap();
    assert_eq!(throttled["endpoint"], "web_search");
    assert!(throttled["resource_usage"].is_null());
    assert_eq!(
        usages
            .iter()
            .filter(|usage| usage["endpoint"] == "web_search" && usage["outcome"] == "completed")
            .count(),
        2
    );
    let mut turns = Vec::new();
    for usage in usages {
        let charge = |direction| {
            let mut matching = charges.iter().filter(|charge| {
                charge["attempt_id"] == usage["id"] && charge["direction"] == direction
            });
            let first = matching.next().expect("该尝试缺少费用记录");
            assert!(matching.next().is_none(), "同一尝试出现重复费用记录");
            first
        };
        let cost = charge("cost");
        let receivable = charge("receivable");
        if usage["endpoint"] == "alpha/search" {
            assert_eq!(
                usage["upstream_endpoint"],
                if usage["provider"] == "alpha-bridge" {
                    "responses"
                } else {
                    "alpha/search"
                }
            );
            assert_eq!(cost["state"], "awaiting_usage");
            if usage["outcome"] == "completed" {
                assert_eq!(usage["resource_usage"], json!({"search_requests":1}));
                assert_eq!(receivable["amount"], "0.05");
            } else {
                let expected = if usage["provider"] == "alpha-bridge" {
                    "incomplete_stream"
                } else {
                    "invalid_upstream_response"
                };
                assert_eq!(usage["outcome"], expected);
                assert_eq!(receivable["amount"], "0");
            }
        } else if usage["endpoint"] == "responses" {
            assert_eq!(usage["outcome"], "completed");
            let turn = usage["model_turn"].as_u64().unwrap();
            if turn == 0 {
                assert_eq!(usage["consumer_invocation"], invocation);
                assert!(usage.get("parent_invocation").is_none());
            } else {
                let parent = usages
                    .iter()
                    .find(|row| row["consumer_invocation"] == invocation)
                    .unwrap();
                assert_eq!(usage["consumer_invocation"], child_invocation);
                assert_eq!(usage["parent_invocation"], invocation);
                assert_eq!(usage["parent_invocation_scope"], parent["invocation_scope"]);
                assert_eq!(usage["parent_model_turn"], 0);
                assert_eq!(usage["parent_tool_invocation"], tool_invocation);
            }
            turns.push(turn);
            assert_eq!(
                cost["reported_cost_usd"],
                if turn == 0 { "0.02" } else { "0.03" }
            );
            assert_eq!(
                usage["resource_usage"],
                json!({"num_server_side_tools_used":turn+2,
                    "document_search_calls":if turn == 0 {0} else {2},
                    "x_search_calls":if turn == 0 {1} else {0}})
            );
        } else if usage["outcome"] == "completed" {
            assert_eq!(receivable["amount"], "0.03");
            if usage["endpoint"] == "web_search" {
                assert_eq!(cost["amount"], "0.02");
                assert_eq!(
                    usage["resource_usage"],
                    json!({"search_requests":1,"num_server_side_tools_used":2})
                );
            } else {
                assert_eq!(cost["state"], "awaiting_usage");
                assert_eq!(
                    usage["resource_usage"],
                    json!({"search_requests":1,"num_server_side_tools_used":1,
                    "x_posts_fetched":5,"x_users_fetched":0,"x_search_calls":1})
                );
            }
        } else {
            assert_eq!(receivable["amount"], "0");
        }
    }
    turns.sort_unstable();
    assert_eq!(turns, [0, 1]);
    Ok(())
}

#[tokio::test]
async fn openai_responses_rejects_unbound_hosted_resource_items() -> TestResult {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            values.get_mut("ai_gateway").unwrap()["models"]["public-responses"]["endpoints"] =
                json!(["responses", "responses/compact", "responses/input_tokens"]);
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/private/v1\nOPENAI_API_KEY=fixture\nCALLER_GENERAL=caller-fixture\nCALLER_LIMITED=caller-limited\n"
        ),
    )?;
    for item in [
        json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":true}),
        json!({"type":"mcp_approval_request","id":"mcpr_fixture","server_label":"fixture","name":"fixture","arguments":"{}"}),
        json!({"type":"mcp_call","id":"mcp_fixture","approval_request_id":"mcpr_fixture","server_label":"fixture","name":"fixture","arguments":"{}"}),
        json!({"type":"mcp_list_tools","id":"mcpl_fixture","server_label":"fixture","tools":[{"name":"fixture","input_schema":{"type":"object"}}]}),
        json!({"type":"code_interpreter_call","id":"ci_fixture","container_id":"cntr_fixture","code":"1 + 1","outputs":[],"status":"completed"}),
        json!({"type":"shell_call","id":"sh_fixture","call_id":"call_fixture","action":{"commands":["echo fixture"]},"environment":{"type":"container_reference","container_id":"cntr_fixture"}}),
        json!({"type":"computer_call_output","call_id":"call_fixture","output":{"type":"computer_screenshot","file_id":"file_fixture"}}),
    ] {
        for (path, code) in [
            ("/v1/responses", "unsupported_state"),
            ("/v1/responses/compact", "unsupported_state"),
            ("/v1/responses/input_tokens", "unsupported_count_input"),
        ] {
            let response = send(
                &mut app,
                path,
                Some("Bearer caller-fixture"),
                Some(json!({"model":"public-responses","input":[item]})),
            )
            .await?;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path} {item}");
            assert_eq!(
                response.try_json::<Value>()?["error"]["code"],
                code,
                "{path} {item}"
            );
        }
    }
    assert!(
        timeout(Duration::from_millis(50), upstream.accept())
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn openai_file_search_requires_the_public_models_collection_grant() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut configuration = config(base, env)?;
            let gateway = configuration.get_mut("ai_gateway").unwrap();
            for (model, collection) in [
                ("public-responses", "vs_fixture_general"),
                ("other-responses", "vs_fixture_other"),
            ] {
                gateway["models"][model] = json!({
                    "provider":"openai","model":"private-responses",
                    "server_tools":["file_search"],"file_search_collections":[collection]
                });
            }
            gateway["keys"]["other"] = json!({
                "key_env":"CALLER_OTHER","models":["other-responses"]
            });
            Ok(configuration)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/private/v1\nOPENAI_API_KEY=fixture\nCALLER_GENERAL=first-caller\nCALLER_OTHER=other-caller\nCALLER_LIMITED=limited-caller\n"
        ),
    )?;
    let request = |model, ids: &[&str], tool_search_output| {
        let tools = json!([{"type":"file_search","vector_store_ids":ids,"max_num_results":2}]);
        if tool_search_output {
            json!({"model":model,"input":[
                {"type":"tool_search_output","call_id":"call_fixture","execution":"client","tools":tools}
            ]})
        } else {
            json!({"model":model,"input":"fixture","tools":tools})
        }
    };
    for (caller, model, ids, status) in [
        (
            "first-caller",
            "public-responses",
            &["vs_fixture_other"][..],
            StatusCode::BAD_REQUEST,
        ),
        (
            "first-caller",
            "public-responses",
            &["vs_fixture_general", "vs_fixture_other"][..],
            StatusCode::BAD_REQUEST,
        ),
        (
            "other-caller",
            "other-responses",
            &["vs_fixture_general"][..],
            StatusCode::BAD_REQUEST,
        ),
        (
            "other-caller",
            "public-responses",
            &["vs_fixture_general"][..],
            StatusCode::NOT_FOUND,
        ),
    ] {
        let authorization = format!("Bearer {caller}");
        for tool_search_output in [false, true] {
            let response = timeout(
                Duration::from_secs(3),
                send(
                    &mut app,
                    "/v1/responses",
                    Some(&authorization),
                    Some(request(model, ids, tool_search_output)),
                ),
            )
            .await??;
            assert_eq!(response.status(), status, "{model} {tool_search_output}");
            if status == StatusCode::BAD_REQUEST {
                assert_eq!(
                    response.try_json::<Value>()?["error"]["code"],
                    "unsupported_state"
                );
            }
        }
    }
    let upstream = tokio::spawn(async move {
        let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut socket = BufReader::new(socket);
        let mut line = String::new();
        socket.read_line(&mut line).await.unwrap();
        assert_eq!(line.trim_end(), "POST /private/v1/responses HTTP/1.1");
        let mut length = None;
        loop {
            line.clear();
            assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.trim().parse().unwrap());
            }
        }
        let mut body = vec![0; length.unwrap()];
        socket.read_exact(&mut body).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["model"], "private-responses");
        assert_eq!(
            body["input"][0]["tools"],
            json!([{"type":"file_search",
            "vector_store_ids":["vs_fixture_general"],"max_num_results":2}])
        );
        let reply = json!({"object":"response","id":"resp_fixture","model":"private-responses",
            "status":"completed","output":[{"type":"file_search_call","id":"fs_fixture",
                "status":"completed","queries":["fixture"]}],
            "usage":{"input_tokens":4,"output_tokens":2}})
        .to_string();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            reply.len()
        );
        socket.get_mut().write_all(head.as_bytes()).await.unwrap();
        socket.get_mut().write_all(reply.as_bytes()).await.unwrap();
    });
    let result = send(
        &mut app,
        "/v1/responses",
        Some("Bearer first-caller"),
        Some(request("public-responses", &["vs_fixture_general"], true)),
    )
    .await?;
    result.assert_ok();
    let result = result.try_json::<Value>()?;
    assert_eq!(result["model"], "public-responses");
    assert_eq!(result["output"][0]["type"], "file_search_call");
    upstream.await?;
    Ok(())
}

#[tokio::test]
async fn responses_websocket_reuses_upstream_and_discards_interrupted_connections() -> TestResult {
    use axum::extract::ws::{Message, WebSocketUpgrade};
    use axum::response::IntoResponse;
    use futures_util::{SinkExt, StreamExt};
    use openrust::contracts::http::Kernel as _;
    use openrust::http::client::{Factory, WebSocketConfig, WebSocketMessage};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let media_input = || {
        json!([{"role":"user","content":[
            {"type":"input_text","text":"更新"},
            {"type":"input_image","image_url":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC"},
            {"type":"input_file","filename":"fixture.pdf","file_data":"data:application/pdf;base64,JVBERi0xLjQKJSVFT0Y="}
        ]}])
    };
    let upstream_listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream_address = upstream_listener.local_addr()?;
    let connections = Arc::new(AtomicUsize::new(0));
    let observed = connections.clone();
    let disconnected = Arc::new(tokio::sync::Notify::new());
    let observed_disconnect = disconnected.clone();
    let budget_checked = Arc::new(tokio::sync::Notify::new());
    let observed_budget_check = budget_checked.clone();
    let early_result_checked = Arc::new(tokio::sync::Notify::new());
    let observed_early_result = early_result_checked.clone();
    let upstream = axum::Router::new().route("/private/v1/responses", axum::routing::get(
        move |headers: http::HeaderMap, ws: WebSocketUpgrade| {
            assert_eq!(headers["authorization"], "Bearer upstream-fixture");
            let connection = observed.fetch_add(1, Ordering::SeqCst);
            let observed_disconnect = observed_disconnect.clone();
            let observed_budget_check = observed_budget_check.clone();
            let observed_early_result = observed_early_result.clone();
            async move {
                if connection == 19 {
                    let body = json!({"error":{"code":"insufficient_quota","message":"private upstream detail"}});
                    return (StatusCode::TOO_MANY_REQUESTS, [(http::header::CONTENT_TYPE, "application/json")], body.to_string()).into_response();
                }
                ws.on_upgrade(move |mut socket| async move {
                while let Some(Ok(Message::Text(frame))) = socket.recv().await {
                    let data: Value = serde_json::from_str(frame.as_str()).unwrap();
                    assert_eq!(data["type"], "response.create");
                    assert_eq!(data["model"], "private-responses");
                    assert!(data.get("stream").is_none());
                    if connection >= 20 {
                        assert!(data["previous_response_id"].is_null());
                        let event = json!({"type":"response.completed","response":{
                            "id":format!("resp_conflict_{connection}"),"object":"response","status":"completed",
                            "output":[],"error":{"message":"private upstream detail"},
                            "usage":{"input_tokens":73,"output_tokens":2}}});
                        socket.send(Message::Text(event.to_string().into())).await.unwrap();
                        continue;
                    }
                    let input = data["input"].as_str().unwrap_or_else(|| {
                        let items = data["input"].as_array().unwrap();
                        let last = items.last().unwrap()["content"].as_str().unwrap();
                        if connection == 0 {
                            assert_eq!(items.len(), 1);
                            assert!(matches!(data["previous_response_id"].as_str(), Some("resp_warmup" | "resp_one")));
                        } else if last == "resume-native" {
                            assert_eq!(connection, 4);
                            assert_eq!(items.len(), 1);
                            assert_eq!(data["previous_response_id"], "resp_successor");
                        } else if last == "resume-rebuilt" {
                            assert_eq!(connection, 6);
                            assert_eq!(items.iter().map(|item| item["content"].as_str().unwrap()).collect::<Vec<_>>(),
                                ["steer-completed", "父响应", "更新", "补充", "后继响应", "再次更新", "最终响应", "resume-rebuilt"]);
                        } else if last == "resume-rejected" {
                            assert_eq!(connection, 8);
                            assert_eq!(items.iter().map(|item| item["content"].as_str().unwrap()).collect::<Vec<_>>(),
                                ["steer-rejected", "父响应", "resume-rejected"]);
                        } else if last == "resume-disconnected" {
                            assert_eq!(connection, 10);
                            assert_eq!(items.iter().map(|item| item["content"].as_str().unwrap()).collect::<Vec<_>>(),
                                ["steer-disconnected", "父响应", "resume-disconnected"]);
                        } else {
                            assert_eq!(items.len(), 6);
                            assert_eq!(items[0]["content"], "warmup");
                            assert_eq!(items[1]["content"], "one");
                            assert_eq!(items[3]["content"], "two");
                        }
                        last
                    });
                    if matches!(input, "resume-native" | "resume-rebuilt" | "resume-rejected" | "resume-disconnected") {
                        if input != "resume-native" {
                            assert!(data["previous_response_id"].is_null());
                        }
                        let event = json!({"type":"response.completed","response":{
                            "id":"resp_resumed","object":"response","model":"private-responses",
                            "status":"completed","output":[{"role":"assistant","content":"完成"}],
                            "usage":{"input_tokens":9,"output_tokens":2}}});
                        socket.send(Message::Text(event.to_string().into())).await.unwrap();
                        continue;
                    }
                    if input == "one" {
                        assert_eq!(data["previous_response_id"], "resp_warmup");
                    } else if input == "two" {
                        assert_eq!(data["previous_response_id"], "resp_one");
                    } else {
                        assert!(data["previous_response_id"].is_null());
                    }
                    if input == "interrupt" {
                        assert_eq!(connection, 0);
                        return;
                    }
                    if matches!(input, "parallel-a" | "parallel-b") {
                        let tokens = if input == "parallel-a" { 51 } else { 61 };
                        let parent = format!("resp_{input}");
                        let child = format!("resp_{input}-successor");
                        let created = json!({"type":"response.created","response":{
                            "id":parent,"object":"response","status":"in_progress","output":[]}});
                        socket.send(Message::Text(created.to_string().into())).await.unwrap();
                        let command = timeout(Duration::from_secs(5), socket.recv()).await.unwrap().unwrap().unwrap();
                        assert_eq!(serde_json::from_str::<Value>(command.to_text().unwrap()).unwrap(),
                            json!({"type":"response.steer","previous_response_id":parent,"input":format!("update-{input}")}));
                        for event in [
                            json!({"type":"response.steer.accepted","steer":{"id":format!("steer_{input}"),"previous_response_id":parent}}),
                            json!({"type":"response.completed","response":{"id":parent,"object":"response","status":"completed",
                                "output":[{"role":"assistant","content":input}],"usage":{"input_tokens":tokens,"output_tokens":1}}}),
                            json!({"type":"response.created","response":{"id":child,"object":"response","status":"in_progress","output":[]}}),
                            json!({"type":"response.completed","response":{"id":child,"object":"response","status":"completed",
                                "output":[{"role":"assistant","content":input}],"usage":{"input_tokens":tokens + 1,"output_tokens":2}}}),
                        ] {
                            socket.send(Message::Text(event.to_string().into())).await.unwrap();
                        }
                        continue;
                    }
                    if input == "steer-budget" {
                        assert_eq!(connection, 17);
                        assert_eq!(data["max_output_tokens"], 5);
                        let created = json!({"type":"response.created","response":{
                            "id":"resp_budget","object":"response","status":"in_progress","output":[]}});
                        socket.send(Message::Text(created.to_string().into())).await.unwrap();
                        timeout(Duration::from_secs(5), async {
                            tokio::select! {
                                biased;
                                unexpected = socket.recv() => panic!("预算拒绝后收到上游帧：{unexpected:?}"),
                                _ = observed_budget_check.notified() => {}
                            }
                        }).await.unwrap();
                        let terminal = json!({"type":"response.completed","response":{
                            "id":"resp_budget","object":"response","status":"completed",
                            "output":[{"role":"assistant","content":"完成"}],"usage":{"input_tokens":6,"output_tokens":2}}});
                        socket.send(Message::Text(terminal.to_string().into())).await.unwrap();
                        continue;
                    }
                    if matches!(input, "client-close" | "wrong-terminal" | "invalid-output" | "steer" | "steer-completed" | "steer-rejected" | "steer-disconnected" | "steer-tool" | "steer-tool-early" | "steer-tool-approve" | "steer-approval-lost") {
                        assert_eq!(connection, match input {
                            "wrong-terminal" => 2,
                            "invalid-output" => 3,
                            "steer" => 4,
                            "steer-completed" => 5,
                            "steer-rejected" => 7,
                            "steer-disconnected" => 9,
                            "steer-tool" => 11,
                            "steer-tool-early" => 12,
                            "steer-tool-approve" => 13,
                            "steer-approval-lost" => 14,
                            _ => 18,
                        });
                        let created = json!({"type":"response.created","response":{
                            "id":format!("resp_{input}"),"object":"response","model":"private-responses",
                            "status":"in_progress","output":[]}});
                        socket.send(Message::Text(created.to_string().into())).await.unwrap();
                        if matches!(input, "steer-tool" | "steer-tool-early" | "steer-tool-approve" | "steer-approval-lost") {
                            let parent = format!("resp_{input}");
                            let early = input == "steer-tool-early";
                            let approve = input == "steer-tool-approve";
                            let lost = input == "steer-approval-lost";
                            let tokens = if early { 22 } else if approve { 32 } else if lost { 42 } else { 12 };
                            if early || approve || lost {
                                assert_eq!(data["tools"][1], json!({"type":"mcp","server_label":"fixture_mcp",
                                    "server_url":"https://mcp.example.com/service","require_approval":"always"}));
                            }
                            let request = timeout(Duration::from_secs(5), socket.recv()).await.unwrap().unwrap().unwrap();
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                json!({"type":"response.steer","previous_response_id":parent,"input":"更新"}));
                            let mut output = json!([{"type":"function_call","name":"lookup","call_id":"call_one","arguments":"{}","status":"completed"}]);
                            if early || approve || lost {
                                output.as_array_mut().unwrap().push(json!({"type":"mcp_approval_request",
                                    "id":"mcpr_fixture","server_label":"fixture_mcp","name":"search","arguments":"{}"}));
                            }
                            let accepted = json!({"type":"response.steer.accepted","steer":{"id":"steer_tool","previous_response_id":parent}});
                            let completed = json!({"type":"response.completed","response":{"id":parent,"object":"response","status":"completed",
                                    "output":output,
                                    "usage":{"input_tokens":tokens,"output_tokens":3}}});
                            if early {
                                socket.send(Message::Text(completed.to_string().into())).await.unwrap();
                                timeout(Duration::from_secs(5), async {
                                    tokio::select! {
                                        biased;
                                        unexpected = socket.recv() => panic!("确认转向前收到上游帧：{unexpected:?}"),
                                        _ = observed_early_result.notified() => {}
                                    }
                                }).await.unwrap();
                                socket.send(Message::Text(accepted.to_string().into())).await.unwrap();
                            } else {
                                for event in [accepted, completed] {
                                    socket.send(Message::Text(event.to_string().into())).await.unwrap();
                                }
                            }
                            if !early {
                                let mut pending = json!({"type":"response.steer.pending","reason":"waiting_for_required_input",
                                    "steer":{"id":"steer_tool","previous_response_id":parent},
                                    "required_input":[{"type":"function_call_output","call_id":"call_one","name":"lookup"}]});
                                if approve || lost {
                                    pending["required_input"].as_array_mut().unwrap().push(
                                        json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture"}));
                                }
                                socket.send(Message::Text(pending.to_string().into())).await.unwrap();
                            }
                            if lost {
                                socket.close().await.unwrap();
                                return;
                            }
                            let request = timeout(Duration::from_secs(5), socket.recv()).await.unwrap().unwrap().unwrap();
                            let mut expected = json!({"type":"response.create","model":"private-responses","previous_response_id":parent,
                                "store":false,"input":[{"type":"function_call_output","call_id":"call_one","output":"结果"}]});
                            if early {
                                expected["max_output_tokens"] = 64.into();
                                expected["instructions"] = "请总结函数结果".into();
                                expected["tools"] = json!([data["tools"][1]]);
                                expected["input"].as_array_mut().unwrap().push(
                                    json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":false,"reason":"本次不执行"}));
                                expected["input"].as_array_mut().unwrap().push(
                                    json!({"role":"user","content":[{"type":"input_text","text":"请用两句总结"}]}));
                            }
                            if approve {
                                expected["tools"] = json!([data["tools"][1]]);
                                expected["input"].as_array_mut().unwrap().push(
                                    json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":true}));
                            }
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(), expected);
                            for event in [
                                json!({"type":"response.created","response":{"id":"resp_tool_successor","object":"response","status":"in_progress","output":[]}}),
                                json!({"type":"response.completed","response":{"id":"resp_tool_successor","object":"response","status":"completed",
                                    "output":[{"role":"assistant","content":"完成"}],"usage":{"input_tokens":tokens + 4,"output_tokens":4}}}),
                            ] {
                                socket.send(Message::Text(event.to_string().into())).await.unwrap();
                            }
                            continue;
                        }
                        if input == "steer-disconnected" {
                            let request = timeout(Duration::from_secs(5), socket.recv()).await
                                .unwrap().unwrap().unwrap();
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                json!({"type":"response.steer","previous_response_id":"resp_steer-disconnected","input":"更新"}));
                            for event in [
                                json!({"type":"response.steer.accepted","steer":{
                                    "id":"steer_lost","previous_response_id":"resp_steer-disconnected"}}),
                                json!({"type":"response.completed","response":{"id":"resp_steer-disconnected",
                                    "object":"response","status":"completed","output":[{"role":"assistant","content":"父响应"}],
                                    "usage":{"input_tokens":6,"output_tokens":2}}}),
                            ] {
                                socket.send(Message::Text(event.to_string().into())).await.unwrap();
                            }
                            socket.close().await.unwrap();
                            return;
                        }
                        if input == "steer-rejected" {
                            let request = timeout(Duration::from_secs(5), socket.recv()).await
                                .unwrap().unwrap().unwrap();
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                json!({"type":"response.steer","previous_response_id":"resp_steer-rejected","input":"更新"}));
                            let rejected = json!({"type":"response.steer.failed","steer":{
                                    "previous_response_id":"resp_steer-rejected","input":"更新"},
                                    "error":{"type":"invalid_request_error","code":"steering_not_supported","message":"fixture"}});
                            socket.send(Message::Text(rejected.to_string().into())).await.unwrap();
                            let request = timeout(Duration::from_secs(5), socket.recv()).await
                                .unwrap().unwrap().unwrap();
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                json!({"type":"response.steer","previous_response_id":"resp_steer-rejected","input":"再次更新"}));
                            for event in [
                                json!({"type":"response.steer.accepted","steer":{
                                    "id":"steer_late","previous_response_id":"resp_steer-rejected"}}),
                                json!({"type":"response.completed","response":{"id":"resp_steer-rejected",
                                    "object":"response","status":"completed","output":[{"role":"assistant","content":"父响应"}],
                                    "usage":{"input_tokens":8,"output_tokens":2}}}),
                                json!({"type":"response.steer.failed","steer":{
                                    "id":"steer_late","previous_response_id":"resp_steer-rejected","input":"再次更新"},
                                    "error":{"type":"invalid_request_error","code":"successor_creation_failed","message":"fixture"}}),
                            ] {
                                socket.send(Message::Text(event.to_string().into())).await.unwrap();
                            }
                            continue;
                        }
                        if matches!(input, "steer" | "steer-completed") {
                            let parent = format!("resp_{input}");
                            let (status, tokens) = if input == "steer" { ("incomplete", 7) } else { ("completed", 17) };
                            let mut terminal = json!({"type":format!("response.{status}"),"response":{
                                "id":parent,"object":"response","status":status,
                                "output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"父响应"}]}],
                                "usage":{"input_tokens":tokens,"output_tokens":1}}});
                            if status == "incomplete" {
                                terminal["response"]["incomplete_details"] = json!({"reason":"steered"});
                            }
                            let request = timeout(Duration::from_secs(5), socket.recv()).await
                                .unwrap().unwrap().unwrap();
                            let steer_input = if input == "steer" { media_input() } else { json!("更新") };
                            assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                json!({"type":"response.steer","previous_response_id":parent,"input":steer_input}));
                            let accepted = json!({"type":"response.steer.accepted","steer":{"id":"steer_fixture","previous_response_id":parent}});
                            socket.send(Message::Text(accepted.to_string().into())).await.unwrap();
                            if input == "steer-completed" {
                                for (id, input) in [("steer_discarded", "丢弃"), ("steer_extra", "补充")] {
                                    let request = timeout(Duration::from_secs(5), socket.recv()).await.unwrap().unwrap().unwrap();
                                    assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                        json!({"type":"response.steer","previous_response_id":parent,"input":input}));
                                    let accepted = json!({"type":"response.steer.accepted","steer":{"id":id,"previous_response_id":parent}});
                                    socket.send(Message::Text(accepted.to_string().into())).await.unwrap();
                                }
                            }
                            let mut duplicate = terminal.clone();
                            duplicate["response"]["usage"]["input_tokens"] = 57.into();
                            socket.send(Message::Text(terminal.to_string().into())).await.unwrap();
                            if input == "steer-completed" {
                                let rejected = json!({"type":"response.steer.failed","steer":{
                                    "id":"steer_discarded","previous_response_id":parent,"input":"丢弃"},
                                    "error":{"type":"invalid_request_error","code":"invalid_input","message":"fixture"}});
                                socket.send(Message::Text(rejected.to_string().into())).await.unwrap();
                            }
                            for event in [
                                json!({"type":"response.created","response":{"id":"resp_successor","object":"response","status":"in_progress","output":[]}}),
                                duplicate,
                            ] {
                                socket.send(Message::Text(event.to_string().into())).await.unwrap();
                            }
                            if input == "steer-completed" {
                                let request = timeout(Duration::from_secs(5), socket.recv()).await
                                    .unwrap().unwrap().unwrap();
                                assert_eq!(serde_json::from_str::<Value>(request.to_text().unwrap()).unwrap(),
                                    json!({"type":"response.steer","previous_response_id":"resp_successor","input":"再次更新"}));
                                let accepted = json!({"type":"response.steer.accepted","steer":{
                                    "id":"steer_second","previous_response_id":"resp_successor"}});
                                socket.send(Message::Text(accepted.to_string().into())).await.unwrap();
                            }
                            let event = json!({"type":"response.completed","response":{"id":"resp_successor","object":"response",
                                    "status":"completed",
                                    "output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"后继响应"}]}],
                                    "usage":{"input_tokens":tokens + 4,"output_tokens":3}}});
                            socket.send(Message::Text(event.to_string().into())).await.unwrap();
                            if input == "steer-completed" {
                                for event in [
                                    json!({"type":"response.created","response":{"id":"resp_final","object":"response","status":"in_progress","output":[]}}),
                                    json!({"type":"response.completed","response":{"id":"resp_final","object":"response","status":"completed",
                                        "output":[{"role":"assistant","content":"最终响应"}],
                                        "usage":{"input_tokens":31,"output_tokens":5}}}),
                                ] {
                                    socket.send(Message::Text(event.to_string().into())).await.unwrap();
                                }
                            }
                            continue;
                        } else if input != "client-close" {
                            let (id, output) = if input == "wrong-terminal" {
                                ("resp_other_turn", json!([]))
                            } else {
                                ("resp_invalid-output", json!([{"type":"compaction","encrypted_content":"fixture"}]))
                            };
                            let terminal = json!({"type":"response.completed","response":{
                                "id":id,"object":"response","model":"private-responses",
                                "status":"completed","output":output,"usage":{"input_tokens":47}}});
                            socket.send(Message::Text(terminal.to_string().into())).await.unwrap();
                        }
                        let end = timeout(Duration::from_secs(5), socket.recv()).await.unwrap();
                        assert!(matches!(end, None | Some(Err(_)) | Some(Ok(Message::Close(_)))));
                        if input == "client-close" {
                            observed_disconnect.notify_one();
                        }
                        return;
                    }
                    assert_eq!(connection, usize::from(matches!(input, "four" | "warmup-fail")));
                    if matches!(input, "warmup" | "warmup-fail") {
                        assert_eq!(data["generate"], false);
                    } else {
                        assert!(data.get("generate").is_none());
                    }
                    if input == "warmup-fail" {
                        socket.send(Message::Text(json!({"type":"error",
                            "error":{"code":"fixture_error"}}).to_string().into())).await.unwrap();
                        assert!(matches!(timeout(Duration::from_secs(5), socket.recv()).await.unwrap(),
                            None | Some(Err(_)) | Some(Ok(Message::Close(_)))));
                        return;
                    }
                    let output = if input == "warmup" { json!([]) } else {
                        json!([{"type":"message","role":"assistant",
                            "content":[{"type":"output_text","text":"fixture"}]}])
                    };
                    let event = json!({"type":"response.completed","response":{
                        "id":format!("resp_{input}"),"object":"response","model":"private-responses",
                        "status":"completed","output":output,
                        "usage":{"input_tokens":4,"output_tokens":if input == "warmup" { 0 } else { 2 }}}});
                    socket.send(Message::Text(event.to_string().into())).await.unwrap();
                }
            }).into_response() }
        }
    ));
    let upstream = tokio::spawn(async move { axum::serve(upstream_listener, upstream).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{upstream_address}/private/v1\nOPENAI_API_KEY=upstream-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nRESPONSES_WEBSOCKET_FIXTURE=true\n"
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut socket = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .connect_websocket(
            &format!("ws://{address}/v1/responses"),
            WebSocketConfig::default(),
        )
        .await?;
    let denied =
        json!({"type":"response.create","model":"no-warmup","input":"fixture","generate":false});
    socket
        .send(WebSocketMessage::Text(denied.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let denied: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(denied["error"]["code"], "unsupported_parameter", "{denied}");
    for input in ["warmup", "one", "two", "interrupt", "four", "warmup-fail"] {
        let mut event = json!({"type":"response.create","model":"public-responses","input":input});
        if matches!(input, "warmup" | "warmup-fail") {
            event["generate"] = false.into();
        } else if input == "one" {
            event["previous_response_id"] = "resp_warmup".into();
        } else if input == "two" {
            event["previous_response_id"] = "resp_one".into();
        } else if input == "four" {
            event["previous_response_id"] = "resp_two".into();
        }
        socket
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        if matches!(input, "interrupt" | "warmup-fail") {
            assert_eq!(event["type"], "error");
        } else {
            assert_eq!(event["type"], "response.completed", "{event}");
            assert_eq!(event["response"]["model"], "public-responses");
            assert_eq!(
                event["response"]["usage"]["output_tokens"],
                if input == "warmup" { 0 } else { 2 }
            );
        }
    }
    socket
        .send(WebSocketMessage::Text(
            json!({"type":"response.cancel"}).to_string().into(),
        ))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let rejected: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(rejected["error"]["code"], "unsupported_event", "{rejected}");
    for input in ["wrong-terminal", "invalid-output"] {
        let event = json!({"type":"response.create","model":"public-responses","input":input});
        socket
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
        for kind in ["response.created", "error"] {
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["type"], kind, "{event}");
        }
    }
    for (input, parent_terminal) in [
        ("steer", "response.incomplete"),
        ("steer-completed", "response.completed"),
    ] {
        let request = json!({"type":"response.create","model":"public-responses","input":input,"store":false,"stream_id":input});
        socket
            .send(WebSocketMessage::Text(request.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], "response.created");
        let steer_input = if input == "steer" {
            media_input()
        } else {
            json!("更新")
        };
        let steer = json!({"type":"response.steer","previous_response_id":event["response"]["id"],"input":steer_input});
        if input == "steer" {
            for invalid in [
                json!({"type":"input_image","image_url":"https://example.com/image.png"}),
                json!({"type":"input_file","file_id":"file_other"}),
                json!({"type":"input_file","file_data":"data:application/pdf;base64,AA=="}),
            ] {
                let mut invalid_steer = steer.clone();
                invalid_steer["input"][0]["content"][1] = invalid;
                socket
                    .send(WebSocketMessage::Text(invalid_steer.to_string().into()))
                    .await?;
                let frame = timeout(Duration::from_secs(5), socket.next())
                    .await?
                    .unwrap()?;
                let rejected: Value = serde_json::from_str(frame.to_text()?)?;
                assert_eq!(rejected["error"]["code"], "invalid_input", "{rejected}");
            }
            for token in ["first-caller", "other-caller"] {
                let mut another = Factory::new()?
                    .pending_request()
                    .with_token(token)
                    .connect_websocket(
                        &format!("ws://{address}/v1/responses"),
                        WebSocketConfig::default(),
                    )
                    .await?;
                another
                    .send(WebSocketMessage::Text(steer.to_string().into()))
                    .await?;
                let frame = timeout(Duration::from_secs(5), another.next())
                    .await?
                    .unwrap()?;
                let rejected: Value = serde_json::from_str(frame.to_text()?)?;
                assert_eq!(
                    rejected["error"]["code"], "response_not_found",
                    "{rejected}"
                );
                assert!(rejected.get("stream_id").is_none());
                another.close(None).await?;
            }
        }
        socket
            .send(WebSocketMessage::Text(steer.to_string().into()))
            .await?;
        if input == "steer-completed" {
            for extra in ["丢弃", "补充"] {
                let extra = json!({"type":"response.steer","previous_response_id":"resp_steer-completed","input":extra});
                socket
                    .send(WebSocketMessage::Text(extra.to_string().into()))
                    .await?;
            }
            for id in ["steer_fixture", "steer_discarded"] {
                let frame = timeout(Duration::from_secs(5), socket.next())
                    .await?
                    .unwrap()?;
                let event: Value = serde_json::from_str(frame.to_text()?)?;
                assert_eq!(event["type"], "response.steer.accepted", "{event}");
                assert_eq!(event["steer"]["id"], id, "{event}");
            }
        }
        let expected = if input == "steer-completed" {
            vec![
                "response.steer.accepted",
                parent_terminal,
                "response.steer.failed",
                "response.created",
            ]
        } else {
            vec![
                "response.steer.accepted",
                parent_terminal,
                "response.created",
            ]
        };
        for kind in expected {
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["type"], kind, "{event}");
            if kind == "response.steer.failed" {
                assert_eq!(event["steer"]["id"], "steer_discarded", "{event}");
            }
        }
        if input == "steer-completed" {
            let steer = json!({"type":"response.steer","previous_response_id":"resp_successor","input":"再次更新"});
            socket
                .send(WebSocketMessage::Text(steer.to_string().into()))
                .await?;
            for kind in [
                "response.steer.accepted",
                "response.completed",
                "response.created",
            ] {
                let frame = timeout(Duration::from_secs(5), socket.next())
                    .await?
                    .unwrap()?;
                let event: Value = serde_json::from_str(frame.to_text()?)?;
                assert_eq!(event["type"], kind, "{event}");
            }
        }
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], "response.completed", "{event}");
        let (lane, resume) = if input == "steer" {
            (input, "resume-native")
        } else {
            ("rebuild", "resume-rebuilt")
        };
        let request = json!({"type":"response.create","input":resume,"stream_id":lane,
            "previous_response_id":event["response"]["id"],"store":false});
        socket
            .send(WebSocketMessage::Text(request.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], "response.completed", "{event}");
        assert_eq!(event["response"]["id"], "resp_resumed");
    }
    let event = json!({"type":"response.create","model":"public-responses","input":"steer-rejected",
        "store":false,"stream_id":"reject"});
    socket
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.created");
    let steer = json!({"type":"response.steer","previous_response_id":event["response"]["id"],"input":"更新"});
    socket
        .send(WebSocketMessage::Text(steer.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.steer.failed");
    assert_eq!(event["error"]["code"], "steering_not_supported");
    let steer = json!({"type":"response.steer","previous_response_id":"resp_steer-rejected","input":"再次更新"});
    socket
        .send(WebSocketMessage::Text(steer.to_string().into()))
        .await?;
    for (kind, field, expected) in [
        ("response.steer.accepted", "steer", "steer_late"),
        ("response.completed", "response", "resp_steer-rejected"),
        (
            "response.steer.failed",
            "error",
            "successor_creation_failed",
        ),
    ] {
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], kind);
        assert_eq!(
            event[field][if field == "error" { "code" } else { "id" }],
            expected
        );
    }
    let event = json!({"type":"response.create","input":"resume-rejected","stream_id":"reject",
        "previous_response_id":"resp_steer-rejected","store":false});
    socket
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.completed", "{event}");
    assert_eq!(event["response"]["id"], "resp_resumed");
    let event = json!({"type":"response.create","model":"public-responses","input":"steer-disconnected",
        "store":false,"stream_id":"disconnected"});
    socket
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.created");
    let steer = json!({"type":"response.steer","previous_response_id":event["response"]["id"],"input":"更新"});
    socket
        .send(WebSocketMessage::Text(steer.to_string().into()))
        .await?;
    for kind in ["response.steer.accepted", "response.completed", "error"] {
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], kind, "{event}");
        if kind == "error" {
            assert_eq!(event["error"]["code"], "incomplete_stream");
        }
    }
    let event = json!({"type":"response.create","input":"resume-disconnected","stream_id":"disconnected",
        "previous_response_id":"resp_steer-disconnected","store":false});
    socket
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.completed", "{event}");
    let tool = json!({"type":"mcp","server_label":"fixture_mcp",
        "server_url":"https://mcp.example.com/service","require_approval":"always"});
    for (field, value) in [
        ("server_url", json!("https://other.example.com/service")),
        ("server_label", json!("other")),
        ("require_approval", json!("never")),
        ("headers", json!({"X-Fixture":"unexpected"})),
    ] {
        let mut invalid = tool.clone();
        invalid[field] = value;
        let event = json!({"type":"response.create","model":"public-responses","input":"fixture","tools":[invalid]});
        socket
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["error"]["code"], "unsupported_state", "{event}");
    }
    for input in [
        "steer-tool",
        "steer-tool-early",
        "steer-tool-approve",
        "steer-approval-lost",
    ] {
        let parent = format!("resp_{input}");
        let mut event = json!({"type":"response.create","model":"public-responses","input":input,"store":false,
        "stream_id":input,"tools":[{"type":"function","name":"lookup","parameters":{"type":"object","properties":{}}}]});
        if input == "steer-tool-early" {
            event["max_output_tokens"] = 96.into();
        }
        if input != "steer-tool" {
            event["tools"].as_array_mut().unwrap().push(tool.clone());
        }
        socket
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], "response.created", "{event}");
        let steer = json!({"type":"response.steer","previous_response_id":event["response"]["id"],"input":"更新"});
        socket
            .send(WebSocketMessage::Text(steer.to_string().into()))
            .await?;
        let expected: &[&str] = if input == "steer-tool-early" {
            &["response.completed"]
        } else {
            &[
                "response.steer.accepted",
                "response.completed",
                "response.steer.pending",
            ]
        };
        for &kind in expected {
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["type"], kind, "{event}");
        }
        let continuation = |call_id| {
            json!({"type":"response.create","stream_id":input,"previous_response_id":parent,
        "input":[{"type":"function_call_output","call_id":call_id,"output":"结果"}]})
        };
        if input == "steer-approval-lost" {
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["error"]["code"], "incomplete_stream", "{event}");
            let mut stale = continuation("call_one");
            stale["input"].as_array_mut().unwrap().push(
                json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":true}));
            socket
                .send(WebSocketMessage::Text(stale.to_string().into()))
                .await?;
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(
                event["error"]["code"], "previous_response_not_found",
                "{event}"
            );
            continue;
        }
        socket
            .send(WebSocketMessage::Text(
                continuation("wrong").to_string().into(),
            ))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["error"]["code"], "invalid_input", "{event}");
        let mut request = continuation("call_one");
        if input == "steer-tool-approve" {
            request["input"].as_array_mut().unwrap().push(
                json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":true}));
        }
        if input == "steer-tool-early" {
            request["input"].as_array_mut().unwrap().push(
                json!({"type":"mcp_approval_response","approval_request_id":"unbound","approve":true}));
            socket
                .send(WebSocketMessage::Text(request.to_string().into()))
                .await?;
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["error"]["code"], "invalid_input", "{event}");
            *request["input"].as_array_mut().unwrap().last_mut().unwrap() = json!({"type":"mcp_approval_response","approval_request_id":"mcpr_fixture","approve":false,"reason":"本次不执行"});
            request["input"].as_array_mut().unwrap().push(
                json!({"role":"user","content":[{"type":"input_text","text":"请用两句总结"}]}),
            );
            request["instructions"] = "请总结函数结果".into();
            request["max_output_tokens"] = 128.into();
            socket
                .send(WebSocketMessage::Text(request.to_string().into()))
                .await?;
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["error"]["code"], "unsupported_parameter", "{event}");
            request["max_output_tokens"] = 64.into();
        }
        socket
            .send(WebSocketMessage::Text(request.to_string().into()))
            .await?;
        if input == "steer-tool-early" {
            early_result_checked.notify_one();
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["type"], "response.steer.accepted", "{event}");
        }
        for kind in ["response.created", "response.completed"] {
            let frame = timeout(Duration::from_secs(5), socket.next())
                .await?
                .unwrap()?;
            let event: Value = serde_json::from_str(frame.to_text()?)?;
            assert_eq!(event["type"], kind, "{event}");
            assert_eq!(event["response"]["id"], "resp_tool_successor");
        }
    }
    let mut parallel = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .connect_websocket(
            &format!("ws://{address}/v1/responses"),
            WebSocketConfig::default(),
        )
        .await?;
    for lane in ["parallel-a", "parallel-b"] {
        let event = json!({"type":"response.create","model":"public-responses","input":lane,
            "store":false,"stream_id":lane});
        parallel
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), parallel.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(event["type"], "response.created", "{event}");
        assert_eq!(event["stream_id"], lane);
        assert_eq!(event["response"]["id"], format!("resp_{lane}"));
    }
    for lane in ["parallel-b", "parallel-a"] {
        let event = json!({"type":"response.steer","previous_response_id":format!("resp_{lane}"),
            "input":format!("update-{lane}")});
        parallel
            .send(WebSocketMessage::Text(event.to_string().into()))
            .await?;
    }
    let mut stages = [0, 0];
    for _ in 0..8 {
        let frame = timeout(Duration::from_secs(5), parallel.next())
            .await?
            .unwrap()?;
        let event: Value = serde_json::from_str(frame.to_text()?)?;
        let lane = event["stream_id"].as_str().unwrap();
        let index = match lane {
            "parallel-a" => 0,
            "parallel-b" => 1,
            _ => panic!("未知通道：{event}"),
        };
        let stage = stages[index];
        assert_eq!(
            event["type"],
            [
                "response.steer.accepted",
                "response.completed",
                "response.created",
                "response.completed"
            ][stage]
        );
        let id = if stage < 2 {
            format!("resp_{lane}")
        } else {
            format!("resp_{lane}-successor")
        };
        if stage == 0 {
            assert_eq!(event["steer"]["previous_response_id"], id);
        } else {
            assert_eq!(event["response"]["id"], id);
        }
        stages[index] += 1;
    }
    assert_eq!(stages, [4, 4]);
    parallel.close(None).await?;
    let mut limited = Factory::new()?
        .pending_request()
        .with_token("limited-caller")
        .connect_websocket(
            &format!("ws://{address}/v1/responses"),
            WebSocketConfig::default(),
        )
        .await?;
    let event = json!({"type":"response.create","model":"public-responses","input":"steer-budget","store":false});
    limited
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), limited.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.created", "{event}");
    let steer =
        json!({"type":"response.steer","previous_response_id":"resp_budget","input":"预算不足"});
    limited
        .send(WebSocketMessage::Text(steer.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), limited.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.steer.failed", "{event}");
    assert_eq!(event["error"]["code"], "budget_exceeded");
    budget_checked.notify_one();
    let frame = timeout(Duration::from_secs(5), limited.next())
        .await?
        .unwrap()?;
    let event: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(event["type"], "response.completed", "{event}");
    limited.close(None).await?;
    let event = json!({"type":"response.create","model":"public-responses","input":"client-close","store":true});
    socket
        .send(WebSocketMessage::Text(event.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await?
        .unwrap()?;
    let created: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(created["type"], "response.created");
    let parent = &created["response"]["id"];
    for (steer, code) in [
        (
            json!({"type":"response.steer","previous_response_id":parent,"input":"fixture","stream_id":"other"}),
            "invalid_input",
        ),
        (
            json!({"type":"response.steer","previous_response_id":parent,"input":[{"role":"developer","content":"fixture"}]}),
            "invalid_input",
        ),
        (
            json!({"type":"response.steer","previous_response_id":"resp_other_turn","input":"fixture"}),
            "response_not_found",
        ),
        (
            json!({"type":"response.steer","previous_response_id":parent,"input":[{"role":"user","content":[{"type":"input_text","text":"fixture"}]}]}),
            "unsupported_event",
        ),
    ] {
        socket
            .send(WebSocketMessage::Text(steer.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), socket.next())
            .await?
            .unwrap()?;
        let error: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(error["error"]["code"], code, "{error}");
    }
    socket.close(None).await?;
    let reply = timeout(Duration::from_secs(5), socket.next()).await?;
    assert!(
        matches!(reply, Some(Ok(WebSocketMessage::Close(None)))),
        "{reply:?}"
    );
    timeout(Duration::from_secs(5), disconnected.notified()).await?;
    assert_eq!(connections.load(Ordering::SeqCst), 19);
    let mut rejected = Factory::new()?
        .pending_request()
        .with_token("first-caller")
        .connect_websocket(
            &format!("ws://{address}/v1/responses"),
            WebSocketConfig::default(),
        )
        .await?;
    let request =
        json!({"type":"response.create","model":"public-responses","input":"quota fixture"});
    rejected
        .send(WebSocketMessage::Text(request.to_string().into()))
        .await?;
    let frame = timeout(Duration::from_secs(5), rejected.next())
        .await?
        .unwrap()?;
    let error: Value = serde_json::from_str(frame.to_text()?)?;
    assert_eq!(error["error"]["code"], "upstream_error", "{error}");
    assert!(!error.to_string().contains("private upstream detail"));
    assert_eq!(connections.load(Ordering::SeqCst), 20);
    for expected in 21..=22 {
        let request =
            json!({"type":"response.create","model":"public-responses","input":"conflict"});
        rejected
            .send(WebSocketMessage::Text(request.to_string().into()))
            .await?;
        let frame = timeout(Duration::from_secs(5), rejected.next())
            .await?
            .unwrap()?;
        let error: Value = serde_json::from_str(frame.to_text()?)?;
        assert_eq!(error["error"]["code"], "upstream_error", "{error}");
        assert!(!error.to_string().contains("private upstream detail"));
        assert_eq!(connections.load(Ordering::SeqCst), expected);
    }
    rejected.close(None).await?;
    let report = timeout(Duration::from_secs(5), async {
        loop {
            let usage = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
            usage.assert_successful();
            let report: Value = serde_json::from_str(&usage.stdout).unwrap();
            if report["usage"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["outcome"] == "cancelled" && !row["finished_at"].is_null())
                .count()
                == 3
            {
                break report;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await?;
    let rows = report["usage"].as_array().unwrap();
    assert_eq!(rows.len(), 39, "{report}");
    assert_eq!(
        rows.iter()
            .filter(|row| row["input_tokens"] == 73
                && row["output_tokens"] == 2
                && row["outcome"] == "upstream_error"
                && !row["finished_at"].is_null())
            .count(),
        2
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row["status"] == 429
                && row["outcome"] == "upstream_error"
                && !row["finished_at"].is_null())
            .count(),
        1,
        "{report}"
    );
    let limited = rows
        .iter()
        .filter(|row| row["key"] == "limited")
        .collect::<Vec<_>>();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0]["outcome"], "completed");
    assert!(rows.iter().all(|row| row["input_tokens"] != 57));
    for (input, output) in [
        (7, 1),
        (11, 3),
        (17, 1),
        (21, 3),
        (31, 5),
        (12, 3),
        (16, 4),
        (22, 3),
        (26, 4),
        (32, 3),
        (36, 4),
        (51, 1),
        (52, 2),
        (61, 1),
        (62, 2),
    ] {
        assert_eq!(
            rows.iter()
                .filter(|row| row["input_tokens"] == input
                    && row["output_tokens"] == output
                    && row["outcome"] == "completed")
                .count(),
            1
        );
    }
    assert!(
        rows.iter()
            .any(|row| row["outcome"] == "invalid_upstream_response")
    );
    let warmup = rows.iter().find(|row| row["output_tokens"] == 0).unwrap();
    assert_eq!(warmup["input_tokens"], 4);
    assert_eq!(warmup["model"], "public-responses");
    assert_eq!(warmup["key"], "general");
    assert!(rows.iter().any(|row| row["outcome"] == "upstream_error"));
    let cancelled = rows
        .iter()
        .filter(|row| row["outcome"] == "cancelled")
        .collect::<Vec<_>>();
    assert_eq!(cancelled.len(), 3);
    let charges = report["charges"].as_array().unwrap();
    let rejected = rows
        .iter()
        .filter(|row| row["outcome"] == "steering_rejected")
        .collect::<Vec<_>>();
    assert_eq!(rejected.len(), 2);
    for rejected in rejected {
        assert_eq!(rejected["usage_state"], "not_generated");
        assert!(!rejected["dispatch_started_at"].is_null());
        let rejected_charges = charges
            .iter()
            .filter(|row| row["attempt_id"] == rejected["id"])
            .collect::<Vec<_>>();
        assert_eq!(rejected_charges.len(), 2);
        assert!(
            rejected_charges
                .iter()
                .all(|row| row["state"] == "not_billable" && row["amount"] == "0")
        );
    }
    for cancelled in cancelled {
        assert_eq!(cancelled["usage_state"], "unknown");
        assert!(!cancelled["dispatch_started_at"].is_null());
        assert!(cancelled["output_tokens"].is_null());
        let cost = charges
            .iter()
            .find(|row| row["attempt_id"] == cancelled["id"] && row["direction"] == "cost")
            .unwrap();
        let receivable = charges
            .iter()
            .find(|row| row["attempt_id"] == cancelled["id"] && row["direction"] == "receivable")
            .unwrap();
        assert_eq!(cost["state"], "awaiting_usage");
        assert!(cost["amount"].is_null());
        assert_eq!(receivable["amount"], "0");
    }
    assert_eq!(
        rows.iter()
            .filter(|row| row["outcome"] == "completed")
            .count(),
        27
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row["outcome"] == "incomplete_stream")
            .count(),
        2
    );
    server.abort();
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn async_image_task_reads_are_scoped_to_the_creating_key_and_expiry() -> TestResult {
    use openrust::database::query::Record;
    use sha2::{Digest, Sha256};

    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nBACKGROUND_TEST_PREFIX=igt_\nIMAGE_TASK_FIXTURE=true\n",
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    let digest = Sha256::digest(b"first-caller");
    let scope = format!(
        "{:x}",
        Sha256::new()
            .chain_update(b"ai-gateway.usage")
            .chain_update(digest)
            .chain_update(b"general")
            .finalize()
    );
    let owner = format!(
        "{:x}",
        Sha256::new()
            .chain_update(b"ai-gateway.invocation\0static\0")
            .chain_update(scope)
            .chain_update(b"\0image-tasks")
            .finalize()
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs() as i64;
    let id = format!("imgtask_{}", openrust::support::Str::ulid());
    let rows = db.table("ai_gateway_image_tasks");
    rows.insert(&[Record::from([
        ("id".into(), id.as_str().into()),
        ("owner".into(), owner.into()),
        ("status".into(), "processing".into()),
        ("created_at".into(), now.into()),
        ("expires_at".into(), (now + 600).into()),
    ])])
    .await?;
    let path = format!("/v1/images/tasks/{id}");
    let token = Some("Bearer first-caller");
    assert_eq!(
        send(&mut app, &path, None, None).await?.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&mut app, &path, Some("Bearer other-caller"), None)
            .await?
            .status(),
        StatusCode::NOT_FOUND
    );
    let processing = send(&mut app, &path, token, None).await?;
    processing.assert_ok();
    assert_eq!(processing.headers()["cache-control"], "no-store");
    let processing = processing.try_json::<Value>()?;
    assert_eq!(processing["status"], "processing");
    assert_eq!(processing["task_id"], id);
    for (state, field, code, body) in [
        (
            "completed",
            "result",
            200_i64,
            json!({"data":[{"url":"https://fixture.invalid/image.png"}]}),
        ),
        ("failed", "error", 502, json!({"message":"生成失败"})),
    ] {
        db.table("ai_gateway_image_tasks")
            .r#where("id", "=", id.as_str())
            .update(Record::from([
                ("status".into(), state.into()),
                ("http_status".into(), code.into()),
                ("completed_at".into(), now.into()),
                ("response".into(), body.to_string().into()),
            ]))
            .await?;
        let response = send(&mut app, &path, token, None).await?;
        response.assert_ok();
        let task = response.try_json::<Value>()?;
        assert_eq!(task["status"], state);
        assert_eq!(task["http_status"], code);
        assert_eq!(task[field], body);
    }
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", id.as_str())
        .update(Record::from([("expires_at".into(), now.into())]))
        .await?;
    assert_eq!(
        send(&mut app, &path, token, None).await?.status(),
        StatusCode::NOT_FOUND
    );
    Ok(())
}

#[tokio::test]
async fn async_image_generation_runs_once_and_keeps_the_result_private() -> TestResult {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = hits.clone();
    let received = std::sync::Arc::new(tokio::sync::Notify::new());
    let observed_interrupt = received.clone();
    let router = axum::Router::new().route(
        "/v1/images/generations",
        axum::routing::post(move |headers: http::HeaderMap, bytes: axum::body::Bytes| {
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let interrupted = observed_interrupt.clone();
            async move {
                assert_eq!(headers["authorization"], "Bearer upstream-fixture");
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(body["model"], "private-image");
                if body["prompt"] == "interrupted fixture" {
                    interrupted.notify_one();
                    std::future::pending::<()>().await;
                }
                assert_eq!(body["prompt"], "  image fixture  ");
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    json!({"created":1,"data":[{"b64_json":PNG}]}).to_string(),
                )
            }
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=upstream-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nIMAGE_TASK_FIXTURE=true\nBACKGROUND_TEST_PREFIX=igs_\n"
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    for (path, payload) in [
        (
            "/v1/images/generations/async",
            json!({"model":"fixture-image","prompt":"denied"}),
        ),
        (
            "/v1/images/edits/async",
            json!({"model":"fixture-image","prompt":"denied","image":PNG}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer other-caller")
            .header("accept-language", "ja")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string()))?;
        let denied = app.call(request).await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND, "{path}");
        let error = denied.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "model_not_found", "{path}");
        assert_eq!(
            error["error"]["message"], "モデルを利用できません。",
            "{path}"
        );
    }
    for (model, count, message) in [
        ("fixture-image", 0, "画像の最大枚数を確定できません。"),
        (
            "unpriced-image",
            1,
            "リクエストの最大費用を確定できません。",
        ),
    ] {
        let request = http::Request::post("/v1/images/generations/async")
            .header("authorization", "Bearer first-caller")
            .header("accept-language", "ja")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"model":model,"prompt":"budget fixture","n":count}).to_string(),
            ))?;
        let denied = app.call(request).await?;
        assert_eq!(denied.status(), StatusCode::BAD_REQUEST, "{model}");
        let error = denied.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "budget_unbounded", "{model}");
        assert_eq!(error["error"]["message"], message, "{model}");
    }
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    let response = send(
        &mut app,
        "/v1/images/generations/async",
        Some("Bearer first-caller"),
        Some(json!({"model":"fixture-image","prompt":"  image fixture  "})),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let poll = response.headers()["location"].to_str()?.to_owned();
    assert_eq!(response.try_json::<Value>()?["status"], "processing");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    for (name, flag, held) in [
        ("images", None, "0.04"),
        ("openai", Some("--account"), "0.02"),
    ] {
        let budget = app
            .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
            .await;
        budget.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
            held
        );
    }
    let denied = send(
        &mut app,
        "/v1/images/generations/async",
        Some("Bearer first-caller"),
        Some(json!({"model":"fixture-image","prompt":"queue budget fixture","n":25})),
    )
    .await?;
    assert_eq!(denied.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        denied.try_json::<Value>()?["error"]["code"],
        "budget_exceeded"
    );
    let manager = app.app().make::<openrust::queue::QueueManager>().await?;
    let queue = manager.connection(None)?;
    assert_eq!(queue.size(Some("ai-gateway-images")).await?, 1);
    if std::env::var_os("HORIZON_TEST_REDIS_URL").is_some() {
        app.artisan(["queue:clear", "--queue=ai-gateway-images", "--force"])
            .await
            .assert_successful();
        assert_eq!(queue.size(Some("ai-gateway-images")).await?, 0);
    }
    let task_db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    task_db
        .table("ai_gateway_image_tasks")
        .r#where("id", "=", poll.rsplit('/').next().unwrap())
        .update(openrust::database::query::Record::from([(
            "claim_deadline".into(),
            1_i64.into(),
        )]))
        .await?;
    let dispatch = app.artisan(["ai:gateway:images:dispatch"]).await;
    dispatch.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&dispatch.stdout)?["dispatched"],
        1
    );
    let repeat = app.artisan(["ai:gateway:images:dispatch"]).await;
    repeat.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&repeat.stdout)?["dispatched"],
        0
    );
    run_image_worker(&env_file, &database).await?;
    run_image_worker(&env_file, &database).await?;
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    let result = send(&mut app, &poll, Some("Bearer first-caller"), None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(result["status"], "completed", "{result}");
    let url = result["result"]["data"][0]["url"].as_str().unwrap();
    assert!(result["result"]["data"][0]["b64_json"].is_null());
    let localized_get = |path: &str, token: &str| {
        http::Request::get(path)
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())
    };
    for path in [poll.as_str(), url] {
        let denied = app
            .call(localized_get(path, "Bearer other-caller")?)
            .await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        let error = denied.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "image_task_not_found");
        assert_eq!(error["error"]["message"], "画像タスクが見つかりません。");
    }
    let image = send(&mut app, url, Some("Bearer first-caller"), None).await?;
    image.assert_ok();
    assert_eq!(image.headers()["content-type"], "image/png");
    assert_eq!(
        image.body(),
        openrust::support::Str::from_base64(PNG)?.as_slice()
    );
    let usage = app.artisan(["ai:gateway:usage:list"]).await;
    usage.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&usage.stdout)?["usage"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let id = result["id"].as_str().unwrap();
    let directory = env_file
        .with_extension("storage")
        .join("ai-gateway/image-tasks")
        .join(id);
    assert!(directory.join("0").is_file());
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    db.get_schema_builder()
        .rename("ai_gateway_image_tasks", "image_tasks_fixture")
        .await?;
    let unavailable = app.call(localized_get(&poll, "Bearer first-caller")?).await;
    db.get_schema_builder()
        .rename("image_tasks_fixture", "ai_gateway_image_tasks")
        .await?;
    let unavailable = unavailable?;
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
    let error = unavailable.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "usage_unavailable");
    assert_eq!(
        error["error"]["message"],
        "画像タスクのストレージは一時的に利用できません。"
    );
    let restored = app
        .call(localized_get(&poll, "Bearer first-caller")?)
        .await?;
    restored.assert_ok();
    assert_eq!(restored.try_json::<Value>()?["status"], "completed");
    // 模拟工作进程在保存结果与写入终态之间退出。
    use sha2::{Digest, Sha256};
    let checkpoint = json!({
        "body": result["result"],
        "sha256": [format!("{:x}", Sha256::digest(image.body()))],
    });
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", id)
        .update(openrust::database::query::Record::from([
            ("status".into(), "processing".into()),
            ("claim_deadline".into(), 1_i64.into()),
            ("response".into(), checkpoint.to_string().into()),
        ]))
        .await?;
    let resumed = app.artisan(["ai:gateway:images:recover"]).await;
    resumed.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&resumed.stdout)?["recovered"],
        1
    );
    let resumed = send(&mut app, &poll, Some("Bearer first-caller"), None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(resumed["status"], "completed");
    assert_eq!(resumed["result"], result["result"]);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    let resumed_image = send(&mut app, url, Some("Bearer first-caller"), None).await?;
    assert_eq!(resumed_image.body(), image.body());
    let prune = app.artisan(["ai:gateway:images:prune", "--limit=1"]).await;
    prune.assert_successful();
    assert_eq!(serde_json::from_str::<Value>(&prune.stdout)?["removed"], 0);
    assert!(directory.join("0").is_file());
    let stored_file = directory.join("0");
    let stored_bytes = fs::read(&stored_file)?;
    fs::remove_file(&stored_file)?;
    let unavailable = app.call(localized_get(url, "Bearer first-caller")?).await?;
    fs::write(&stored_file, stored_bytes)?;
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
    let error = unavailable.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "usage_unavailable");
    assert_eq!(
        error["error"]["message"],
        "画像タスクのストレージは一時的に利用できません。"
    );
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", id)
        .update(openrust::database::query::Record::from([(
            "expires_at".into(),
            1_i64.into(),
        )]))
        .await?;
    let expired = app.call(localized_get(url, "Bearer first-caller")?).await?;
    assert_eq!(expired.status(), StatusCode::NOT_FOUND);
    let error = expired.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "image_task_not_found");
    assert_eq!(error["error"]["message"], "画像タスクが見つかりません。");
    for removed in [1, 0] {
        let prune = app.artisan(["ai:gateway:images:prune", "--limit=1"]).await;
        prune.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&prune.stdout)?,
            json!({"removed":removed,"failed":0})
        );
    }
    assert!(!directory.exists());
    assert_eq!(
        db.table("ai_gateway_image_tasks").count_column("*").await?,
        0
    );
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 2);
    let expired = send(
        &mut app,
        "/v1/images/generations/async",
        Some("Bearer first-caller"),
        Some(json!({"model":"fixture-image","prompt":"queued expiry fixture"})),
    )
    .await?;
    assert_eq!(expired.status(), StatusCode::ACCEPTED);
    let location = expired.headers()["location"].to_str()?.to_owned();
    let task = expired.try_json::<Value>()?;
    let expired_id = task["id"].as_str().unwrap();
    let expired_directory = directory.with_file_name(expired_id);
    assert!(expired_directory.join("request").is_file());
    assert_eq!(
        db.table("ai_gateway_image_tasks")
            .r#where("id", "=", expired_id)
            .r#where("status", "=", "queued")
            .update(openrust::database::query::Record::from([(
                "expires_at".into(),
                1_i64.into()
            )]))
            .await?,
        1
    );
    run_image_worker(&env_file, &database).await?;
    assert_eq!(
        send(&mut app, &location, Some("Bearer first-caller"), None)
            .await?
            .status(),
        StatusCode::NOT_FOUND
    );
    for removed in [1, 0] {
        let prune = app.artisan(["ai:gateway:images:prune", "--limit=1"]).await;
        prune.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&prune.stdout)?,
            json!({"removed":removed,"failed":0})
        );
    }
    assert!(!expired_directory.exists());
    for (name, flag) in [("images", None), ("openai", Some("--account"))] {
        let budget = app
            .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
            .await;
        budget.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
            "0"
        );
    }
    assert_eq!(
        db.table("ai_gateway_image_tasks").count_column("*").await?,
        0
    );
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 2);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    for (direction, amount) in [("cost", "0.02"), ("receivable", "0.04")] {
        assert_eq!(
            db.table("ai_gateway_charges")
                .r#where("direction", "=", direction)
                .r#where("state", "=", "priced")
                .r#where("amount", "=", amount)
                .count_column("*")
                .await?,
            1
        );
    }
    let interrupted = send(
        &mut app,
        "/v1/images/generations/async",
        Some("Bearer first-caller"),
        Some(json!({"model":"fixture-image","prompt":"interrupted before dispatch"})),
    )
    .await?;
    assert_eq!(interrupted.status(), StatusCode::ACCEPTED);
    let before_dispatch = interrupted.try_json::<Value>()?;
    let before_dispatch_id = before_dispatch["id"].as_str().unwrap();
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", before_dispatch_id)
        .update(openrust::database::query::Record::from([
            ("status".into(), "processing".into()),
            ("claim_deadline".into(), 1_i64.into()),
        ]))
        .await?;
    for recovered in [1, 0] {
        let recovery = app.artisan(["ai:gateway:images:recover"]).await;
        recovery.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&recovery.stdout)?["recovered"],
            recovered
        );
    }
    for (name, flag) in [("images", None), ("openai", Some("--account"))] {
        let budget = app
            .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
            .await;
        budget.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
            "0"
        );
    }
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    let interrupted = send(
        &mut app,
        "/v1/images/generations/async",
        Some("Bearer first-caller"),
        Some(json!({"model":"fixture-image","prompt":"interrupted fixture"})),
    )
    .await?;
    assert_eq!(interrupted.status(), StatusCode::ACCEPTED);
    let location = interrupted.headers()["location"].to_str()?.to_owned();
    let id = interrupted.try_json::<Value>()?["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let directory = env_file
        .with_extension("storage")
        .join("ai-gateway/image-tasks")
        .join(&id);
    assert!(directory.join("request").is_file());
    let mut worker = tokio::process::Command::new(std::env::current_exe()?)
        .kill_on_drop(true)
        .args(["--ignored", "--exact", "image_worker_process_fixture"])
        .env("BACKGROUND_FIXTURE_ENV", &env_file)
        .env("BACKGROUND_FIXTURE_DB", &database)
        .spawn()?;
    timeout(Duration::from_secs(15), received.notified()).await?;
    for (name, flag, reserved, booked) in [
        ("images", None, "0.04", "0.04"),
        ("openai", Some("--account"), "0.02", "0.02"),
    ] {
        let args = ["ai:gateway:budget:show", name].into_iter().chain(flag);
        let budget = app.artisan(args).await;
        budget.assert_successful();
        let budget: Value = serde_json::from_str(&budget.stdout)?;
        assert_eq!(budget["reserved"], reserved);
        assert_eq!(budget["booked_within_limit"], booked);
    }
    assert_eq!(
        db.table("ai_gateway_usage")
            .where_not_null("dispatch_started_at")
            .where_null("finished_at")
            .count_column("*")
            .await?,
        1
    );
    let result = app.artisan(["ai:gateway:images:recover"]).await;
    result.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&result.stdout)?["recovered"],
        0
    );
    worker.start_kill()?;
    assert!(
        !timeout(Duration::from_secs(10), worker.wait())
            .await??
            .success()
    );
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", id.as_str())
        .update(openrust::database::query::Record::from([(
            "claim_deadline".into(),
            1_i64.into(),
        )]))
        .await?;
    for recovered in [1, 0] {
        let result = app.artisan(["ai:gateway:images:recover"]).await;
        result.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&result.stdout)?["recovered"],
            recovered
        );
    }
    let request = http::Request::get(location.as_str())
        .header("authorization", "Bearer first-caller")
        .header("accept-language", "ja")
        .body(Body::empty())?;
    let task = app.call(request).await?.try_json::<Value>()?;
    assert_eq!(task["status"], "failed", "{task}");
    assert_eq!(task["error"]["code"], "image_task_interrupted");
    assert_eq!(
        task["error"]["message"],
        "画像タスクの実行が中断されました。結果は確認待ちです。"
    );
    assert!(!directory.exists());
    run_image_worker(&env_file, &database).await?;
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 2);
    let request_id = id.strip_prefix("imgtask_").unwrap();
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("request_id", "=", request_id)
            .where_not_null("dispatch_started_at")
            .where_null("finished_at")
            .update(openrust::database::query::Record::from([(
                "started_at".into(),
                1_i64.into()
            )]))
            .await?,
        1
    );
    let lookup = format!("--request-id={request_id}");
    let usage = app.artisan(["ai:gateway:usage:list", &lookup]).await;
    usage.assert_successful();
    let usage: Value = serde_json::from_str(&usage.stdout)?;
    assert_eq!(usage["usage"].as_array().unwrap().len(), 1);
    assert_eq!(usage["usage"][0]["request_id"], request_id);
    for (name, flag, reserved) in [
        ("images", None, "0.04"),
        ("openai", Some("--account"), "0.02"),
    ] {
        let args = ["ai:gateway:budget:recover", name, "--after=1"]
            .into_iter()
            .chain(flag);
        let recovered = app.artisan(args).await;
        recovered.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&recovered.stdout)?["released"],
            0
        );
        let args = ["ai:gateway:budget:show", name].into_iter().chain(flag);
        let budget = app.artisan(args).await;
        budget.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
            reserved
        );
    }
    if matches!(db.get_driver_name(), "pgsql" | "mysql") {
        recover_after_checkpoint_process_exit(&mut app, &db, &env_file, &database, &hits).await?;
    }
    upstream.abort();
    Ok(())
}

async fn recover_after_checkpoint_process_exit(
    app: &mut TestApp,
    db: &openrust::database::Connection,
    env_file: &std::path::Path,
    database: &std::path::Path,
    hits: &std::sync::atomic::AtomicUsize,
) -> TestResult {
    use openrust::database::Value as SqlValue;
    use std::sync::atomic::Ordering;

    let prefix = db.get_table_prefix();
    assert_eq!(prefix, "igs_");
    let table = format!("{prefix}ai_gateway_image_tasks");
    let function = format!("{prefix}pause_image_completion");
    let trigger = format!("{prefix}pause_image_completion_trigger");
    let postgres = db.get_driver_name() == "pgsql";
    if postgres {
        db.unprepared(&format!(
            "CREATE FUNCTION {function}() RETURNS trigger LANGUAGE plpgsql AS
             $$ BEGIN PERFORM pg_sleep(8); RAISE EXCEPTION 'fixture blocks image completion'; END; $$"
        ))
        .await?;
        db.unprepared(&format!(
            "CREATE TRIGGER {trigger} BEFORE UPDATE ON {table}
             FOR EACH ROW WHEN (NEW.status = 'completed') EXECUTE FUNCTION {function}()"
        ))
        .await?;
    } else {
        db.unprepared(&format!(
            "CREATE TRIGGER {trigger} BEFORE UPDATE ON {table} FOR EACH ROW
             BEGIN
                 IF NEW.status = 'completed' THEN
                     DO SLEEP(8);
                     SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'fixture blocks image completion';
                 END IF;
             END"
        ))
        .await?;
    }
    let token = Some("Bearer first-caller");
    let accepted = send(
        app,
        "/v1/images/generations/async",
        token,
        Some(json!({
            "model":"fixture-image","prompt":"  image fixture  "
        })),
    )
    .await?;
    assert_eq!(accepted.status(), StatusCode::ACCEPTED);
    let location = accepted.headers()["location"].to_str()?;
    let data = accepted.try_json::<Value>()?;
    let id = data["id"].as_str().unwrap();
    let mut worker = image_worker(env_file, database)?.spawn()?;
    let checkpoint = timeout(Duration::from_secs(15), async {
        loop {
            let row = db
                .table("ai_gateway_image_tasks")
                .r#where("id", "=", id)
                .first_row()
                .await?
                .expect("已提交图片任务");
            if let Some(SqlValue::Text(response)) = row.get("response") {
                assert_eq!(
                    row.get("status"),
                    Some(&SqlValue::Text("processing".into()))
                );
                break serde_json::from_str::<Value>(response)
                    .map_err(|error| Box::new(error) as Box<dyn Error + Send + Sync>);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await??;
    assert_eq!(checkpoint["sha256"].as_array().unwrap().len(), 1);
    assert!(worker.try_wait()?.is_none());
    worker.start_kill()?;
    assert!(
        !timeout(Duration::from_secs(10), worker.wait())
            .await??
            .success()
    );
    if postgres {
        db.unprepared(&format!("DROP TRIGGER {trigger} ON {table}"))
            .await?;
        db.unprepared(&format!("DROP FUNCTION {function}()"))
            .await?;
    } else {
        db.unprepared(&format!("DROP TRIGGER {trigger}")).await?;
    }
    db.table("ai_gateway_image_tasks")
        .r#where("id", "=", id)
        .update(openrust::database::query::Record::from([(
            "claim_deadline".into(),
            1_i64.into(),
        )]))
        .await?;
    let report = app.artisan(["ai:gateway:images:recover"]).await;
    report.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&report.stdout)?["recovered"],
        1
    );
    let task = send(app, location, token, None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(task["status"], "completed");
    assert_eq!(task["result"], checkpoint["body"]);
    let file = task["result"]["data"][0]["url"].as_str().unwrap();
    let image = send(app, file, token, None).await?;
    image.assert_ok();
    use sha2::{Digest, Sha256};
    assert_eq!(
        checkpoint["sha256"][0],
        format!("{:x}", Sha256::digest(image.body()))
    );
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 3);
    Ok(())
}

#[tokio::test]
async fn async_image_edit_preserves_original_and_mask() -> TestResult {
    use openrust::contracts::http::Kernel;
    use std::sync::Arc;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    const SECOND_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRfoAAAAASUVORK5CYII=";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/images/edits",
        axum::routing::post(
            |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                assert_eq!(headers["authorization"], "Bearer upstream-fixture");
                let content_type = headers["content-type"].to_str().unwrap();
                if content_type.starts_with("multipart/form-data") {
                    let boundary = multer::parse_boundary(content_type).unwrap();
                    let mut parts = multer::Multipart::new(
                        futures_util::stream::once(async move { Ok::<_, std::io::Error>(bytes) }),
                        boundary,
                    );
                    let mut seen = std::collections::BTreeMap::new();
                    let mut images = Vec::new();
                    while let Some(field) = parts.next_field().await.unwrap() {
                        let name = field.name().unwrap().to_owned();
                        let bytes = field.bytes().await.unwrap();
                        if name == "image[]" {
                            images.push(bytes);
                        } else {
                            assert!(seen.insert(name, bytes).is_none());
                        }
                    }
                    let png = openrust::support::Str::from_base64(PNG).unwrap();
                    let second = openrust::support::Str::from_base64(SECOND_PNG).unwrap();
                    assert_eq!(images.len(), 2);
                    assert_eq!(images[0].as_ref(), png);
                    assert_eq!(images[1].as_ref(), second);
                    assert_eq!(seen["mask"].as_ref(), png);
                    assert_eq!(seen["model"].as_ref(), b"private-image");
                    assert_eq!(seen["prompt"].as_ref(), b"  edit fixture  ");
                    assert_eq!(seen["n"].as_ref(), b"1");
                } else {
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["model"], "private-image");
                    assert_eq!(body["image"], format!("data:image/png;base64,{PNG}"));
                    assert_eq!(body["mask"], body["image"]);
                    assert_eq!(body["response_format"], "url");
                    if body["prompt"] == "oversized response" {
                        return (
                            [(http::header::CONTENT_TYPE, "application/json")],
                            json!({"created":1,"data":[{"b64_json":PNG}],
                                "padding":"x".repeat(32 * 1024 * 1024)})
                            .to_string(),
                        );
                    }
                    let url = if body["prompt"] == "json fixture" {
                        "https://assets.fixture.invalid/image.png?signature=fixture"
                    } else {
                        "https://unapproved.fixture.invalid/image.png"
                    };
                    return (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        json!({"created":1,"data":[{"url":url}]}).to_string(),
                    );
                }
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    json!({"created":1,"data":[{"b64_json":PNG}]}).to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=upstream-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nIMAGE_TASK_FIXTURE=true\nBACKGROUND_TEST_PREFIX=ige_\n"
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    let path = "/v1/images/edits/async";
    let token = "Bearer first-caller";
    let impossible = send(
        &mut app,
        path,
        Some(token),
        Some(json!({"model":"fixture-image","prompt":"exceeds daily budget","image":format!("data:image/png;base64,{PNG}"),"n":5})),
    )
    .await?;
    assert_eq!(impossible.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        impossible.try_json::<Value>()?["error"]["code"],
        "budget_exceeded"
    );
    for (content_type, body, code, message) in [
        (
            "application/json",
            json!({"model":"fixture-image","prompt":"fixture","image":{"file_id":"other"}})
                .to_string(),
            "invalid_request",
            "画像タスクにはプロンプトと有効な非ストリーミング入力が必要です。",
        ),
        (
            "multipart/form-data; boundary=fixture",
            "--fixture\r\nContent-Disposition: form-data; name=\"prompt\"\r\n\r\nfixture\r\n--fixture--\r\n"
                .to_owned(),
            "invalid_multipart",
            "画像編集には有効な元画像とマスクのフィールドが必要です。",
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", token)
            .header("accept-language", "ja")
            .header("content-type", content_type)
            .body(Body::from(body))?;
        let invalid = app.call(request).await?;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        let error = invalid.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code);
        assert_eq!(error["error"]["message"], message);
    }
    let image = format!("data:image/png;base64,{PNG}");
    let json = send(
        &mut app,
        path,
        Some(token),
        Some(json!({
            "model":"fixture-image","prompt":"json fixture","image":image,"mask":image,"response_format":"url"
        })),
    )
    .await?;
    assert_eq!(json.status(), StatusCode::ACCEPTED);
    let denied = send(&mut app, path, Some(token), Some(json!({
        "model":"fixture-image","prompt":"unapproved","image":image,"mask":image,"response_format":"url"
    }))).await?;
    assert_eq!(denied.status(), StatusCode::ACCEPTED);
    let oversized = send(&mut app, path, Some(token), Some(json!({
        "model":"fixture-image","prompt":"oversized response","image":image,"mask":image,"response_format":"url"
    }))).await?;
    assert_eq!(oversized.status(), StatusCode::ACCEPTED);
    let boundary = "image-edit-fixture";
    let mut multipart = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nfixture-image\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"prompt\"\r\n\r\n  edit fixture  \r\n"
    ).into_bytes();
    let png = openrust::support::Str::from_base64(PNG)?;
    let second = openrust::support::Str::from_base64(SECOND_PNG)?;
    for (name, contents) in [
        ("image[]", png.as_slice()),
        ("image[]", second.as_slice()),
        ("mask", png.as_slice()),
    ] {
        multipart.extend(format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"fixture.png\"\r\nContent-Type: image/png\r\n\r\n"
        ).as_bytes());
        multipart.extend_from_slice(contents);
        multipart.extend_from_slice(b"\r\n");
    }
    let multipart_request = |count: &str| {
        let mut body = multipart.clone();
        body.extend(format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"n\"\r\n\r\n{count}\r\n--{boundary}--\r\n"
        ).as_bytes());
        http::Request::post(path)
            .header("authorization", token)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))
    };
    let mut impossible_request = multipart_request("5")?;
    impossible_request.headers_mut().insert(
        http::header::ACCEPT_LANGUAGE,
        http::HeaderValue::from_static("ja"),
    );
    let impossible = app.call(impossible_request).await?;
    assert_eq!(impossible.status(), StatusCode::TOO_MANY_REQUESTS);
    let error = impossible.try_json::<Value>()?;
    assert_eq!(error["error"]["code"], "budget_exceeded");
    assert_eq!(
        error["error"]["message"],
        "画像タスクの最大費用が日次予算を超えています。"
    );
    assert_eq!(
        app.call(multipart_request("0")?).await?.status(),
        StatusCode::BAD_REQUEST
    );
    let multipart = app.call(multipart_request("1")?).await?;
    assert_eq!(
        multipart.status(),
        StatusCode::ACCEPTED,
        "{}",
        String::from_utf8_lossy(multipart.body())
    );
    run_image_worker(&env_file, &database).await?;
    assert_eq!(fs::read(env_file.with_extension("asset-downloads"))?, b"1");
    let reader = background_app(&env_file, &database)?;
    let overrides = reader.app().lang_path("vendor/ai-gateway/fr");
    fs::create_dir_all(&overrides)?;
    let french = "Le traitement de cette image a échoué.";
    fs::write(
        overrides.join("errors.json"),
        json!({"image_task_failed":french}).to_string(),
    )?;
    let mut kernel = reader.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    for rejected in [denied, oversized] {
        let location = rejected.headers()["location"].to_str()?;
        let mut reads = Vec::new();
        for locale in [
            "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th",
            "tr", "vi", "zh-Hans", "zh-Hant", "sv",
        ] {
            let resource_locale = if locale == "sv" { "en" } else { locale };
            let catalog: Value = serde_json::from_slice(&fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("lang")
                    .join(resource_locale)
                    .join("errors.json"),
            )?)?;
            let message = if locale == "fr" {
                french.to_owned()
            } else {
                catalog["image_task_failed"].as_str().unwrap().to_owned()
            };
            let request = http::Request::get(location)
                .header("authorization", token)
                .header("accept-language", locale)
                .body(axum::body::Body::empty())?;
            let kernel = Arc::clone(&kernel);
            reads.push(async move {
                let response = kernel.handle_transport(request).await;
                assert_eq!(response.status(), StatusCode::OK, "{locale}");
                assert_eq!(response.headers()["cache-control"], "no-store", "{locale}");
                let body = axum::body::to_bytes(response.into_body(), 8192).await?;
                let task: Value = serde_json::from_slice(&body)?;
                assert_eq!(task["status"], "failed", "{locale}");
                assert_eq!(task["error"]["code"], "image_task_failed", "{locale}");
                assert_eq!(task["error"]["message"], message, "{locale}");
                Ok::<_, Box<dyn Error + Send + Sync>>(())
            });
        }
        futures_util::future::try_join_all(reads).await?;
        assert_eq!(
            send(&mut app, &format!("{location}/files/0"), Some(token), None)
                .await?
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    for submitted in [json, multipart] {
        let location = submitted.headers()["location"].to_str()?;
        let result = send(&mut app, location, Some(token), None)
            .await?
            .try_json::<Value>()?;
        assert_eq!(result["status"], "completed", "{result}");
        let file = result["result"]["data"][0]["url"].as_str().unwrap();
        assert_eq!(
            send(&mut app, file, Some("Bearer other-caller"), None)
                .await?
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            send(&mut app, file, Some(token), None).await?.body(),
            png.as_slice()
        );
    }
    for (count, code, message) in [
        (
            2,
            "upstream_budget_exceeded",
            "上流アカウントのコスト予算が不足しています。",
        ),
        (3, "budget_exceeded", "グループの予算が不足しています。"),
    ] {
        let request = http::Request::post(path)
            .header("authorization", token)
            .header("accept-language", "ja")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({
                    "model":"fixture-image","prompt":"over budget","image":image,"mask":image,"n":count
                })
                .to_string(),
            ))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let error = response.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code);
        assert_eq!(error["error"]["message"], message);
    }
    run_image_worker(&env_file, &database).await?;
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    // 上游四次产图，只有两次成功交付。
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 8);
    for (direction, amount) in [("cost", "0.02"), ("receivable", "0.04")] {
        assert_eq!(
            db.table("ai_gateway_charges")
                .r#where("direction", "=", direction)
                .r#where("state", "=", "priced")
                .r#where("amount", "=", amount)
                .count_column("*")
                .await?,
            if direction == "cost" { 4 } else { 2 }
        );
    }
    assert_eq!(
        db.table("ai_gateway_charges")
            .r#where("direction", "=", "receivable")
            .r#where("state", "=", "not_billable")
            .r#where("amount", "=", "0")
            .count_column("*")
            .await?,
        2
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
#[ignore = "需要可访问公共 HTTPS 图片夹具"]
async fn async_image_task_downloads_over_https() -> TestResult {
    const SOURCE: &str = "https://httpbin.org/image/png";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/images/generations",
        axum::routing::post(|| async {
            (
                [(http::header::CONTENT_TYPE, "application/json")],
                json!({"created":1,"data":[{"url":SOURCE}]}).to_string(),
            )
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let env_file = files.path().join("gateway.env");
    fs::write(
        &env_file,
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=upstream-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nIMAGE_TASK_FIXTURE=true\nIMAGE_TASK_HTTPS_FIXTURE=true\nBACKGROUND_TEST_PREFIX=igh_\n"
        ),
    )?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    let token = Some("Bearer first-caller");
    let accepted = send(
        &mut app,
        "/v1/images/generations/async",
        token,
        Some(json!({
            "model":"fixture-image","prompt":"HTTPS fixture","response_format":"url"
        })),
    )
    .await?;
    assert_eq!(accepted.status(), StatusCode::ACCEPTED);
    run_image_worker(&env_file, &database).await?;
    let task = send(
        &mut app,
        accepted.headers()["location"].to_str()?,
        token,
        None,
    )
    .await?
    .try_json::<Value>()?;
    assert_eq!(task["status"], "completed", "{task}");
    let path = task["result"]["data"][0]["url"].as_str().unwrap();
    assert!(path.starts_with("/v1/images/tasks/"));
    let image = send(&mut app, path, token, None).await?;
    image.assert_ok();
    assert_eq!(image.headers()["content-type"], "image/png");
    assert!(image.body().starts_with(b"\x89PNG\r\n\x1a\n"));
    let independent = openrust::http::client::Factory::new()?
        .pending_request()
        .without_redirecting()
        .get(SOURCE)
        .await?;
    assert_eq!(image.body(), independent.body()?.as_ref());
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn disabled_routes_are_unavailable() -> TestResult {
    let mut app = fixture()?;
    let response = app.get("/v1/models").await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    Ok(())
}

#[tokio::test]
async fn background_response_keeps_one_usage_attempt_across_status_reads() -> TestResult {
    background_response(BackgroundResponseCase::Poll).await
}

#[tokio::test]
async fn background_response_resumes_an_interrupted_stream_and_settles_once() -> TestResult {
    background_response(BackgroundResponseCase::Stream).await
}

#[tokio::test]
async fn background_response_recovers_without_client_polling() -> TestResult {
    background_response(BackgroundResponseCase::Recover).await
}

#[tokio::test]
async fn background_response_expiry_preserves_provider_cost_for_reconciliation() -> TestResult {
    background_response(BackgroundResponseCase::Expire).await
}

#[tokio::test]
async fn background_response_cancellation_settles_only_provider_cost() -> TestResult {
    background_response(BackgroundResponseCase::Cancel).await
}

enum BackgroundResponseCase {
    Poll,
    Stream,
    Recover,
    Expire,
    Cancel,
}

async fn background_response(case: BackgroundResponseCase) -> TestResult {
    use BackgroundResponseCase::*;
    let streaming = matches!(case, Stream);
    let recovery = matches!(case, Recover | Expire);
    let expiry = matches!(case, Expire);
    let cancellation = matches!(case, Cancel);
    let window = if streaming {
        "soonest"
    } else if recovery || cancellation {
        "2h"
    } else {
        "8h"
    };
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        let input_items = "GET /private/v1/responses/resp_fixture/input_items HTTP/1.1";
        let json_requests = [
            ("POST /private/v1/responses HTTP/1.1", "queued"),
            (
                "GET /private/v1/responses/resp_fixture HTTP/1.1",
                "in_progress",
            ),
            (
                "GET /private/v1/responses/resp_fixture HTTP/1.1",
                "completed",
            ),
            (
                "GET /private/v1/responses/resp_fixture HTTP/1.1",
                "completed",
            ),
            (input_items, "items"),
            ("POST /private/v1/responses HTTP/1.1", "continued"),
        ];
        let stream_requests = [
            ("POST /private/v1/responses HTTP/1.1", "in_progress"),
            (
                "GET /private/v1/responses/resp_fixture?stream=true&starting_after=1 HTTP/1.1",
                "mismatched_event",
            ),
            (
                "GET /private/v1/responses/resp_fixture?stream=true&starting_after=1 HTTP/1.1",
                "completed",
            ),
            (
                "GET /private/v1/responses/resp_fixture?stream=true&starting_after=1 HTTP/1.1",
                "completed",
            ),
        ];
        let mut cancel_requests = json_requests.to_vec();
        let cancel_path = "POST /private/v1/responses/resp_fixture/cancel HTTP/1.1";
        let cancellation_requests = [
            json_requests[0],
            (cancel_path, "cancelled_partial"),
            (cancel_path, "cancelled"),
            (cancel_path, "cancelled"),
        ];
        cancel_requests.splice(
            3..4,
            [(cancel_path, "completed"), (cancel_path, "completed")],
        );
        cancel_requests.insert(
            1,
            (
                "GET /private/v1/responses/resp_fixture HTTP/1.1",
                "invalid_output",
            ),
        );
        cancel_requests.insert(2, (cancel_path, "invalid_output"));
        cancel_requests.push(("POST /private/v1/responses HTTP/1.1", "invalid_object"));
        let mut recovery_requests = json_requests[..3].to_vec();
        let expiry_requests = [
            json_requests[0],
            json_requests[1],
            json_requests[1],
            json_requests[2],
            json_requests[3],
        ];
        recovery_requests.insert(2, (json_requests[2].0, "completed_without_usage"));
        recovery_requests.insert(
            2,
            (
                "GET /private/v1/responses/resp_fixture HTTP/1.1",
                "invalid_object",
            ),
        );
        let requests = if streaming {
            &stream_requests[..]
        } else if cancellation {
            &cancellation_requests[..]
        } else if recovery && !expiry {
            &recovery_requests[..]
        } else if expiry {
            &expiry_requests[..]
        } else {
            &cancel_requests[..]
        };
        for &(request, status) in requests {
            let (socket, _) = timeout(Duration::from_secs(45), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), request);
            let mut length = 0;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await.unwrap();
            if status == "continued" {
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["previous_response_id"], "resp_fixture");
                assert_eq!(
                    body["input"][0],
                    json!({"type":"item_reference","id":"msg_fixture"})
                );
            } else if request == "POST /private/v1/responses HTTP/1.1" {
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["background"], true);
                assert_eq!(body["store"], true);
                assert_eq!(body["stream"].as_bool().unwrap_or(false), streaming);
                if !streaming {
                    assert_eq!(body["service_tier"], "default");
                    assert_eq!(body["background_options"]["completion_window"], window);
                    let continuation = body["background_options"]["continuation_id"]
                        .as_str()
                        .unwrap();
                    assert_eq!(continuation.len(), 64);
                    assert_ne!(continuation, "fixture-workflow");
                }
            }
            let usage = if matches!(
                status,
                "completed"
                    | "cancelled"
                    | "mismatched_event"
                    | "invalid_output"
                    | "invalid_object"
            ) {
                json!({"input_tokens":14,"output_tokens":2,"total_tokens":16})
            } else {
                Value::Null
            };
            let response = json!({"id":"resp_fixture","object":"response","model":"private-responses",
                                 "status":status,"usage":usage,"output":[]});
            let (content_type, reply) = if streaming {
                let delta = json!({"type":"response.output_text.delta","sequence_number":1,"delta":"fixture"});
                let event = if status == "mismatched_event" {
                    let mut response = response;
                    response["status"] = json!("completed");
                    json!({"type":"response.completed","sequence_number":2,
                           "response_id":"resp_unrelated","response":response})
                } else if status == "completed" {
                    json!({"type":"response.completed","sequence_number":2,"response":response})
                } else {
                    json!({"type":"response.created","sequence_number":0,"response":response})
                };
                let reply = if matches!(status, "completed" | "mismatched_event") {
                    format!("data: {delta}\n\ndata: {event}\n\n")
                } else {
                    format!("data: {event}\n\ndata: {delta}\n\n")
                };
                ("text/event-stream", reply)
            } else if status == "invalid_object" {
                let mut response = response;
                response["object"] = json!("invalid");
                response["status"] = json!("completed");
                ("application/json", response.to_string())
            } else if status == "cancelled_partial" {
                let mut response = response;
                response["status"] = json!("cancelled");
                response["usage"] = json!({"input_tokens":14});
                ("application/json", response.to_string())
            } else if status == "completed_without_usage" {
                let mut response = response;
                response["status"] = json!("completed");
                ("application/json", response.to_string())
            } else if status == "invalid_output" {
                let mut response = response;
                response["status"] = json!("completed");
                response["output"] = json!([{"type":"compaction","encrypted_content":"fixture"}]);
                ("application/json", response.to_string())
            } else if status == "items" {
                (
                    "application/json",
                    json!({"object":"list","has_more":false,
                    "first_id":"msg_fixture","last_id":"msg_fixture","data":[
                    {"id":"msg_fixture","type":"message","role":"user","content":[
                        {"type":"input_text","text":"fixture"}]}]})
                    .to_string(),
                )
            } else if status == "continued" {
                (
                    "application/json",
                    json!({"object":"response","id":"resp_followup",
                    "previous_response_id":"resp_fixture","model":"private-responses",
                    "status":"completed","output":[],"usage":{"input_tokens":2,"output_tokens":1}})
                    .to_string(),
                )
            } else {
                ("application/json", response.to_string())
            };
            let http_status = match status {
                "in_progress" if recovery => "404 Not Found",
                "completed" if expiry => "410 Gone",
                _ => "200 OK",
            };
            let head = format!(
                "HTTP/1.1 {http_status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nx-request-id: req_background_fixture\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket.get_mut().write_all(reply.as_bytes()).await.unwrap();
        }
    });
    let files = tempfile::tempdir()?;
    let database = files.path().join("background.sqlite");
    fs::File::create(&database)?;
    let environment = format!(
        "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/private/v1\nOPENAI_API_KEY=upstream-fixture\nCALLER_GENERAL=first-caller\nCALLER_LIMITED=limited-caller\nCALLER_OTHER=other-caller\nBACKGROUND_TEST_PREFIX={}\n",
        if streaming {
            "bgs_"
        } else if cancellation {
            "bgc_"
        } else if expiry {
            "bge_"
        } else if recovery {
            "bgr_"
        } else {
            "bgj_"
        },
    );
    let env_file = files.path().join("gateway.env");
    let queued_recovery = recovery;
    let environment = if queued_recovery {
        format!("{environment}POLL_QUEUE_FIXTURE=true\n")
    } else {
        environment
    };
    fs::write(&env_file, environment)?;
    let mut app = background_app(&env_file, &database)?;
    migrate_fixture(&mut app).await?;
    // 分开轮询应用引导和请求场景，避免两者的临时值同时占用 Windows 测试线程栈。
    Box::pin(verify_background_response(
        case, window, app, env_file, database, upstream,
    ))
    .await
}

async fn verify_background_response(
    case: BackgroundResponseCase,
    window: &str,
    mut app: TestApp,
    env_file: std::path::PathBuf,
    database: std::path::PathBuf,
    upstream: tokio::task::JoinHandle<()>,
) -> TestResult {
    use BackgroundResponseCase::*;
    let streaming = matches!(case, Stream);
    let recovery = matches!(case, Recover | Expire);
    let expiry = matches!(case, Expire);
    let cancellation = matches!(case, Cancel);
    let token = "Bearer first-caller";
    let read_stream = |bytes: &[u8]| -> Vec<Value> {
        std::str::from_utf8(bytes)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .map(|data| serde_json::from_str(data).unwrap())
            .collect()
    };
    for invalid in [
        json!({"background":false,"background_options":{"completion_window":"2h"}}),
        json!({"background":true,"background_options":{"completion_window":"2h"},"stream":true}),
        json!({"background":true,"background_options":{"completion_window":"8h"},"service_tier":"priority"}),
        json!({"background":true,"background_options":{"completion_window":"1h"}}),
    ] {
        let mut body = json!({"model":"public-responses","input":"fixture"});
        body.as_object_mut()
            .unwrap()
            .extend(invalid.as_object().unwrap().clone());
        assert_eq!(
            send(&mut app, "/v1/responses", Some(token), Some(body))
                .await?
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    if recovery {
        let response = send(
            &mut app,
            "/v1/responses",
            Some(token),
            Some(
                json!({"model":"public-responses","input":"fixture","background":true,
                "background_options":{"completion_window":"8h"}}),
            ),
        )
        .await?;
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "budget_unbounded"
        );
    }
    let created = if streaming {
        let body = background_process("/v1/responses", &env_file, &database).await?;
        let events = read_stream(&body);
        assert_eq!(events[0]["type"], "response.created");
        assert_eq!(events[1]["sequence_number"], 1);
        assert_eq!(events.len(), 3, "上游中断应结束下游流");
        events[0]["response"].clone()
    } else {
        let response = send(
            &mut app,
            "/v1/responses",
            Some(token),
            Some(json!({"model":"public-responses","input":"fixture","background":true,
                "service_tier":"auto",
                "background_options":{"completion_window":window,"continuation_id":"fixture-workflow"}})),
        )
        .await?;
        response.assert_ok();
        let response = response.try_json::<Value>()?;
        assert_eq!(response["status"], "queued");
        response
    };
    let id = created["id"].as_str().unwrap();
    assert_ne!(id, "resp_fixture");
    if cancellation {
        let db = app
            .app()
            .make::<openrust::database::DatabaseManager>()
            .await?
            .connection(None)?;
        db.get_schema_builder()
            .rename("ai_gateway_usage", "gateway_usage_fixture")
            .await?;
        let failed_delete = http::Request::delete(format!("/v1/responses/{id}"))
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let unavailable = app.call(failed_delete).await;
        db.get_schema_builder()
            .rename("gateway_usage_fixture", "ai_gateway_usage")
            .await?;
        let unavailable = unavailable?;
        assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);
        let error = unavailable.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "usage_unavailable");
        assert_eq!(
            error["error"]["message"],
            "バックグラウンドレスポンスの使用量を現在保存できません。"
        );

        let pending_delete = http::Request::delete(format!("/v1/responses/{id}"))
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let rejected = app.call(pending_delete).await?;
        assert_eq!(rejected.status(), StatusCode::CONFLICT);
        let error = rejected.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "response_pending");
        assert_eq!(
            error["error"]["message"],
            "先にバックグラウンドレスポンスの最終状態を確認するか、キャンセルしてください。"
        );
        for (name, flag) in [("team", None), ("openai", Some("--account"))] {
            let balance = app
                .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
                .await;
            balance.assert_successful();
            assert_eq!(
                serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
                "0.15"
            );
        }
        let cancel = format!("/v1/responses/{id}/cancel");
        let partial = send(&mut app, &cancel, Some(token), Some(json!({}))).await?;
        partial.assert_ok();
        assert_eq!(partial.try_json::<Value>()?["status"], "cancelled");
        let pending = app.artisan(["ai:gateway:usage:list"]).await;
        pending.assert_successful();
        let pending: Value = serde_json::from_str(&pending.stdout)?;
        assert_eq!(pending["usage"].as_array().unwrap().len(), 1);
        assert!(pending["usage"][0]["finished_at"].is_null());
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0.15"
        );
        for _ in 0..2 {
            let response = send(&mut app, &cancel, Some(token), Some(json!({}))).await?;
            response.assert_ok();
            assert_eq!(response.try_json::<Value>()?["status"], "cancelled");
        }
        let result = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
        result.assert_successful();
        let report: Value = serde_json::from_str(&result.stdout)?;
        assert_eq!(report["usage"].as_array().unwrap().len(), 1);
        assert_eq!(report["usage"][0]["outcome"], "background_cancelled");
        assert_eq!(report["usage"][0]["output_tokens"], 2);
        let charges = report["charges"].as_array().unwrap();
        assert_eq!(charges.len(), 2);
        for (direction, state, amount) in [
            ("cost", "priced", "0.09"),
            ("receivable", "not_billable", "0"),
        ] {
            let charge = charges
                .iter()
                .find(|charge| charge["direction"] == direction)
                .unwrap();
            assert_eq!(charge["state"], state);
            assert_eq!(charge["amount"], amount);
        }
        for (name, flag, booked) in [("team", None, "0"), ("openai", Some("--account"), "0.09")] {
            let balance = app
                .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
                .await;
            balance.assert_successful();
            let balance: Value = serde_json::from_str(&balance.stdout)?;
            assert_eq!(balance["reserved"], "0");
            assert_eq!(balance["booked_within_limit"], booked);
        }
        upstream.await?;
        return Ok(());
    }
    if recovery {
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0.15"
        );
    }
    if expiry {
        let path = format!("/v1/responses/{id}");
        let missing = send(&mut app, &path, Some(token), None).await?;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            missing.try_json::<Value>()?["error"]["code"],
            "response_not_found"
        );
        let usage = app.artisan(["ai:gateway:usage:list"]).await;
        usage.assert_successful();
        let usage: Value = serde_json::from_str(&usage.stdout)?;
        assert_eq!(usage["usage"].as_array().unwrap().len(), 1);
        assert!(usage["usage"][0]["finished_at"].is_null());
        let balance = app.artisan(["ai:gateway:budget:show", "team"]).await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0.15"
        );
    }
    for (query, message) in [
        ("stream=maybe", "stream は真偽値で指定してください。"),
        (
            "starting_after=1",
            "starting_after を使うにはストリームの再開が必要です。",
        ),
        (
            "stream=true&starting_after=-1",
            "starting_after は非負の整数で指定してください。",
        ),
        (
            "stream=true&stream=false",
            "レスポンスのクエリパラメーターが無効か、重複しています。",
        ),
        (
            "stream=true&starting_after=1&%73tarting_after=2",
            "レスポンスのクエリパラメーターが無効か、重複しています。",
        ),
        (
            "stream=true&starting_after=18446744073709551616",
            "starting_after は非負の整数で指定してください。",
        ),
        (
            "stream=false&starting_after=1",
            "starting_after を使うにはストリームの再開が必要です。",
        ),
    ] {
        let invalid = format!("/v1/responses/{id}?{query}");
        let request = http::Request::get(invalid)
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let error = response.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "unsupported_parameter");
        assert_eq!(error["error"]["message"], message);
    }
    if !streaming {
        let request = http::Request::get(format!("/v1/responses/{id}?stream=true"))
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let rejected = app.call(request).await?;
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let error = rejected.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "unsupported_state");
        assert_eq!(
            error["error"]["message"],
            "ストリーミングモードで作成したバックグラウンドレスポンスのみ再開できます。"
        );
    }
    let path = if streaming {
        format!("/v1/responses/{id}?stream=true&starting_after=1")
    } else {
        format!("/v1/responses/{id}")
    };
    assert_eq!(
        send(&mut app, &path, Some("Bearer other-caller"), None)
            .await?
            .status(),
        StatusCode::NOT_FOUND
    );

    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    assert_eq!(
        db.table("ai_gateway_usage")
            .where_null("finished_at")
            .count_column("*")
            .await?,
        1
    );
    if streaming {
        let body = background_process(&path, &env_file, &database).await?;
        let events = read_stream(&body);
        assert_eq!(events.len(), 1);
        assert!(events[0].get("error").is_some());
        assert_eq!(
            db.table("ai_gateway_usage")
                .where_null("finished_at")
                .count_column("*")
                .await?,
            1
        );
    }
    if !streaming && !recovery {
        let cancel = format!("/v1/responses/{id}/cancel");
        for (endpoint, payload) in [(path.as_str(), None), (cancel.as_str(), Some(json!({})))] {
            assert_eq!(
                send(&mut app, endpoint, Some(token), payload)
                    .await?
                    .status(),
                StatusCode::BAD_GATEWAY
            );
            assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
            assert_eq!(
                db.table("ai_gateway_usage")
                    .where_null("finished_at")
                    .count_column("*")
                    .await?,
                1
            );
        }
    }
    let statuses = if recovery {
        let expected = if expiry {
            &[(1, 0, 0, 0, 0), (0, 0, 1, 0, 0), (0, 0, 0, 0, 0)][..]
        } else {
            &[
                (1, 0, 0, 0, 0),
                (0, 0, 0, 1, 0),
                (0, 0, 0, 0, 1),
                (0, 1, 0, 0, 0),
                (0, 0, 0, 0, 0),
            ][..]
        };
        for &(missing, settled, expired, unavailable, pending) in expected {
            db.table("ai_gateway_usage")
                .update(openrust::database::query::Record::from([(
                    "background_poll_at".into(),
                    0_i64.into(),
                )]))
                .await?;
            let command = if expiry {
                "ai:gateway:responses:recover"
            } else {
                "ai:gateway:poll:dispatch"
            };
            let result = app.artisan([command, "--limit=1"]).await;
            result.assert_successful();
            let expected = missing + settled + expired + unavailable + pending;
            assert_eq!(
                serde_json::from_str::<Value>(&result.stdout)?["dispatched"],
                expected
            );
            let duplicate = app.artisan([command, "--limit=1"]).await;
            duplicate.assert_successful();
            assert_eq!(
                serde_json::from_str::<Value>(&duplicate.stdout)?["dispatched"],
                0
            );
            let status = timeout(
                Duration::from_secs(45),
                image_worker(&env_file, &database)?
                    .env("BACKGROUND_FIXTURE_POLL", "1")
                    .status(),
            )
            .await??;
            assert!(status.success());
            if missing == 1 || pending == 1 {
                for (name, flag) in [("team", None), ("openai", Some("--account"))] {
                    if flag.is_none() && !expiry {
                        continue;
                    }
                    let balance = app
                        .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
                        .await;
                    balance.assert_successful();
                    assert_eq!(
                        serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
                        "0.15",
                        "{name}"
                    );
                }
            }
            assert_eq!(
                db.table("ai_gateway_usage")
                    .where_null("finished_at")
                    .count_column("*")
                    .await?,
                u64::from(missing == 1 || unavailable == 1 || pending == 1)
            );
        }
        &[][..]
    } else if streaming {
        &["completed", "completed"][..]
    } else {
        &["in_progress", "completed", "completed", "completed"][..]
    };
    for (index, &status) in statuses.iter().enumerate() {
        let response = if streaming {
            let body = background_process(&path, &env_file, &database).await?;
            let events = read_stream(&body);
            assert_eq!(events.len(), 1);
            assert_eq!(events[0]["type"], "response.completed");
            assert_eq!(events[0]["sequence_number"], 2);
            events[0]["response"].clone()
        } else if !recovery && !expiry && index >= 2 {
            let prefix = if index == 2 { "" } else { "/backend-api/codex" };
            let cancel = format!("{prefix}/responses/{id}/cancel");
            let denied = send(
                &mut app,
                &cancel,
                Some("Bearer other-caller"),
                Some(json!({})),
            )
            .await?;
            assert_eq!(denied.status(), StatusCode::NOT_FOUND);
            let response = send(&mut app, &cancel, Some(token), Some(json!({}))).await?;
            response.assert_ok();
            response.try_json::<Value>()?
        } else {
            let response = send(&mut app, &path, Some(token), None).await?;
            response.assert_ok();
            response.try_json::<Value>()?
        };
        assert_eq!(response["id"], id);
        assert_eq!(response["status"], status);
        assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
        assert_eq!(
            db.table("ai_gateway_usage")
                .where_null("finished_at")
                .count_column("*")
                .await?,
            u64::from(status == "in_progress")
        );
    }
    let row = db.table("ai_gateway_usage").first_row().await?.unwrap();
    if expiry {
        let request = http::Request::get(&path)
            .header("authorization", token)
            .header("accept-language", "ja")
            .body(Body::empty())?;
        let gone = app.call(request).await?;
        assert_eq!(gone.status(), StatusCode::GONE);
        let error = gone.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], "response_gone");
        assert_eq!(
            error["error"]["message"],
            "上流のレスポンスは取得できなくなりました。"
        );
        upstream.await?;
        let charges = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
        charges.assert_successful();
        let report: Value = serde_json::from_str(&charges.stdout)?;
        assert_eq!(report["usage"][0]["outcome"], "background_expired");
        assert_eq!(report["usage"][0]["usage_state"], "unknown");
        assert!(report["usage"][0]["output_tokens"].is_null());
        let charges = report["charges"].as_array().unwrap();
        assert_eq!(charges.len(), 2);
        let cost = charges
            .iter()
            .find(|row| row["direction"] == "cost")
            .unwrap();
        let receivable = charges
            .iter()
            .find(|row| row["direction"] == "receivable")
            .unwrap();
        assert!(cost["amount"].is_null());
        assert_eq!(cost["state"], "awaiting_usage");
        assert_eq!(receivable["amount"], "0");
        assert_eq!(receivable["state"], "not_billable");
        let balance = app.artisan(["ai:gateway:budget:show", "team"]).await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0"
        );
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            "0.15"
        );
        let dispatch = report["usage"][0]["dispatch_started_at"].as_i64().unwrap();
        let invoice = env_file.with_file_name("invoice.json");
        let attempt = report["usage"][0]["id"].as_str().unwrap();
        let mut statement = json!({
            "source":"fixture-invoice","statement_id":"expiry-wrong-provider","revision":1,
            "complete":true,"starts_at":dispatch,"ends_at":dispatch + 60,
            "entries":[{"id":"wrong-provider-line","provider":"deepseek",
                "upstream_request_id":"req_background_fixture","currency":"USD","amount":"0.09"}]
        });
        fs::write(&invoice, serde_json::to_vec(&statement)?)?;
        let import = [
            "ai:gateway:billing:import",
            invoice.to_str().unwrap(),
            "--actor=fixture",
        ];
        let imported = app.artisan(import).await;
        imported.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&imported.stdout)?["entries"][0]["state"],
            "unmatched"
        );
        app.app().set_locale("ja").await?;
        let reconcile_unconfirmed = [
            "ai:gateway:budget:reconcile",
            attempt,
            "--direction=cost",
            "--reference=wrong-provider-line",
            "--actor=fixture",
        ];
        let usage = || db.table("ai_gateway_usage").r#where("id", "=", attempt);
        let finished_at = usage().value_untyped("finished_at").await?;
        assert_ne!(finished_at, openrust::database::Value::Null);
        usage()
            .update(openrust::database::query::Record::from([(
                "finished_at".into(),
                openrust::database::Value::Null,
            )]))
            .await?;
        let unsettled = app.artisan(reconcile_unconfirmed).await;
        assert_eq!(unsettled.status, 1);
        assert_eq!(
            unsettled.stderr.trim(),
            "未精算の試行には、確認済みのプロバイダー費用証憑が必要です。"
        );
        usage()
            .update(openrust::database::query::Record::from([(
                "finished_at".into(),
                finished_at,
            )]))
            .await?;
        let rejected = app.artisan(reconcile_unconfirmed).await;
        assert_eq!(rejected.status, 1);
        assert_eq!(
            rejected.stderr.trim(),
            "ゲートウェイの料金は引き続き照合が必要です。"
        );
        app.app().set_locale("en").await?;
        let retained = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        retained.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&retained.stdout)?["reserved"],
            "0.15"
        );
        statement["statement_id"] = "expiry".into();
        statement["entries"][0] = json!({"id":"fixture-line","provider":"openai",
            "upstream_request_id":"req_background_fixture","currency":"USD","amount":"0.07"});
        fs::write(&invoice, serde_json::to_vec(&statement)?)?;
        let imported = app.artisan(import).await;
        imported.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&imported.stdout)?["entries"][0]["state"],
            "matched"
        );
        for _ in 0..2 {
            app.artisan([
                "ai:gateway:budget:reconcile",
                attempt,
                "--direction=cost",
                "--reference=fixture-line",
                "--actor=fixture",
            ])
            .await
            .assert_successful();
        }
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        let balance: Value = serde_json::from_str(&balance.stdout)?;
        assert_eq!(balance["reserved"], "0");
        assert_eq!(balance["booked_within_limit"], "0.07");
        statement["revision"] = 2.into();
        statement["entries"][0]["id"] = "fixture-line-revision-2".into();
        statement["entries"][0]["amount"] = "0.05".into();
        fs::write(&invoice, serde_json::to_vec(&statement)?)?;
        let revised = app.artisan(import).await;
        revised.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&revised.stdout)?["entries"][0]["state"],
            "matched"
        );
        for _ in 0..2 {
            app.artisan([
                "ai:gateway:budget:reconcile",
                attempt,
                "--direction=cost",
                "--reference=fixture-line-revision-2",
                "--actor=fixture",
            ])
            .await
            .assert_successful();
        }
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        let balance: Value = serde_json::from_str(&balance.stdout)?;
        assert_eq!(balance["reserved"], "0");
        assert_eq!(balance["booked_within_limit"], "0.05");
        verify_paginated_invoice(&mut app, &invoice, dispatch).await?;
        verify_billing_period(&mut app, &db, attempt).await?;
        let settlements = db
            .table("ai_gateway_budget_settlements")
            .count_column("*")
            .await?;
        let unknown = "0".repeat(26);
        let oversized = format!("--reference={}", "x".repeat(129));
        let reconcile = "ai:gateway:budget:reconcile";
        for (id, reference, expected) in [
            (
                attempt,
                oversized.as_str(),
                "照合の参照番号または監査用の操作者が無効です。",
            ),
            (
                unknown.as_str(),
                "--reference=locale-check",
                "対応するゲートウェイの予算予約が見つかりませんでした。",
            ),
        ] {
            let result = app
                .artisan([
                    reconcile,
                    id,
                    "--direction=cost",
                    reference,
                    "--actor=fixture",
                ])
                .await;
            assert_eq!(result.status, 1);
            assert_eq!(result.stderr.trim(), expected);
        }
        let reconcile_cost = [
            reconcile,
            attempt,
            "--direction=cost",
            "--reference=locale-check",
            "--actor=fixture",
        ];
        let adjustment = || {
            db.table("ai_gateway_charge_adjustments")
                .r#where("attempt_id", "=", attempt)
                .r#where("reference", "=", "locale-check")
        };
        assert_eq!(
            adjustment()
                .update(openrust::database::query::Record::from([(
                    "kind".into(),
                    "credit".into()
                )]))
                .await?,
            1
        );
        let negative = app.artisan(reconcile_cost).await;
        assert_eq!(negative.status, 1);
        assert_eq!(negative.stderr.trim(), "料金の純額が予算精算の範囲外です。");
        assert_eq!(
            adjustment()
                .update(openrust::database::query::Record::from([(
                    "kind".into(),
                    "debit".into()
                )]))
                .await?,
            1
        );

        if db.get_driver_name() == "sqlite" {
            let before = app
                .artisan(["ai:gateway:budget:show", "openai", "--account"])
                .await;
            before.assert_successful();
            db.unprepared(
                concat!(
                    "CREATE TRIGGER omit_budget_settlement BEFORE INSERT ON ai_gateway_budget_settlements ",
                    "BEGIN SELECT RAISE(IGNORE); END"
                ),
            ).await?;
            let unsaved = app.artisan(reconcile_cost).await;
            db.unprepared("DROP TRIGGER omit_budget_settlement").await?;
            assert_eq!(unsaved.status, 1);
            assert_eq!(
                unsaved.stderr.trim(),
                "予算照合の記録を保存できませんでした。"
            );
            let after = app
                .artisan(["ai:gateway:budget:show", "openai", "--account"])
                .await;
            after.assert_successful();
            assert_eq!(
                serde_json::from_str::<Value>(&before.stdout)?,
                serde_json::from_str::<Value>(&after.stdout)?
            );
        }
        assert!(
            db.table("ai_gateway_budgets")
                .r#where("currency", "=", "USD")
                .update(openrust::database::query::Record::from([(
                    "currency".into(),
                    "EUR".into()
                )]))
                .await?
                > 0
        );
        let mismatch = app
            .artisan([
                reconcile,
                attempt,
                "--direction=cost",
                "--reference=locale-currency-mismatch",
                "--actor=fixture",
            ])
            .await;
        assert_eq!(mismatch.status, 1);
        assert_eq!(
            mismatch.stderr.trim(),
            "ゲートウェイ予算と料金の通貨が一致しません。"
        );
        assert!(
            db.table("ai_gateway_cost_evidence")
                .r#where("attempt_id", "=", attempt)
                .update(openrust::database::query::Record::from([(
                    "state".into(),
                    "unmatched".into()
                )]))
                .await?
                > 0
        );
        assert_eq!(
            db.table("ai_gateway_charges")
                .r#where("attempt_id", "=", attempt)
                .r#where("direction", "=", "cost")
                .update(openrust::database::query::Record::from([
                    ("currency".into(), openrust::database::Value::Null),
                    ("amount".into(), "0.05".into()),
                ]))
                .await?,
            1
        );
        let unconfirmed = app.artisan(reconcile_cost).await;
        assert_eq!(unconfirmed.status, 1);
        assert_eq!(
            unconfirmed.stderr.trim(),
            "料金の通貨が確認されていません。"
        );
        assert_eq!(
            db.table("ai_gateway_charges")
                .r#where("attempt_id", "=", attempt)
                .r#where("direction", "=", "cost")
                .delete()
                .await?,
            1
        );
        let missing = app
            .artisan([
                reconcile,
                attempt,
                "--direction=cost",
                "--reference=locale-check",
                "--actor=fixture",
            ])
            .await;
        assert_eq!(missing.status, 1);
        assert_eq!(
            missing.stderr.trim(),
            "対応するゲートウェイの料金記録が見つかりませんでした。"
        );
        assert_eq!(
            db.table("ai_gateway_budget_settlements")
                .count_column("*")
                .await?,
            settlements
        );
        return Ok(());
    }
    assert_eq!(
        row.get("input_tokens"),
        Some(&openrust::database::Value::Integer(14))
    );
    assert_eq!(
        row.get("output_tokens"),
        Some(&openrust::database::Value::Integer(2))
    );
    let charges = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    charges.assert_successful();
    let report: Value = serde_json::from_str(&charges.stdout)?;
    let charges = report["charges"].as_array().unwrap();
    assert_eq!(charges.len(), 2, "{report}");
    for charge in charges {
        let amount = if streaming {
            "0.18"
        } else if recovery {
            "0.09"
        } else {
            "0.036"
        };
        assert_eq!(charge["amount"], amount, "{charge}");
        if !streaming {
            assert_eq!(charge["tariff"]["completion_window"], window, "{charge}");
        }
    }
    if recovery {
        let balance = app
            .artisan(["ai:gateway:budget:show", "openai", "--account"])
            .await;
        balance.assert_successful();
        let balance: Value = serde_json::from_str(&balance.stdout)?;
        assert_eq!(balance["reserved"], "0");
        assert_eq!(balance["booked_within_limit"], "0.09");
    }
    if !streaming && !recovery {
        let excess = ["include=reasoning.encrypted_content"; 9].join("&");
        for (query, message) in [
            (
                "limit=1&limit=2",
                "入力項目のクエリパラメーターが重複しています。",
            ),
            (
                "after=msg_fixture",
                "after にはこのレスポンスの入力項目を指定してください。",
            ),
            (excess.as_str(), "include フィールドが多すぎます。"),
            ("limit=0", "入力項目のクエリパラメーターが無効です。"),
        ] {
            let request = http::Request::get(format!("{path}/input_items?{query}"))
                .header("authorization", token)
                .header("accept-language", "ja")
                .body(Body::empty())?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            let error = response.try_json::<Value>()?;
            assert_eq!(error["error"]["code"], "invalid_request");
            assert_eq!(error["error"]["message"], message);
        }
        let items = send(&mut app, &format!("{path}/input_items"), Some(token), None).await?;
        items.assert_ok();
        let items = items.try_json::<Value>()?;
        let signed = items["data"][0]["id"].as_str().unwrap();
        assert_ne!(signed, "msg_fixture");
        for (method, suffix) in [
            (http::Method::GET, ""),
            (http::Method::GET, "/input_items"),
            (http::Method::DELETE, ""),
        ] {
            for (prefix, credential) in [
                ("", "Bearer first-caller"),
                ("/backend-api/codex", "Bearer first-caller"),
                ("/v1", "Bearer other-caller"),
            ] {
                let response = app
                    .call(
                        http::Request::builder()
                            .method(method.clone())
                            .uri(format!("{prefix}/responses/{id}{suffix}"))
                            .header("authorization", credential)
                            .body(Body::empty())?,
                    )
                    .await?;
                assert_eq!(
                    response.status(),
                    StatusCode::NOT_FOUND,
                    "{method} {prefix}/{suffix}"
                );
            }
        }
        assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
        let request = |item: Value| {
            json!({"model":"public-responses",
            "previous_response_id":id,"input":[item]})
        };
        let signed_item = json!({"type":"item_reference","id":signed});
        let tampered = format!("{signed}a");
        for (caller, body) in [
            (
                Some(token),
                request(json!({"type":"item_reference","id":"msg_fixture"})),
            ),
            (Some(token), request(json!({"id":"msg_fixture"}))),
            (
                Some(token),
                request(json!({"type":"item_reference","id":tampered})),
            ),
            (
                Some(token),
                json!({"model":"public-responses","input":[signed_item.clone()]}),
            ),
            (Some("Bearer other-caller"), request(signed_item.clone())),
        ] {
            assert_eq!(
                send(&mut app, "/v1/responses", caller, Some(body))
                    .await?
                    .status(),
                StatusCode::BAD_REQUEST
            );
        }
        let response = send(
            &mut app,
            "/v1/responses",
            Some(token),
            Some(request(signed_item)),
        )
        .await?;
        response.assert_ok();
        assert_eq!(response.try_json::<Value>()?["previous_response_id"], id);

        let response = send(
            &mut app,
            "/v1/responses",
            Some(token),
            Some(json!({"model":"public-responses","input":"fixture","background":true,
                "service_tier":"auto",
                "background_options":{"completion_window":window,"continuation_id":"fixture-workflow"}})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        timeout(Duration::from_secs(3), async {
            loop {
                assert_eq!(
                    db.table("ai_gateway_usage")
                        .r#where("outcome", "=", "background_pending")
                        .count_column("*")
                        .await?,
                    0
                );
                if db
                    .table("ai_gateway_usage")
                    .r#where("outcome", "=", "invalid_upstream_response")
                    .where_null("resource_id")
                    .count_column("*")
                    .await?
                    == 1
                {
                    return Ok::<_, openrust::database::DatabaseError>(());
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await??;
    }
    upstream.await?;
    Ok(())
}

async fn verify_paginated_invoice(
    app: &mut TestApp,
    invoice: &std::path::Path,
    start: i64,
) -> TestResult {
    let mut report = json!({
        "source":"fixture-invoice","statement_id":"paged-correction","revision":1,
        "complete":true,"starts_at":start,"ends_at":start + 86_400,
        "page":{"number":2,"total":2},
        "totals":[{"id":"eur","provider":"openai","currency":"EUR","amount":"0.02"}]
    });
    let import = [
        "ai:gateway:billing:import",
        invoice.to_str().unwrap(),
        "--actor=fixture",
    ];
    fs::write(invoice, serde_json::to_vec(&report)?)?;
    let received = app.artisan(import).await;
    received.assert_successful();
    let received: Value = serde_json::from_str(&received.stdout)?;
    let id = received["report_id"].as_str().unwrap();
    assert_eq!(received["complete"], false);
    assert_eq!(received["pagination"]["received_pages"], json!([2]));
    app.app().set_locale("ja").await?;
    let mut rejected = report.clone();
    rejected.as_object_mut().unwrap().remove("page");
    let missing_pages = "既存の請求書の改訂番号に対し、不足しているページを送信してください。";
    let mut wrong_total = report.clone();
    wrong_total["page"]["total"] = 3.into();
    let mut changed_page = report.clone();
    changed_page["totals"][0]["amount"] = "0.04".into();
    let mut duplicate_scope = report.clone();
    duplicate_scope["totals"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"other","provider":"openai","currency":"EUR","amount":"0.03"}));
    for (payload, expected) in [
        (rejected, missing_pages),
        (
            wrong_total,
            "ページ情報が既存の請求書の改訂版と一致しません。",
        ),
        (
            changed_page,
            "同じ請求書ページに異なるデータが含まれています。",
        ),
        (
            duplicate_scope,
            "請求書の集計項目が無効または重複しています。",
        ),
    ] {
        fs::write(invoice, serde_json::to_vec(&payload)?)?;
        let result = app.artisan(import).await;
        assert_eq!(result.status, 1);
        assert_eq!(result.stderr.trim(), expected);
    }
    app.app().set_locale("en").await?;
    fs::write(invoice, serde_json::to_vec(&report)?)?;
    let pending = app.artisan(["ai:gateway:billing:report", id]).await;
    pending.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&pending.stdout)?["pagination"]["received_pages"],
        json!([2])
    );
    let replay = app.artisan(import).await;
    replay.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&replay.stdout)?["duplicate"],
        true
    );
    report["page"]["number"] = 1.into();
    report["totals"] = json!([{"id":"usd","provider":"openai","currency":"USD","amount":"0.07"}]);
    fs::write(invoice, serde_json::to_vec(&report)?)?;
    let completed = app.artisan(import).await;
    completed.assert_successful();
    let completed: Value = serde_json::from_str(&completed.stdout)?;
    assert_eq!(completed["report_id"], id);
    assert_eq!(completed["complete"], true);
    assert_eq!(completed["pagination"]["received_pages"], json!([1, 2]));
    assert_eq!(completed["totals"].as_array().unwrap().len(), 2);

    report["totals"][0]["amount"] = "0.08".into();
    fs::write(invoice, serde_json::to_vec(&report)?)?;
    assert_ne!(app.artisan(import).await.status, 0);
    report.as_object_mut().unwrap().remove("page");
    report["revision"] = 2.into();
    report["totals"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"eur","provider":"openai","currency":"EUR","amount":"0.02"}));
    fs::write(invoice, serde_json::to_vec(&report)?)?;
    let corrected = app.artisan(import).await;
    corrected.assert_successful();
    let corrected: Value = serde_json::from_str(&corrected.stdout)?;
    assert_ne!(corrected["report_id"], id);
    let totals = corrected["totals"].as_array().unwrap();
    assert_eq!(
        totals.iter().find(|row| row["currency"] == "USD").unwrap()["reported"],
        "0.08"
    );
    let original = app.artisan(["ai:gateway:billing:report", id]).await;
    original.assert_successful();
    let original: Value = serde_json::from_str(&original.stdout)?;
    let totals = original["totals"].as_array().unwrap();
    assert_eq!(
        totals.iter().find(|row| row["currency"] == "USD").unwrap()["reported"],
        "0.07"
    );
    Ok(())
}

async fn verify_billing_period(
    app: &mut TestApp,
    db: &openrust::database::Connection,
    attempt: &str,
) -> TestResult {
    use openrust::database::query::Record;
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("id", "=", attempt)
            .update(Record::from([("finished_at".into(), 86_399_i64.into())]))
            .await?,
        1
    );
    assert_eq!(
        db.table("ai_gateway_charges")
            .r#where("attempt_id", "=", attempt)
            .r#where("direction", "=", "receivable")
            .update(Record::from([
                ("currency".into(), "EUR".into()),
                ("amount".into(), "2".into())
            ]))
            .await?,
        1
    );
    for (reference, direction, currency, kind, amount, created_at) in [
        (
            "opening-debit",
            "receivable",
            "EUR",
            "debit",
            "0.5",
            86_399_i64,
        ),
        (
            "period-credit",
            "receivable",
            "EUR",
            "credit",
            "0.25",
            86_400,
        ),
        ("period-usd", "cost", "USD", "debit", "0.07", 172_799),
        ("next-debit", "receivable", "EUR", "debit", "0.4", 172_800),
    ] {
        assert!(
            db.table("ai_gateway_charge_adjustments")
                .insert(&[Record::from([
                    ("id".into(), reference.into()),
                    ("attempt_id".into(), attempt.into()),
                    ("direction".into(), direction.into()),
                    ("currency".into(), currency.into()),
                    ("kind".into(), kind.into()),
                    ("amount".into(), amount.into()),
                    ("reference".into(), reference.into()),
                    ("reason".into(), "账期验收".into()),
                    ("actor".into(), "fixture".into()),
                    ("created_at".into(), created_at.into()),
                    ("fingerprint".into(), reference.into()),
                ])])
                .await?
        );
    }
    let opening = app
        .artisan(["ai:gateway:billing:period", "0", "86400"])
        .await;
    opening.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&opening.stdout)?["totals"],
        json!([
            {"currency":"EUR","direction":"receivable","base":"2","debits":"0.5","credits":"0","net":"2.5","pending":0},
            {"currency":"USD","direction":"cost","base":"0","debits":"0","credits":"0","net":"0","pending":1}
        ])
    );
    let period = app
        .artisan(["ai:gateway:billing:period", "86400", "172800"])
        .await;
    period.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&period.stdout)?["totals"],
        json!([
            {"currency":"EUR","direction":"receivable","base":"0","debits":"0","credits":"0.25","net":"-0.25","pending":0},
            {"currency":"USD","direction":"cost","base":"0","debits":"0.07","credits":"0","net":"0.07","pending":0}
        ])
    );
    let combined = app
        .artisan(["ai:gateway:billing:period", "0", "172800"])
        .await;
    combined.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&combined.stdout)?["totals"],
        json!([
            {"currency":"EUR","direction":"receivable","base":"2","debits":"0.5","credits":"0.25","net":"2.25","pending":0},
            {"currency":"USD","direction":"cost","base":"0","debits":"0.07","credits":"0","net":"0.07","pending":1}
        ])
    );
    let next = app
        .artisan(["ai:gateway:billing:period", "172800", "172801"])
        .await;
    next.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&next.stdout)?["totals"],
        json!([
            {"currency":"EUR","direction":"receivable","base":"0","debits":"0.4","credits":"0","net":"0.4","pending":0}
        ])
    );
    let input = app.root().join("adjustment.json");
    let command = [
        "ai:gateway:billing:adjust",
        input.to_str().unwrap(),
        "--actor=fixture",
    ];
    let adjustment = json!({
        "attempt_id":attempt, "direction":"cost", "kind":"debit",
        "currency":"USD", "amount":"0.2", "reference":"locale-check", "reason":"fixture",
    });
    fs::write(&input, adjustment.to_string())?;
    app.artisan(command).await.assert_successful();
    app.app().set_locale("ja").await?;
    for (field, value, message) in [
        (
            "amount",
            json!("0"),
            "ゲートウェイの料金調整パラメータが無効です。",
        ),
        (
            "amount",
            json!("0.3"),
            "同じ調整参照番号に異なるデータが含まれています。",
        ),
        (
            "attempt_id",
            json!("0".repeat(26)),
            "調整できる精算済み料金が見つかりませんでした。",
        ),
        (
            "currency",
            json!("EUR"),
            "調整の通貨が元の料金の通貨と一致しません。",
        ),
        (
            "report_id",
            json!("a".repeat(64)),
            "インポートが完了した関連請求書が見つかりませんでした。",
        ),
    ] {
        let mut rejected = adjustment.clone();
        if matches!(field, "currency" | "report_id") {
            rejected["reference"] = json!(field);
        }
        rejected[field] = value;
        fs::write(&input, rejected.to_string())?;
        let result = app.artisan(command).await;
        assert_eq!(result.status, 1, "{field}");
        assert_eq!(result.stderr.trim(), message, "{field}");
    }
    assert_eq!(
        db.table("ai_gateway_charge_adjustments")
            .count_column("*")
            .await?,
        5
    );
    Ok(())
}

async fn migrate_fixture(app: &mut TestApp) -> TestResult {
    app.boot().await?;
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(Some("fixture"))?;
    if db.get_driver_name() == "pgsql" {
        // 每个场景独享显式索引名，子进程通过相同的 search_path 读取迁移结果。
        let schema = db.get_table_prefix();
        assert!(
            !schema.is_empty()
                && schema
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        );
        db.unprepared(&format!("CREATE SCHEMA {schema}")).await?;
    }
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    Ok(())
}

fn background_app(
    env_file: &std::path::Path,
    database: &std::path::Path,
) -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    background_app_with_schedule(env_file, database, false)
}

fn image_worker(
    env_file: &std::path::Path,
    database: &std::path::Path,
) -> std::io::Result<tokio::process::Command> {
    let mut worker = tokio::process::Command::new(std::env::current_exe()?);
    worker
        .kill_on_drop(true)
        .args(["--ignored", "--exact", "image_worker_process_fixture"])
        // Debug 夹具运行在 libtest 线程上，使用与常规 Artisan 进程相当的栈空间。
        .env("RUST_MIN_STACK", "8388608")
        .env("BACKGROUND_FIXTURE_ENV", env_file)
        .env("BACKGROUND_FIXTURE_DB", database);
    Ok(worker)
}

async fn run_image_worker(env_file: &std::path::Path, database: &std::path::Path) -> TestResult {
    let status = timeout(
        Duration::from_secs(45),
        image_worker(env_file, database)?.status(),
    )
    .await??;
    assert!(status.success(), "图片队列 Worker 执行失败 {status}");
    Ok(())
}

fn background_app_with_schedule(
    env_file: &std::path::Path,
    database: &std::path::Path,
    schedule_cost_pull: bool,
) -> TestResult<TestApp> {
    static QUEUE_MIGRATIONS: &[openrust::database::migrations::MigrationEntry] =
        &[openrust::database::migrations::MigrationEntry::new(
            "database/migrations/2026_11_01_000001_create_queue_tables.rs",
            &openrust::queue::QueueTables,
        )];
    let fixture_env = fs::read_to_string(env_file)?;
    let database_queue = (fixture_env.contains("IMAGE_TASK_FIXTURE=true")
        || fixture_env.contains("POLL_QUEUE_FIXTURE=true"))
        && std::env::var_os("HORIZON_TEST_REDIS_URL").is_none();
    let app = TestApp::create(|builder| {
        let builder = if database_queue {
            builder.with_migrations(QUEUE_MIGRATIONS)
        } else {
            builder
        };
        let builder = if schedule_cost_pull {
            builder.with_schedule_fallible(|schedule| {
                schedule
                    .command_args(
                        "ai:gateway:billing:pull-openai",
                        ["yesterday", "proj_schedule", "openai", "--actor=fixture"]
                            .map(std::ffi::OsString::from),
                    )
                    .every_minute()
                    .without_overlapping();
                Ok(())
            })
        } else {
            builder
        };
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            if let Some(url) = env.get("REALTIME_FIXTURE_URL") {
                values.insert("ai".into(), json!({"providers":{
                    "voice":{"driver":"xai","url":url,"key_env":"VOICE_KEY"},
                    "openai":{"driver":"openai","url":url,"key_env":"VOICE_KEY"},
                    "deepseek":{"driver":"openai-compatible","url":url,"key_env":"VOICE_KEY"}
                }}));
                let gateway = values.get_mut("ai_gateway").unwrap();
                gateway["models"]["voice"] =
                    json!({"provider":"voice","model":"private-voice","endpoints":["realtime"]});
                gateway["models"]["voice-unpriced"] = gateway["models"]["voice"].clone();
                gateway["keys"]["general"]["models"].as_array_mut().unwrap()
                    .extend(["voice".into(), "voice-unpriced".into()]);
            }
            values.get_mut("ai_gateway").unwrap()["unversioned_paths"] = json!(true);
            let app = values.get_mut("app").unwrap();
            app["key"] = "01234567890123456789012345678901".into();
            app["cipher"] = "AES-256-CBC".into();
            let external_database = env.get("TEST_POSTGRES_URL").map(|url| ("pgsql", url))
                .or_else(|| env.get("TEST_MYSQL_URL").map(|url| ("mysql", url)));
            let connection = match external_database {
                Some(("pgsql", url)) => {
                    let prefix = env.get("BACKGROUND_TEST_PREFIX").unwrap_or("rws_");
                    json!({"driver":"pgsql","url":url,"prefix":prefix,"prefix_indexes":true,"search_path":prefix})
                }
                Some((driver, url)) => json!({"driver":driver,"url":url,"prefix":env.get("BACKGROUND_TEST_PREFIX")}),
                None => json!({"driver":"sqlite","database":env.get("BACKGROUND_TEST_DATABASE").map_or_else(|| base.join("background.sqlite"), std::path::PathBuf::from)}),
            };
            values.insert("database".into(), json!({"default":"fixture","connections":{"fixture":connection}}));
            let polling = env.get("POLL_QUEUE_FIXTURE") == Some("true");
            if polling || env.get("IMAGE_TASK_FIXTURE") == Some("true") {
                let (name, driver) = match env.get("HORIZON_TEST_REDIS_URL") {
                    Some(url) => {
                        let prefix = env.get("BACKGROUND_TEST_PREFIX").unwrap();
                        values.get_mut("database").unwrap()["redis"] =
                            json!({"options":{"prefix":format!("{prefix}:")},"default":{"url":url}});
                        ("redis", json!({"driver":"redis","connection":"default","retry_after":370}))
                    }
                    None => ("database", json!({"driver":"database","connection":"fixture","table":"jobs","retry_after":370})),
                };
                values.insert("queue".into(), json!({"default":name,"connections":{(name):driver},"failed":{"driver":"null"}}));
                if polling {
                    let path = std::path::Path::new(env.get("BACKGROUND_TEST_DATABASE").unwrap()).with_extension("cache");
                    values.insert("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":path}}}));
                }
                values.insert("filesystems".into(), json!({"default":"local",
                    "disks":{"local":{"driver":"local","root":env.get("IMAGE_TASK_STORAGE")}}}));
            }
            let gateway = values.get_mut("ai_gateway").unwrap();
            if env.get("IMAGE_TASK_FIXTURE") == Some("true") {
                gateway["image_tasks_disk"] = "local".into();
                gateway["image_task_result_origins"] = json!(["https://assets.fixture.invalid"]);
                if env.get("IMAGE_TASK_HTTPS_FIXTURE") == Some("true") {
                    gateway["image_task_result_origins"] = json!(["https://httpbin.org"]);
                }
                gateway["models"]["fixture-image"] = json!({"provider":"openai","model":"private-image",
                    "endpoints":["images/generations","images/edits"]});
                gateway["keys"]["general"]["models"].as_array_mut().unwrap().push("fixture-image".into());
            }
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["models"]["public-responses"]["responses_state"] = true.into();
            if env.get("RESPONSES_WEBSOCKET_FIXTURE") == Some("true") {
                gateway["models"]["public-responses"]["responses_websocket"] = true.into();
                gateway["models"]["public-responses"]["server_tools"] = json!(["mcp"]);
                gateway["models"]["public-responses"]["mcp_servers"] =
                    json!({"fixture_mcp":"https://mcp.example.com/service"});
                gateway["groups"]["steer-budget"] = json!({"models":["public-responses"],
                    "budget":{"currency":"USD","daily_limit":"0.4","max_output_tokens":5}});
                gateway["keys"]["limited"] = json!({"key_env":"CALLER_LIMITED","group":"steer-budget",
                    "models":["public-responses"]});
                gateway["models"]["no-warmup"] =
                    json!({"provider":"openai","model":"private-responses"});
                gateway["keys"]["general"]["models"].as_array_mut().unwrap().push("no-warmup".into());
            }
            let mut tariff = json!({"currency":"USD","input":"10000","output":"20000","input_token_limit":20,
                "completion_windows":{"2h":{"input":"5000","output":"10000"},
                    "8h":{"input":"2000","output":"4000"}}});
            let background_prefix = env.get("BACKGROUND_TEST_PREFIX");
            if matches!(background_prefix, Some("bgr_" | "bge_" | "bgc_")) {
                tariff["completion_windows"].as_object_mut().unwrap().remove("8h");
                gateway["accounts"]["openai"]["budget"] =
                    json!({"currency":"USD","daily_limit":"1","max_output_tokens":5});
            }
            if matches!(background_prefix, Some("bge_" | "bgc_")) {
                gateway["groups"]["team"] = json!({"models":["public-responses"],
                    "budget":{"currency":"USD","daily_limit":"1","max_output_tokens":5}});
                gateway["keys"]["general"]["group"] = "team".into();
            }
            gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"fixture",
                "upstream":{"openai":{"private-responses":tariff}},
                "downstream":{"public-responses":tariff}});
            if background_prefix == Some("xrt_") {
                gateway["billing"]["upstream"]["voice"]["private-voice"] =
                    json!({"currency":"USD","input":"0","output":"0"});
                gateway["billing"]["downstream"]["voice"] =
                    json!({"currency":"USD","input":"0","output":"0","audio_per_hour":"36",
                        "realtime_text_per_event":"0.004","realtime_max_text_events":2});
                gateway["groups"]["voice"] = json!({"models":["voice","voice-unpriced"],
                    "budget":{"currency":"USD","daily_limit":"37","max_output_tokens":5}});
                gateway["keys"]["general"]["group"] = "voice".into();
            }
            if matches!(background_prefix, Some("igs_" | "ige_")) {
                gateway["billing"]["upstream"]["openai"]["private-image"] =
                    json!({"currency":"USD","input":"0","output":"0","image":"0.02"});
                gateway["billing"]["downstream"]["fixture-image"] =
                    json!({"currency":"USD","input":"0","output":"0","image":"0.04"});
            }
            if matches!(background_prefix, Some("igs_" | "ige_")) {
                let daily_limit = if background_prefix == Some("igs_") { "1" } else { "0.16" };
                let budget = json!({"currency":"USD","daily_limit":daily_limit,"max_output_tokens":5});
                gateway["groups"]["images"] = json!({"models":["fixture-image"],"budget":budget});
                gateway["keys"]["general"]["group"] = "images".into();
                gateway["accounts"]["openai"]["budget"] = budget;
                if background_prefix == Some("igs_") {
                    gateway["models"]["unpriced-image"] = json!({"provider":"openai",
                        "model":"unpriced-image","endpoints":["images/generations"]});
                    gateway["groups"]["images"]["models"].as_array_mut().unwrap().push("unpriced-image".into());
                    gateway["keys"]["general"]["models"].as_array_mut().unwrap().push("unpriced-image".into());
                }
                if background_prefix == Some("ige_") {
                    gateway["accounts"]["openai"]["budget"]["daily_limit"] = "0.10".into();
                }
            }
            gateway["keys"]["other"] = json!({"key_env":"CALLER_OTHER","models":["public-responses"]});
            Ok(values)
        })
    })?;
    let mut environment = fs::read_to_string(env_file)?;
    environment.push_str(&format!(
        "BACKGROUND_TEST_DATABASE=\"{}\"\nIMAGE_TASK_STORAGE=\"{}\"\n",
        database.to_string_lossy().replace('\\', "/"),
        env_file
            .with_extension("storage")
            .to_string_lossy()
            .replace('\\', "/"),
    ));
    fs::write(app.root().join(".env.testing"), environment)?;
    Ok(app)
}

#[tokio::test]
#[ignore = "由异步图片验收在独立进程执行"]
async fn image_worker_process_fixture() -> TestResult {
    let env_file = std::path::PathBuf::from(std::env::var_os("BACKGROUND_FIXTURE_ENV").unwrap());
    let database = std::path::PathBuf::from(std::env::var_os("BACKGROUND_FIXTURE_DB").unwrap());
    let mut app = background_app(&env_file, &database)?;
    if fs::read_to_string(&env_file)?.contains("BACKGROUND_TEST_PREFIX=ige_") {
        use std::io::Write as _;
        const ASSET: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
        app.boot().await?;
        let factory = app.app().make::<openrust::http::client::Factory>().await?;
        let downloads = env_file.with_extension("asset-downloads");
        factory.fake(move |request| {
            let host = request.url().host_str()?;
            if !host.ends_with(".fixture.invalid") {
                return None;
            }
            assert_eq!(host, "assets.fixture.invalid");
            assert_eq!(request.url().query(), Some("signature=fixture"));
            assert!(request.headers().get("authorization").is_none());
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&downloads)
                .unwrap()
                .write_all(b"1")
                .unwrap();
            Some(Ok(openrust::http::client::Response::new(
                StatusCode::OK,
                http::HeaderMap::new(),
                openrust::support::Str::from_base64(ASSET).unwrap(),
            )))
        });
    }

    let lane = if std::env::var_os("BACKGROUND_FIXTURE_POLL").is_some() {
        "--queue=ai-gateway-polls"
    } else {
        "--queue=ai-gateway-images"
    };
    app.artisan(["queue:work", lane, "--stop-when-empty", "--memory=0"])
        .await
        .assert_successful();
    Ok(())
}

#[tokio::test]
#[ignore = "由后台响应验收在独立进程执行"]
async fn background_process_fixture() -> TestResult {
    let env_file = std::path::PathBuf::from(std::env::var_os("BACKGROUND_FIXTURE_ENV").unwrap());
    let database = std::path::PathBuf::from(std::env::var_os("BACKGROUND_FIXTURE_DB").unwrap());
    let mut app = background_app(&env_file, &database)?;
    let result = std::env::var_os("BACKGROUND_FIXTURE_RESULT").unwrap();
    let path = std::env::var("BACKGROUND_FIXTURE_PATH")?;
    let input = (path == "/v1/responses").then(
        || json!({"model":"public-responses","input":"fixture","background":true,"stream":true}),
    );
    let response = send(&mut app, &path, Some("Bearer first-caller"), input).await?;
    response.assert_ok();
    fs::write(result, response.body())?;
    Ok(())
}

async fn background_process(
    path: &str,
    env_file: &std::path::Path,
    database: &std::path::Path,
) -> TestResult<Vec<u8>> {
    let mut child = tokio::process::Command::new(std::env::current_exe()?);
    let result = env_file.with_extension("response");
    child
        .kill_on_drop(true)
        .args(["--ignored", "--exact", "background_process_fixture"])
        .env("BACKGROUND_FIXTURE_PATH", path)
        .env("BACKGROUND_FIXTURE_ENV", env_file)
        .env("BACKGROUND_FIXTURE_DB", database)
        .env("BACKGROUND_FIXTURE_RESULT", &result);
    let output = timeout(Duration::from_secs(15), child.output()).await??;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    Ok(fs::read(result)?)
}

#[tokio::test]
async fn antigravity_paths_keep_unmarked_accounts_and_models_out_of_the_pool() -> TestResult {
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut configuration = config(base, env)?;
            let gateway = configuration.get_mut("ai_gateway").unwrap();
            gateway["models"]["public-special"] = json!({
                "provider":"anthropic", "model":"private-special", "endpoints":["messages"]
            });
            gateway["accounts"] = json!({"anthropic":{"platform":"antigravity"}});
            gateway["keys"]["general"]["models"] =
                json!(["public-chat", "public-responses", "public-special"]);
            Ok(configuration)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-fixture\nCALLER_LIMITED=caller-limited\n",
    )?;
    let general = Some("Bearer caller-fixture");
    let ordinary = send(&mut app, "/v1/models", general, None)
        .await?
        .try_json::<Value>()?;
    assert!(
        ordinary["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != "public-special")
    );
    let dedicated = send(&mut app, "/antigravity/models", general, None)
        .await?
        .try_json::<Value>()?;
    assert_eq!(dedicated["object"], "list");
    assert_eq!(dedicated["data"].as_array().unwrap().len(), 1);
    assert_eq!(dedicated["data"][0]["id"], "public-special");
    let other = send(
        &mut app,
        "/antigravity/v1/models",
        Some("Bearer caller-limited"),
        None,
    )
    .await?;
    assert_eq!(other.try_json::<Value>()?["data"], json!([]));
    let unauthorized = send(
        &mut app,
        "/antigravity/v1/messages",
        general,
        Some(json!({"model":"public-responses","max_tokens":4,"messages":[{"role":"user","content":"hello"}]})),
    ).await?;
    assert_eq!(unauthorized.status(), StatusCode::NOT_FOUND);
    Ok(())
}

#[tokio::test]
async fn native_routes_authorize_models_relay_and_record_usage() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let upstream = listener.local_addr()?;
    let task = tokio::spawn(async move {
        for (path, status, kind, payload) in [
            (
                "chat/completions", "200 OK", "application/json",
                json!({"model":"private-chat","choices":[{"message":{"content":"hello"}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}).to_string(),
            ),
            (
                "responses", "200 OK", "text/event-stream; charset=utf-8",
                concat!(
                    "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"model\":\"private-responses\"}}\n\n",
                    "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"一\"}\n\n",
                    "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"model\":\"private-responses\",\"usage\":{\"input_tokens\":7,\"output_tokens\":4}}}\n\n"
                ).into(),
            ),
            ("chat/completions", "429 Too Many Requests", "application/json", r#"{"error":{"message":"private credential"}}"#.into()),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /private/v1/{path} HTTP/1.1"));
            let mut authorized = false;
            let mut length = 0;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" { break; }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("authorization") { authorized = value.trim() == "Bearer server-only-key"; }
                if key.eq_ignore_ascii_case("content-length") { length = value.trim().parse().unwrap(); }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            if path == "responses" {
                assert_eq!(body["model"], "private-responses");
                assert_eq!(body["store"], false);
            } else {
                assert_eq!(body["model"], "private-chat");
                assert_eq!(body["messages"][0]["content"], "  hello  ");
            }
            let headers = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nRetry-After: 3\r\nSet-Cookie: secret=1\r\nConnection: close\r\n\r\n", payload.len());
            socket.get_mut().write_all(headers.as_bytes()).await.unwrap();
            socket.get_mut().write_all(payload.as_bytes()).await.unwrap();
        }
    });

    let mut app = fixture()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nDEEPSEEK_URL=http://{upstream}/private/v1\nDEEPSEEK_API_KEY=server-only-key\nOPENAI_URL=http://{upstream}/private/v1\nOPENAI_API_KEY=server-only-key\nCALLER_GENERAL=caller-all\nCALLER_LIMITED=caller-one\n"
        ),
    )?;
    for token in [
        None,
        Some("Bearer server-only-key"),
        Some("Basic Bearer caller-all"),
    ] {
        let response = send(&mut app, "/v1/models", token, None).await?;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "invalid_api_key"
        );
    }
    let limited = Some("Bearer caller-one");
    let general = Some("Bearer caller-all");
    for (token, count) in [(limited, 1), (general, 2)] {
        let response = send(&mut app, "/v1/models", token, None)
            .await?
            .try_json::<Value>()?;
        assert_eq!(response["data"].as_array().unwrap().len(), count);
        assert_eq!(response["data"][0]["id"], "public-chat");
        assert!(!response.to_string().contains("private-chat"));
    }
    let chat = json!({"model":"public-chat","messages":[{"role":"user","content":"  hello  "}]});
    for name in ["public-responses", "private-chat", "missing"] {
        let response = send(
            &mut app,
            "/v1/chat/completions",
            limited,
            Some(json!({"model":name})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "model_not_found"
        );
    }
    let invalid_json = http::Request::post("/v1/chat/completions")
        .header("authorization", "Bearer caller-one")
        .header("content-type", "application/json")
        .body(Body::from("{"))?;
    assert_eq!(
        app.call(invalid_json).await?.status(),
        StatusCode::BAD_REQUEST
    );
    for state in [
        json!({"store":true}),
        json!({"previous_response_id":"resp_other"}),
        json!({"input":[{"type":"item_reference","id":"item_other"}]}),
        json!({"input":[{"id":"item_other"}]}),
        json!({"input":[{"role":"user","content":[{"type":"input_file","file_id":"file_other"}]}]}),
        json!({"input":[{"role":"user","content":[{"type":"input_image","file_id":"file_other"}]}]}),
        json!({"input":[{"type":"function_call_output","call_id":"call_demo","output":[{"type":"input_file","file_id":"file_other"}]}]}),
        json!({"tools":[{"type":"file_search","vector_store_ids":["vs_other"]}]}),
        json!({"tools":[{"type":"web_search"}]}),
        json!({"tools":[{"type":"namespace","name":"scoped","tools":[{"type":"file_search","vector_store_ids":["vs_other"]}]}]}),
    ] {
        let mut state = state;
        state["model"] = "public-responses".into();
        let response = send(&mut app, "/v1/responses", general, Some(state)).await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "unsupported_state"
        );
    }
    for content in [
        json!({"role":"user","content":[{"type":"file","file":{"file_id":"file_other"}}]}),
        json!({"role":"assistant","content":null,"audio":{"id":"audio_other"}}),
    ] {
        let response = send(
            &mut app,
            "/v1/chat/completions",
            limited,
            Some(json!({"model":"public-chat","messages":[content]})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response.try_json::<Value>()?["error"]["code"],
            "unsupported_state"
        );
    }
    let response = send(&mut app, "/v1/responses", general, Some(chat.clone())).await?;
    assert_eq!(
        response.try_json::<Value>()?["error"]["code"],
        "unsupported_endpoint"
    );
    let response = send(
        &mut app,
        "/v1/chat/completions",
        limited,
        Some(chat.clone()),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.try_json::<Value>()?["model"], "public-chat");
    let response = send(
        &mut app,
        "/v1/responses",
        general,
        Some(json!({"model":"public-responses","stream":true,"input":"hello"})),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let frames = std::str::from_utf8(response.streamed_content())?;
    assert!(frames.contains("event: response.completed"));
    assert!(frames.contains("\"model\":\"public-responses\""));
    assert!(!frames.contains("private-responses"));
    let response = send(
        &mut app,
        "/v1/chat/completions",
        limited,
        Some(chat.clone()),
    )
    .await?;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        response.try_json::<Value>()?["error"]["code"],
        "upstream_error"
    );
    assert_eq!(response.headers().get("retry-after").unwrap(), "3");
    assert!(!response.headers().contains_key("set-cookie"));
    let limited_response = send(&mut app, "/v1/chat/completions", limited, Some(chat)).await?;
    assert_eq!(limited_response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        limited_response.try_json::<Value>()?["error"]["code"],
        "rate_limit_exceeded"
    );
    assert!(limited_response.headers().contains_key("retry-after"));
    task.await?;

    let log = fs::read_to_string(app.root().join("gateway.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["context"]["key"], "limited");
    assert_eq!(rows[0]["context"]["input_tokens"], 5);
    assert_eq!(rows[1]["context"]["outcome"], "completed");
    assert_eq!(rows[1]["context"]["output_tokens"], 4);
    assert_eq!(rows[2]["context"]["status"], 429);
    assert!(rows[2]["context"]["input_tokens"].is_null());
    assert!(!log.contains("server-only-key") && !log.contains("caller-one"));
    Ok(())
}

#[tokio::test]
async fn anthropic_native_routes_and_sdk_share_transport() -> TestResult {
    const PDF: &str = "JVBERi0xLjQKJSVFT0Y=";
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    use openrust::{foundation::configuration::Routing, http::Response, support::facades::Route};
    use openrust_ai::{Agent, Ai, Message, agent};

    fn load(
        base: &std::path::Path,
        env: &Environment,
    ) -> Result<BTreeMap<String, Value>, ConfigError> {
        let mut configuration = config(base, env)?;
        let mut ai = openrust_ai::default_config(env)?;
        ai["providers"]["kimi-messages"] = json!({
            "driver":"anthropic",
            "auth":"bearer",
            "key_env":"KIMI_FIXTURE_KEY",
            "url":env.get_utf8("KIMI_FIXTURE_URL")?
        });
        configuration.insert("ai".into(), ai);
        let gateway = configuration.get_mut("ai_gateway").unwrap();
        gateway["models"] = json!({
            "claude-public":{"provider":"anthropic","model":"claude-private"},
            "kimi-public":{"provider":"kimi-messages","model":"kimi-private"}
        });
        gateway["keys"] = json!({
            "caller":{"key_env":"CALLER_GENERAL","models":["claude-public","kimi-public"]},
            "restricted":{"key_env":"CALLER_RESTRICTED","models":[]}
        });
        gateway["unversioned_paths"] = json!(true);
        Ok(configuration)
    }

    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let url = format!("http://{address}/anthropic/v1");
    let task = tokio::spawn(async move {
        let message = json!({
            "id":"msg_local", "type":"message", "model":"claude-private",
            "content":[{"type":"text","text":"こんにちは"}], "stop_reason":"end_turn",
            "usage":{"input_tokens":6, "output_tokens":4, "cache_read_input_tokens":2, "cache_creation_input_tokens":1}
        });
        let mut structured = message.clone();
        structured["content"][0]["text"] = json!({"a":"b"}).to_string().into();
        let structured = structured.to_string();
        let events = [
            json!({"type":"message_start","message":{"model":"claude-private","usage":{"input_tokens":6,"cache_read_input_tokens":2,"cache_creation_input_tokens":1}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"こんにちは"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":4}}),
            json!({"type":"message_stop"}),
        ].into_iter().map(|event| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap())).collect::<String>();
        for (path, expected_stream, kind, payload) in [
            ("/anthropic/v1/messages", false, "application/json", message.to_string()),
            ("/anthropic/v1/messages", true, "text/event-stream", events.clone()),
            ("/anthropic/v1/messages", false, "application/json", structured.clone()),
            ("/anthropic/v1/models", false, "application/json", json!({"data":[{"id":"First","display_name":"First model"}], "has_more":true, "last_id":"First"}).to_string()),
            ("/anthropic/v1/models?after_id=First", false, "application/json", json!({"data":[{"id":"Second"}], "has_more":false, "last_id":"Second"}).to_string()),
            ("/anthropic/v1/messages", true, "text/event-stream", events.clone()),
            ("/anthropic/v1/messages/count_tokens", false, "application/json", json!({"input_tokens":6}).to_string()),
            ("/anthropic/v1/messages", false, "application/json", message.to_string()),
            ("/anthropic/v1/messages", true, "text/event-stream", events.clone()),
            ("/anthropic/v1/messages", false, "application/json", message.to_string()),
            ("/anthropic/v1/messages", true, "text/event-stream", events.clone()),
            ("/kimi/anthropic/v1/messages", false, "application/json",
                message.to_string().replace("claude-private", "kimi-private")),
            ("/kimi/anthropic/v1/messages", true, "text/event-stream",
                events.replace("claude-private", "kimi-private")),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept()).await.unwrap().unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            let method = if path.contains("/models") { "GET" } else { "POST" };
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut headers = BTreeMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" { break; }
                let (key, value) = line.split_once(':').unwrap();
                headers.insert(key.to_ascii_lowercase(), value.trim().to_owned());
            }
            assert_eq!(headers["anthropic-version"], "2023-06-01");
            let expected_model = if path.starts_with("/kimi/") {
                assert_eq!(headers["authorization"], "Bearer kimi-upstream");
                assert!(!headers.contains_key("x-api-key"));
                "kimi-private"
            } else {
                assert_eq!(headers["x-api-key"], "anthropic-upstream");
                assert!(!headers.contains_key("authorization"));
                "claude-private"
            };
            if method == "POST" {
                let mut body = vec![0; headers["content-length"].parse().unwrap()];
                socket.read_exact(&mut body).await.unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], expected_model);
                if body["max_tokens"] == 120 {
                    assert_eq!(body["system"], "Keep it brief");
                    assert!(body.get("store").is_none());
                    assert_eq!(body["messages"][0]["content"], json!([
                        {"type":"text","text":"  Hi!  "},
                        {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                        {"type":"document","title":"fixture.pdf","source":{"type":"base64","media_type":"application/pdf","data":PDF}},
                    ]));
                } else {
                    let messages = body["messages"].as_array().unwrap();
                    assert_eq!(messages.last().unwrap()["content"], "Hi!");
                    if body["system"] == "日本語で答えて" {
                        assert_eq!(messages[0], json!({"role":"user","content":"Earlier"}));
                        assert_eq!(messages[1], json!({"role":"assistant","content":"Earlier reply"}));
                    }
                }
                if payload == structured {
                    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
                    assert_eq!(body["output_config"]["format"]["schema"]["properties"]["a"]["type"], "string");
                }
                assert_eq!(body["stream"] == true, expected_stream);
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
            .with_config(load)
            .with_route_files(Routing::default().web(|| {
                Route::get("/sdk-native", || async {
                    let response = agent("日本語で答えて")
                        .with_messages([
                            Message::user("Earlier"),
                            Message::assistant("Earlier reply"),
                        ])
                        .prompt("Hi!")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "こんにちは");
                    assert_eq!(response.usage.prompt_tokens, Some(9));
                    assert_eq!(response.usage.cache_read_input_tokens, Some(2));
                    assert_eq!(response.usage.cache_write_input_tokens, Some(1));
                    Ok::<_, openrust::http::HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/sdk-native-stream", || async {
                    Ok::<_, openrust::http::HttpError>(
                        agent("").stream("Hi!").await.unwrap().to_response(),
                    )
                })?;
                Route::get("/sdk-native-structured", || async {
                    let schema = JsonSchema::object([("a", JsonSchema::string().into())]);
                    let response = agent("").with_schema(schema).prompt("Hi!").await.unwrap();
                    Response::json(StatusCode::OK, response)
                })?;
                Route::get("/sdk-native-models", || async {
                    let catalog = Ai::models(Some("anthropic")).await.unwrap();
                    assert!(catalog.discovery_error.is_none());
                    assert_eq!(catalog.models[0].name.as_deref(), Some("First model"));
                    assert_eq!(catalog.models[1].id, "Second");
                    assert!(
                        catalog
                            .models
                            .iter()
                            .any(|model| model.configured && model.id == "claude-private")
                    );
                    Ok::<_, openrust::http::HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nAI_PROVIDER=anthropic\nANTHROPIC_URL={url}\nANTHROPIC_MODEL=claude-private\nANTHROPIC_API_KEY=anthropic-upstream\nCALLER_GENERAL=anthropic-caller\nCALLER_RESTRICTED=restricted-caller\nKIMI_FIXTURE_URL=http://{address}/kimi/anthropic/v1\nKIMI_FIXTURE_KEY=kimi-upstream\n",
        ),
    )?;
    assert_eq!(app.get("/sdk-native").await?.status(), StatusCode::OK);
    let sdk = app.get("/sdk-native-stream").await?;
    let sdk_events = std::str::from_utf8(sdk.streamed_content())?;
    assert!(sdk_events.contains("こんにちは"));
    assert!(sdk_events.contains("\"prompt_tokens\":9"));
    assert!(sdk_events.contains("\"cache_read_input_tokens\":2"));
    assert!(sdk_events.contains("\"cache_write_input_tokens\":1"));
    assert!(sdk_events.contains("\"completion_tokens\":4"));
    assert_eq!(
        app.get("/sdk-native-structured")
            .await?
            .try_json::<Value>()?,
        json!({"a":"b"})
    );
    assert_eq!(
        app.get("/sdk-native-models").await?.status(),
        StatusCode::OK
    );

    let directory = app
        .call(
            http::Request::get("/v1/models")
                .header("x-api-key", "anthropic-caller")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(directory.try_json::<Value>()?["data"][0]["type"], "model");
    let model = app
        .call(
            http::Request::get("/v1/models/claude-public")
                .header("x-api-key", "anthropic-caller")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(model.try_json::<Value>()?["id"], "claude-public");
    let model = send(
        &mut app,
        "/v1/models/claude-public",
        Some("Bearer anthropic-caller"),
        None,
    )
    .await?;
    assert_eq!(model.try_json::<Value>()?["object"], "model");

    let messages = |path: &str, key: &str, stream: bool| {
        http::Request::post(path).header("x-api-key", key)
            .header("content-type", "application/json")
            .body(Body::from(json!({"model":"claude-public","max_tokens":100,"stream":stream,"messages":[{"role":"user","content":"Hi!"}]}).to_string()))
            .unwrap()
    };
    let denied = app
        .call(messages("/v1/messages", "anthropic-upstream", true))
        .await?;
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        denied.try_json::<Value>()?["error"]["type"],
        "authentication_error"
    );
    let streamed = app
        .call(messages("/v1/messages", "anthropic-caller", true))
        .await?;
    assert_eq!(streamed.status(), StatusCode::OK);
    let frames = std::str::from_utf8(streamed.streamed_content())?;
    assert!(frames.contains("event: message_stop"));
    assert!(frames.contains("claude-public"));
    assert!(!frames.contains("claude-private"));
    let count = app
        .call(messages(
            "/v1/messages/count_tokens",
            "anthropic-caller",
            false,
        ))
        .await?;
    assert_eq!(count.try_json::<Value>()?["input_tokens"], 6);
    let input = json!({
        "model":"claude-public", "max_output_tokens":120, "instructions":"Keep it brief",
        "input":[{"role":"user","content":[
            {"type":"input_text","text":"  Hi!  "},
            {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")},
            {"type":"input_file","filename":"fixture.pdf","file_data":format!("data:application/pdf;base64,{PDF}")},
        ]}],
    });
    let bearer = Some("Bearer anthropic-caller");
    let unsupported = send(
        &mut app,
        "/v1/responses",
        bearer,
        Some(json!({
            "model":"claude-public","input":"Hello","text":{"format":{"type":"json_schema"}}
        })),
    )
    .await?;
    assert_eq!(unsupported.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        unsupported.try_json::<Value>()?["error"]["code"],
        "unsupported_conversion"
    );
    let response = send(&mut app, "/v1/responses", bearer, Some(input.clone())).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let response = response.try_json::<Value>()?;
    assert_eq!(response["model"], "claude-public");
    assert_eq!(response["output"][0]["content"][0]["text"], "こんにちは");
    assert_eq!(response["usage"]["total_tokens"], 13);
    assert_eq!(
        response["usage"]["input_tokens_details"]["cached_tokens"],
        2
    );
    assert_eq!(response["usage"]["cache_creation_input_tokens"], 1);
    let mut input = input;
    input["stream"] = true.into();
    let response = send(&mut app, "/v1/responses", bearer, Some(input)).await?;
    let text = std::str::from_utf8(response.streamed_content())?;
    let frames = text
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    for (sequence, frame) in frames.iter().enumerate() {
        assert_eq!(frame["sequence_number"], sequence);
    }
    assert_eq!(frames[0]["type"], "response.created");
    assert!(frames.iter().any(
        |frame| frame["type"] == "response.output_text.delta" && frame["delta"] == "こんにちは"
    ));
    let complete = frames.last().unwrap();
    assert_eq!(complete["type"], "response.completed");
    assert_eq!(complete["response"]["usage"]["output_tokens"], 4);
    assert_eq!(complete["response"]["usage"]["input_tokens"], 9);
    assert_eq!(
        complete["response"]["output"][0]["id"],
        frames[2]["item"]["id"]
    );
    assert_eq!(complete["response"]["model"], "claude-public");
    assert!(!text.contains("claude-private"));
    for stream in [false, true] {
        let missing_alias = app
            .call(messages("/messages", "anthropic-caller", stream))
            .await?;
        assert_eq!(missing_alias.status(), StatusCode::NOT_FOUND);
        let invalid = app
            .call(messages("/v1/messages", "invalid-caller", stream))
            .await?;
        assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
        let restricted = app
            .call(messages("/v1/messages", "restricted-caller", stream))
            .await?;
        assert_eq!(restricted.status(), StatusCode::NOT_FOUND);
        let reply = app
            .call(messages("/v1/messages", "anthropic-caller", stream))
            .await?;
        reply.assert_ok();
        if stream {
            let frames = std::str::from_utf8(reply.streamed_content())?;
            assert!(frames.contains("event: message_stop"));
            assert!(frames.contains("claude-public"));
            assert!(!frames.contains("claude-private"));
        } else {
            let body = reply.try_json::<Value>()?;
            assert_eq!(body["model"], "claude-public");
            assert_eq!(body["content"][0]["text"], "こんにちは");
        }
    }
    let kimi_request = |stream| {
        json!({
            "model":"kimi-public","max_tokens":100,"stream":stream,
            "messages":[{"role":"user","content":"Hi!"}]
        })
    };
    let denied = send(
        &mut app,
        "/v1/messages",
        Some("Bearer kimi-upstream"),
        Some(kimi_request(false)),
    )
    .await?;
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    for stream in [false, true] {
        let reply = send(&mut app, "/v1/messages", bearer, Some(kimi_request(stream))).await?;
        reply.assert_ok();
        if stream {
            let frames = std::str::from_utf8(reply.streamed_content())?;
            assert!(frames.contains("event: message_stop"));
            assert!(frames.contains("kimi-public"));
            assert!(!frames.contains("kimi-private"));
        } else {
            let body = reply.try_json::<Value>()?;
            assert_eq!(body["model"], "kimi-public");
            assert_eq!(body["usage"]["output_tokens"], 4);
        }
    }
    task.await?;
    let log = fs::read_to_string(app.root().join("gateway.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows[2]["context"]["endpoint"], "responses");
    assert_eq!(rows[2]["context"]["upstream_endpoint"], "messages");
    assert_eq!(rows[3]["context"]["input_tokens"], 6);
    assert_eq!(rows[3]["context"]["output_tokens"], 4);
    assert_eq!(rows.len(), 8);
    for row in &rows[4..] {
        assert_eq!(row["context"]["endpoint"], "messages");
        assert_eq!(row["context"]["output_tokens"], 4);
    }
    for row in &rows[6..] {
        assert_eq!(row["context"]["model"], "kimi-public");
        assert_eq!(row["context"]["upstream_model"], "kimi-private");
        assert_eq!(row["context"]["upstream_endpoint"], "messages");
    }
    let rejected = send(
        &mut app,
        "/v1/responses",
        bearer,
        Some(json!({
            "model":"claude-public",
            "input":[{"role":"user","content":[
                {"type":"input_image","image_url":"https://example.invalid/image.png"}
            ]}]
        })),
    )
    .await?;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        rejected.try_json::<Value>()?["error"]["code"],
        "unsupported_conversion"
    );
    for stream in [false, true] {
        for unsupported in [
            json!({"input":[
                {"role":"user","content":"Think"},
                {"type":"reasoning","id":"rs_fixture","summary":[],"encrypted_content":"opaque"}
            ]}),
            json!({"input":"Search","tools":[{"type":"web_search"}]}),
        ] {
            let mut request = json!({"model":"claude-public","stream":stream});
            request
                .as_object_mut()
                .unwrap()
                .extend(unsupported.as_object().unwrap().clone());
            let rejected = send(&mut app, "/v1/responses", bearer, Some(request)).await?;
            assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
            let error = rejected.try_json::<Value>()?;
            assert!(
                matches!(
                    error["error"]["code"].as_str(),
                    Some("unsupported_conversion" | "unsupported_tool" | "unsupported_state")
                ),
                "{error}"
            );
            assert!(!error.to_string().contains("opaque"));
        }
    }
    Ok(())
}

#[tokio::test]
async fn anthropic_clients_bridge_to_responses_with_text_and_usage() -> TestResult {
    const PDF: &str = "JVBERi0xLjQKJSVFT0Y=";
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/private/v1", listener.local_addr()?);
    let upstream_task = tokio::spawn(async move {
        let response = json!({
            "id":"resp_upstream", "model":"private-responses", "status":"completed",
            "output":[{"type":"message","content":[{"type":"output_text","text":"ready"}]}],
            "usage":{"input_tokens":8,"output_tokens":3,"input_tokens_details":{"cached_tokens":2},"cache_creation_input_tokens":1}
        });
        let mut incomplete = response.clone();
        incomplete["status"] = "incomplete".into();
        incomplete["incomplete_details"]["reason"] = "max_output_tokens".into();
        let events = [
            json!({"type":"response.created","response":{"id":"resp_upstream"}}),
            json!({"type":"response.output_item.added","item":{"type":"message"}}),
            json!({"type":"response.content_part.added","part":{"type":"output_text","text":""},"output_index":0,"content_index":0}),
            json!({"type":"response.output_text.delta","delta":"ready","output_index":0,"content_index":0}),
            json!({"type":"response.content_part.done","part":{"type":"output_text","text":"ready"},"output_index":0,"content_index":0}),
            json!({"type":"response.incomplete","response":incomplete}),
        ].map(|event| format!("event: {}\ndata: {event}\n\n",event["type"].as_str().unwrap())).join("");
        for (stream, kind, payload) in [
            (false, "application/json", response.to_string()),
            (true, "text/event-stream", events),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), "POST /private/v1/responses HTTP/1.1");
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
            assert_eq!(headers["authorization"], "Bearer openai-upstream");
            assert!(!headers.contains_key("x-api-key"));
            let mut body = vec![0; headers["content-length"].parse().unwrap()];
            socket.read_exact(&mut body).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], "private-responses");
            assert_eq!(body["store"], false);
            assert_eq!(body["stream"], stream);
            assert_eq!(body["max_output_tokens"], 128);
            assert_eq!(body["instructions"], "Reply briefly.");
            assert_eq!(
                body["input"][0]["content"],
                json!([
                    {"type":"input_text","text":"  text  "},
                    {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")},
                    {"type":"input_file","filename":"fixture.pdf","file_data":format!("data:application/pdf;base64,{PDF}")},
                    {"type":"input_text","text":"after attachments"},
                ])
            );
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            socket.get_mut().write_all(header.as_bytes()).await.unwrap();
            socket
                .get_mut()
                .write_all(payload.as_bytes())
                .await
                .unwrap();
        }
    });
    let mut app = fixture()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL={url}\nOPENAI_API_KEY=openai-upstream\nCALLER_GENERAL=caller-all\nCALLER_LIMITED=caller-one\n"
        ),
    )?;
    let request = |body: Value| {
        http::Request::post("/v1/messages")
            .header("x-api-key", "caller-all")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
    };
    let mut query = json!({
        "model":"public-responses","system":[{"type":"text","text":"Reply briefly."}],
        "messages":[{"role":"user","content":[
            {"type":"text","text":"  text  "},
            {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
            {"type":"document","title":"fixture","source":{"type":"base64","media_type":"application/pdf","data":PDF}},
            {"type":"text","text":"after attachments"},
        ]}],
        "max_tokens":128,"stream":false,
    });
    let mut unsupported = query.clone();
    let mut remote = query.clone();
    remote["messages"][0]["content"][1]["source"] =
        json!({"type":"url","url":"https://example.invalid/image.png"});
    let rejected = app.call(request(remote)?).await?;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        rejected.try_json::<Value>()?["error"]["type"],
        "invalid_request_error"
    );
    unsupported["tools"] = json!([{"name":"unknown"}]);
    let invalid = app.call(request(unsupported)?).await?;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        invalid.try_json::<Value>()?["error"]["type"],
        "invalid_request_error"
    );
    for stream in [false, true] {
        for unsupported in [
            json!({"messages":[
                {"role":"user","content":"Think"},
                {"role":"assistant","content":[
                    {"type":"thinking","thinking":"private trace","signature":"opaque"}
                ]}
            ]}),
            json!({"tools":[{"type":"web_search_20250305","name":"web_search"}]}),
        ] {
            let mut query = query.clone();
            query["stream"] = stream.into();
            query
                .as_object_mut()
                .unwrap()
                .extend(unsupported.as_object().unwrap().clone());
            let rejected = app.call(request(query)?).await?;
            assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
            let error = rejected.try_json::<Value>()?;
            assert_eq!(error["error"]["type"], "invalid_request_error");
            assert!(!error.to_string().contains("opaque"));
        }
    }

    let response = app
        .call(request(query.clone())?)
        .await?
        .try_json::<Value>()?;
    assert_eq!(response["model"], "public-responses");
    assert_eq!(response["stop_reason"], "end_turn");
    assert_eq!(response["content"][0]["text"], "ready");
    assert_eq!(response["usage"]["input_tokens"], 5);
    assert_eq!(response["usage"]["cache_read_input_tokens"], 2);
    assert_eq!(response["usage"]["cache_creation_input_tokens"], 1);
    assert_ne!(response["id"], "resp_upstream");

    query["stream"] = true.into();
    let response = app.call(request(query)?).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let body = std::str::from_utf8(response.streamed_content())?;
    let frames = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(frames[0]["message"]["model"], "public-responses");
    assert_eq!(frames[2]["delta"]["text"], "ready");
    assert_eq!(frames[4]["delta"]["stop_reason"], "max_tokens");
    assert_eq!(frames[4]["usage"]["output_tokens"], 3);
    assert_eq!(frames[5]["type"], "message_stop");
    assert!(!body.contains("private-responses") && !body.contains("resp_upstream"));
    upstream_task.await?;
    let log = fs::read_to_string(app.root().join("gateway.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert!(
        rows.iter()
            .all(|row| row["context"]["endpoint"] == "messages"
                && row["context"]["upstream_endpoint"] == "responses"
                && row["context"]["input_tokens"] == 8)
    );
    Ok(())
}

#[tokio::test]
async fn bridged_tools_keep_call_ids_and_arguments_in_both_directions() -> TestResult {
    fn load(
        base: &std::path::Path,
        env: &Environment,
    ) -> Result<BTreeMap<String, Value>, ConfigError> {
        let mut configuration = config(base, env)?;
        let gateway = configuration.get_mut("ai_gateway").unwrap();
        gateway["models"] = json!({
            "public-claude":{"provider":"anthropic","model":"private-claude"},
            "public-openai":{"provider":"openai","model":"private-openai"},
        });
        gateway["keys"] = json!({
            "caller":{"key_env":"CALLER_GENERAL","models":["public-claude","public-openai"]}
        });
        Ok(configuration)
    }
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let history = tokio::spawn(async move {
        let jobs = [
            (
                "messages",
                json!({"stop_reason":"tool_use","content":[
                    {"type":"text","text":"I will check."},
                    {"type":"tool_use","id":"toolu_claude","name":"lookup","input":{"sku":"red"}},
                    {"type":"tool_use","id":"toolu_second","name":"lookup","input":{"sku":"blue"}}
                ]}),
            ),
            (
                "messages",
                json!({"stop_reason":"end_turn","content":[{"type":"text","text":"two items"}]}),
            ),
            (
                "responses",
                json!({"status":"completed","output":[
                    {"type":"function_call","call_id":"call_openai","name":"lookup","arguments":"{\"sku\":\"red\"}"}
                ]}),
            ),
            (
                "responses",
                json!({"status":"completed","output":[{"type":"message","content":[
                    {"type":"output_text","text":"request completed"}
                ]}]}),
            ),
        ];
        let mut requests = Vec::new();
        for (path, body) in jobs {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /private/v1/{path} HTTP/1.1"));
            let mut size = 0;
            let mut proper_auth = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    size = value.trim().parse().unwrap();
                }
                if path == "messages" && key.eq_ignore_ascii_case("x-api-key") {
                    proper_auth = value.trim() == "upstream-claude";
                }
                if path == "responses" && key.eq_ignore_ascii_case("authorization") {
                    proper_auth = value.trim() == "Bearer upstream-openai";
                }
            }
            assert!(proper_auth);
            let mut bytes = vec![0; size];
            socket.read_exact(&mut bytes).await.unwrap();
            requests.push(serde_json::from_slice::<Value>(&bytes).unwrap());
            let body = body.to_string();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket.get_mut().write_all(body.as_bytes()).await.unwrap();
        }
        requests
    });
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(load)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-group\nANTHROPIC_URL=http://{address}/private/v1\nANTHROPIC_API_KEY=upstream-claude\nOPENAI_URL=http://{address}/private/v1\nOPENAI_API_KEY=upstream-openai\n"
        ),
    )?;
    let bearer = Some("Bearer caller-group");
    let schema = json!({"type":"object","properties":{"sku":{"type":"string"}},"required":["sku"]});
    let request = json!({
        "model":"public-claude","input":"Check inventory","tools":[
            {"type":"function","name":"lookup","parameters":schema,"strict":false}
        ],
        "tool_choice":"required","parallel_tool_calls":true,
    });
    let mut unsupported = request.clone();
    unsupported["stream"] = true.into();
    unsupported["tools"][0]["type"] = "custom".into();
    assert_eq!(
        send(&mut app, "/v1/responses", bearer, Some(unsupported))
            .await?
            .status(),
        StatusCode::BAD_REQUEST
    );
    let first = send(&mut app, "/v1/responses", bearer, Some(request.clone()))
        .await?
        .try_json::<Value>()?;
    assert_eq!(first["status"], "completed");
    assert_eq!(first["model"], "public-claude");
    assert_eq!(first["tools"], request["tools"]);
    assert_eq!(first["tool_choice"], "required");
    assert_eq!(first["parallel_tool_calls"], true);
    let calls = first["output"].as_array().unwrap();
    assert_eq!(calls[1]["call_id"], "toolu_claude");
    assert_eq!(calls[2]["call_id"], "toolu_second");
    let mut next = request;
    next["input"] = json!([
        {"role":"user","content":"Check inventory"},
        {"role":"assistant","content":"I will check."},
        calls[1], calls[2],
        {"type":"function_call_output","call_id":"toolu_claude","output":"1"},
        {"type":"function_call_output","call_id":"toolu_second","output":"1"},
        {"role":"user","content":"How many in total?"}
    ]);
    let mut invalid = next.clone();
    invalid["input"][5]["call_id"] = "toolu_claude".into();
    assert_eq!(
        send(&mut app, "/v1/responses", bearer, Some(invalid))
            .await?
            .status(),
        StatusCode::BAD_REQUEST
    );
    let second = send(&mut app, "/v1/responses", bearer, Some(next))
        .await?
        .try_json::<Value>()?;
    assert_eq!(second["output"][0]["content"][0]["text"], "two items");

    let request = json!({
        "model":"public-openai","max_tokens":256,
        "messages":[{"role":"user","content":"Check inventory"}],
        "tools":[{"name":"lookup","input_schema":schema}],
        "tool_choice":{"type":"tool","name":"lookup","disable_parallel_tool_use":true},
    });
    let first = send(&mut app, "/v1/messages", bearer, Some(request.clone()))
        .await?
        .try_json::<Value>()?;
    assert_eq!(first["stop_reason"], "tool_use");
    assert_eq!(first["model"], "public-openai");
    assert_eq!(
        first["content"][0],
        json!({"type":"tool_use","id":"call_openai","name":"lookup","input":{"sku":"red"}})
    );
    let mut next = request;
    next["messages"].as_array_mut().unwrap().extend([
        json!({"role":"assistant","content":first["content"]}),
        json!({"role":"user","content":[
            {"type":"tool_result","tool_use_id":"call_openai","content":[{"type":"text","text":"not found"}],"is_error":true},
            {"type":"text","text":"Continue"},
        ]}),
    ]);
    let second = send(&mut app, "/v1/messages", bearer, Some(next))
        .await?
        .try_json::<Value>()?;
    assert_eq!(second["content"][0]["text"], "request completed");
    let requests = history.await?;
    assert_eq!(requests[0]["tools"][0]["input_schema"], schema);
    assert_eq!(requests[0]["tool_choice"]["type"], "any");
    assert_eq!(
        requests[1]["messages"][1]["content"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        requests[1]["messages"][2]["content"][1]["tool_use_id"],
        "toolu_second"
    );
    assert_eq!(
        requests[1]["messages"][2]["content"][2]["text"],
        "How many in total?"
    );
    assert_eq!(requests[2]["tools"][0]["parameters"], schema);
    assert_eq!(
        requests[2]["tool_choice"],
        json!({"type":"function","name":"lookup"})
    );
    assert_eq!(requests[2]["parallel_tool_calls"], false);
    assert_eq!(
        requests[3]["input"][2],
        json!({"type":"function_call_output","call_id":"call_openai","output":"Tool error: not found"})
    );
    Ok(())
}

#[tokio::test]
async fn gateway_localizes_native_and_bridged_sse_errors() -> TestResult {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let fail = || async {
        (
            [(http::header::CONTENT_TYPE, "text/event-stream")],
            "event: error\ndata: {\"type\":\"error\",\"error\":{\"message\":\"private upstream diagnostic\"}}\n\n",
        )
    };
    let router = axum::Router::new()
        .route("/v1/responses", axum::routing::post(move |axum::Json(body): axum::Json<Value>| async move {
            if body["input"].to_string().contains("nested-error") {
                return ([(http::header::CONTENT_TYPE, "text/event-stream")],
                    "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\",\"output\":[],\"error\":{\"message\":\"private upstream diagnostic\"}}}\n\n");
            }
            fail().await
        }))
        .route(
            "/v1beta/models/private-gemini:streamGenerateContent",
            axum::routing::post(fail),
        );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });

    let app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut values = config(base, env)?;
            let gateway = values.get_mut("ai_gateway").unwrap();
            gateway["models"] = json!({
                "public-openai":{"provider":"openai","model":"private-openai"},
                "public-gemini":{"provider":"gemini","model":"private-gemini",
                    "endpoints":["streamGenerateContent"]}
            });
            gateway["keys"] = json!({
                "caller":{"key_env":"CALLER_GENERAL","models":["public-openai","public-gemini"]}
            });
            Ok(values)
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=fixture-caller\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=fixture-openai\nGEMINI_URL=http://{address}/v1beta\nGEMINI_API_KEY=fixture-gemini\n"
        ),
    )?;
    let overrides = app.app().lang_path("vendor/ai-gateway/fr");
    fs::create_dir_all(&overrides)?;
    let override_message = "Le flux de test est interrompu.";
    fs::write(
        overrides.join("errors.json"),
        json!({"stream":override_message}).to_string(),
    )?;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let mut requests = Vec::new();
    for locale in [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant", "sv",
    ] {
        let catalog_locale = if locale == "sv" { "en" } else { locale };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("lang")
            .join(catalog_locale)
            .join("errors.json");
        let catalog: Value = serde_json::from_slice(&fs::read(path)?)?;
        let message = if locale == "fr" {
            Value::from(override_message)
        } else {
            catalog["stream"].clone()
        };
        for (path, body, error_field, kind) in [
            (
                "/v1/responses",
                json!({"model":"public-openai","input":"nested-error","stream":true}),
                "code",
                "upstream_error",
            ),
            (
                "/v1/messages",
                json!({"model":"public-openai","messages":[{"role":"user","content":"nested-error"}],"max_tokens":8,"stream":true}),
                "type",
                "api_error",
            ),
            (
                "/v1/responses",
                json!({"model":"public-openai","input":"fixture","stream":true}),
                "code",
                "upstream_error",
            ),
            (
                "/v1/messages",
                json!({"model":"public-openai","messages":[{"role":"user","content":"fixture"}],"max_tokens":8,"stream":true}),
                "type",
                "api_error",
            ),
            (
                "/v1beta/models/public-gemini:streamGenerateContent?alt=sse",
                json!({"contents":[{"role":"user","parts":[{"text":"fixture"}]}]}),
                "status",
                "UNAVAILABLE",
            ),
        ] {
            let request = match error_field {
                "type" => http::Request::post(path)
                    .header("x-api-key", "fixture-caller")
                    .header("anthropic-version", "2023-06-01"),
                "status" => http::Request::post(path).header("x-goog-api-key", "fixture-caller"),
                _ => http::Request::post(path).header("authorization", "Bearer fixture-caller"),
            };
            let request = request
                .header("accept-language", locale)
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body.to_string()))?;
            let kernel = Arc::clone(&kernel);
            let message = message.clone();
            requests.push(async move {
                let response = kernel.handle_transport(request).await;
                assert_eq!(response.status(), StatusCode::OK, "{locale} {path}");
                let body = axum::body::to_bytes(response.into_body(), 8192).await?;
                let body = std::str::from_utf8(&body)?;
                assert!(
                    !body.contains("private upstream diagnostic"),
                    "{locale} {path}"
                );
                let (frame, _) = body.rsplit_once("\n\n").unwrap();
                let error = frame.rsplit("event: error\ndata: ").next().unwrap();
                assert_ne!(error, frame, "{locale} {path}: {body}");
                let error: Value = serde_json::from_str(error)?;
                assert_eq!(error["error"][error_field], kind, "{locale} {path}");
                assert_eq!(error["error"]["message"], message, "{locale} {path}");
                Ok::<_, Box<dyn Error + Send + Sync>>(())
            });
        }
    }
    futures_util::future::try_join_all(requests).await?;
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn bridged_streams_translate_tool_arguments_and_terminal_events() -> TestResult {
    fn load(
        base: &std::path::Path,
        env: &Environment,
    ) -> Result<BTreeMap<String, Value>, ConfigError> {
        let mut configuration = config(base, env)?;
        let gateway = configuration.get_mut("ai_gateway").unwrap();
        gateway["models"] = json!({
            "stream-claude":{"provider":"anthropic","model":"private-claude"},
            "stream-openai":{"provider":"openai","model":"private-openai"},
        });
        gateway["keys"] = json!({
            "caller":{"key_env":"CALLER_GENERAL","models":["stream-claude","stream-openai"]}
        });
        Ok(configuration)
    }
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        let anthropic = vec![
            json!({"type":"message_start","message":{"usage":{"input_tokens":4}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_sse","name":"lookup","input":{}}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"sku\":"}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"\"rose\"}"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":5}}),
            json!({"type":"message_stop"}),
        ];
        let started = json!({"type":"function_call","id":"fc_sse","call_id":"call_sse","name":"lookup","arguments":"","status":"in_progress"});
        let mut completed = started.clone();
        completed["arguments"] = "{\"sku\":\"rose\"}".into();
        completed["status"] = "completed".into();
        let responses = vec![
            json!({"type":"response.created","response":{"status":"in_progress"}}),
            json!({"type":"response.output_item.added","output_index":0,"item":started}),
            json!({"type":"response.function_call_arguments.delta","output_index":0,"item_id":"fc_sse","delta":"{\"sku\":"}),
            json!({"type":"response.function_call_arguments.delta","output_index":0,"item_id":"fc_sse","delta":"\"rose\"}"}),
            json!({"type":"response.function_call_arguments.done","output_index":0,"item_id":"fc_sse","arguments":completed["arguments"]}),
            json!({"type":"response.output_item.done","output_index":0,"item":completed}),
            json!({"type":"response.completed","response":{"status":"completed","output":[completed],"usage":{"input_tokens":4,"output_tokens":5}}}),
        ];
        let mut malformed = responses.clone();
        malformed[4]["arguments"] = "{\"sku\":\"changed\"}".into();
        for (path, frames) in [
            ("messages", anthropic),
            ("responses", responses),
            ("responses", malformed),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /private/v1/{path} HTTP/1.1"));
            let mut size = 0;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    size = value.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; size];
            socket.read_exact(&mut bytes).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(request["stream"], true);
            assert_eq!(request["tools"][0]["name"], "lookup");
            let body = frames
                .iter()
                .map(|frame| format!("data: {frame}\n\n"))
                .collect::<String>();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len(),
            );
            socket.get_mut().write_all(header.as_bytes()).await.unwrap();
            socket.get_mut().write_all(body.as_bytes()).await.unwrap();
        }
    });
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(load)
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_GENERAL=caller-group\nANTHROPIC_URL=http://{address}/private/v1\nANTHROPIC_API_KEY=upstream-claude\nOPENAI_URL=http://{address}/private/v1\nOPENAI_API_KEY=upstream-openai\n"
        ),
    )?;
    let bearer = Some("Bearer caller-group");
    let schema = json!({"type":"object","properties":{"sku":{"type":"string"}}});
    let first = send(
        &mut app,
        "/v1/responses",
        bearer,
        Some(json!({
            "model":"stream-claude","input":"Find roses","stream":true,
            "tools":[{"type":"function","name":"lookup","parameters":schema}]
        })),
    )
    .await?;
    assert_eq!(first.status(), StatusCode::OK);
    let frames = |response: &TestResponse| -> Result<Vec<Value>, Box<dyn Error + Send + Sync>> {
        std::str::from_utf8(response.streamed_content())?
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .map(|line| serde_json::from_str(line).map_err(Into::into))
            .collect()
    };
    let response = frames(&first)?;
    for (sequence, event) in response.iter().enumerate() {
        assert_eq!(event["sequence_number"], sequence);
    }
    assert_eq!(response[2]["item"]["call_id"], "toolu_sse");
    assert_eq!(response[2]["item"]["status"], "in_progress");
    assert_eq!(response[3]["delta"], "{\"sku\":");
    assert_eq!(response[4]["delta"], "\"rose\"}");
    assert_eq!(response[5]["type"], "response.function_call_arguments.done");
    assert_eq!(response[6]["item"]["arguments"], "{\"sku\":\"rose\"}");
    assert_eq!(response[7]["type"], "response.completed");
    assert_eq!(response[7]["response"]["usage"]["output_tokens"], 5);
    assert_eq!(response[7]["response"]["tools"][0]["name"], "lookup");

    let request = json!({
        "model":"stream-openai","messages":[{"role":"user","content":"Find roses"}],"max_tokens":20,"stream":true,
        "tools":[{"name":"lookup","input_schema":schema}]
    });
    let first = send(&mut app, "/v1/messages", bearer, Some(request.clone())).await?;
    let response = frames(&first)?;
    assert_eq!(response[1]["content_block"]["id"], "call_sse");
    assert_eq!(response[2]["delta"]["partial_json"], "{\"sku\":");
    assert_eq!(response[3]["delta"]["partial_json"], "\"rose\"}");
    assert_eq!(response[4]["type"], "content_block_stop");
    assert_eq!(response[5]["delta"]["stop_reason"], "tool_use");
    assert_eq!(response[6]["type"], "message_stop");
    let malformed = send(&mut app, "/v1/messages", bearer, Some(request)).await?;
    let response = frames(&malformed)?;
    assert_eq!(response.last().unwrap()["type"], "error");
    assert!(
        !response
            .iter()
            .any(|event| event["type"] == "message_stop" || event["type"] == "content_block_stop")
    );
    upstream.await?;
    Ok(())
}

#[tokio::test]
async fn storage_profiles_gate_runtime_before_querying_disabled_tables() -> TestResult {
    use openrust::{
        database::DatabaseManager,
        http::client::{Factory, Response},
    };

    for profile in ["relay", "keys", "usage", "billing", "full"] {
        let mut app = TestApp::create(|builder| {
            let mut providers = openrust_ai::package_providers();
            providers.extend(openrust_ai_gateway::package_providers());
            builder
                .with_providers(providers)
                .with_env("GATEWAY_TEST_PROFILE", profile)
                .with_env("CALLER_GENERAL", "storage-profile-caller")
                .with_env("CALLER_LIMITED", "storage-profile-other")
                .with_env("DEEPSEEK_API_KEY", "storage-fixture-upstream")
                .with_config(|base, env| {
                    let profile = env.get("GATEWAY_TEST_PROFILE").unwrap();
                    let mut values = config(base, env)?;
                    if profile == "full" {
                        let mut ai = openrust_ai::default_config(env)?;
                        ai["providers"]["openai"]["live"] = "openai".into();
                        ai["providers"]["ark"]["ark_video_tasks"] = true.into();
                        values.insert("ai".into(), ai);
                    }
                    let gateway = values.get_mut("ai_gateway").unwrap();
                    gateway["enabled"] = true.into();
                    gateway["models"].as_object_mut().unwrap().remove("public-responses");
                    gateway["keys"]["general"]["models"] = json!(["public-chat"]);
                    gateway["groups"] = json!({"team":{"models":["public-chat"]}});
                    let billing = matches!(profile, "billing" | "full");
                    gateway["managed_keys"]["enabled"] = (profile == "keys" || billing).into();
                    gateway["usage"]["enabled"] = (profile == "usage" || billing).into();
                    if billing {
                        gateway["billing"] = json!({
                            "enabled":true,"reconciliation":profile == "full","version":"storage-fixture",
                            "upstream":{"deepseek":{"private-chat":{"currency":"USD","input":"1","output":"2"}}},
                            "downstream":{"public-chat":{"currency":"USD","input":"2","output":"4"}}
                        });
                    }
                    if profile == "full" {
                        gateway["models"]["gemini"] = json!({"provider":"gemini","model":"private-gemini",
                            "endpoints":["generateContent","batchGenerateContent"],"gemini_cached_contents":true});
                        gateway["models"]["voice"] = json!({"provider":"xai","model":"private-voice","endpoints":["tts"]});
                        gateway["models"]["live"] = json!({"provider":"openai","model":"private-live","endpoints":["live"]});
                        gateway["models"]["video-xai"] = json!({"provider":"xai","model":"private-xai","xai_video_tasks":true});
                        gateway["models"]["video-ark"] = json!({"provider":"ark","model":"private-ark","ark_video_tasks":true});
                        gateway["groups"]["premium"] = json!({"models":["public-chat"],
                            "quota":{"output_tokens_per_day":10000,"max_output_tokens":500},
                            "budget":{"currency":"USD","daily_limit":"10","max_output_tokens":500}});
                        gateway["image_tasks_disk"] = "local".into();
                    }
                    let prefix = format!("rt_{profile}_");
                    let connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                        (Some(url), _) => json!({"driver":"pgsql","url":url,"prefix":prefix,"prefix_indexes":true,"search_path":prefix}),
                        (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":prefix}),
                        _ => json!({"driver":"sqlite","database":base.join("storage-profile.sqlite")}),
                    };
                    values.insert("database".into(), json!({"default":"fixture","connections":{"fixture":connection}}));
                    Ok(values)
                })
        })?;
        fs::File::create(app.root().join("storage-profile.sqlite"))?;
        migrate_fixture(&mut app).await?;
        let db = app
            .app()
            .make::<DatabaseManager>()
            .await?
            .connection(None)?;
        let factory = app.app().make::<Factory>().await?;
        factory.fake(|request| {
            assert!(request.url().path().ends_with("/chat/completions"));
            Some(Ok(Response::new(StatusCode::OK, http::HeaderMap::new(), r#"{"choices":[{"message":{"content":"hello"}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#)))
        });
        let billing_enabled = matches!(profile, "billing" | "full");
        let managed = profile == "keys" || billing_enabled;
        let records = profile == "usage" || billing_enabled;
        let key = app
            .artisan(["ai:gateway:key:create", "fixture", "team"])
            .await;
        let token = if managed {
            key.assert_successful();
            let issued: Value = serde_json::from_str(key.stdout.trim())?;
            format!("Bearer {}", issued["token"].as_str().unwrap())
        } else {
            key.assert_exit_code(1);
            "Bearer storage-profile-caller".into()
        };
        let response = send(
            &mut app,
            "/v1/chat/completions",
            Some(&token),
            Some(json!({"model":"public-chat","messages":[{"role":"user","content":"hello"}]})),
        )
        .await?;
        assert_eq!(response.status(), StatusCode::OK, "{profile}");
        let response = send(&mut app, "/v1/usage", Some(&token), None).await?;
        assert_eq!(response.status().is_success(), records, "{profile}");
        if records {
            assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 1);
        }
        let billing = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
        billing.assert_exit_code(u8::from(!billing_enabled));
        let pruner = app
            .artisan(["ai:gateway:batch-files:prune", "--pretend"])
            .await;
        pruner.assert_exit_code(u8::from(profile != "full"));
        assert_eq!(
            db.get_schema_builder()
                .has_table("ai_gateway_gemini_batch_files")
                .await?,
            profile == "full"
        );
        let response = app
            .call(
                http::Request::get("/v1beta/batches")
                    .header("x-goog-api-key", token.strip_prefix("Bearer ").unwrap())
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(
            response.status().is_success(),
            profile == "full",
            "{profile}"
        );
        if profile == "full" {
            assert_eq!(db.table("migrations").count_column("*").await?, 21);
        }
        app.artisan(["migrate:rollback", "--force"])
            .await
            .assert_successful();
    }
    Ok(())
}
