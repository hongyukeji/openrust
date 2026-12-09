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
async fn video_tasks_are_bound_to_the_creating_key_and_operation()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/v1", listener.local_addr()?);
    let upstream = tokio::spawn(async move {
        for (method, resource) in [
            ("POST", "generations"),
            ("GET", "provider-1"),
            ("GET", "provider-1"),
            ("POST", "edits"),
            ("GET", "provider-2"),
            ("GET", "provider-2"),
            ("POST", "extensions"),
            ("GET", "provider-3"),
            ("GET", "provider-3"),
            ("POST", "generations"),
            ("GET", "provider-4"),
            ("GET", "provider-4"),
            ("GET", "provider-4"),
        ] {
            let (stream, _) = timeout(Duration::from_secs(8), listener.accept()).await??;
            let mut socket = BufReader::new(stream);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(
                line.trim_end(),
                format!("{method} /v1/videos/{resource} HTTP/1.1")
            );
            let mut length = 0;
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                if name.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == "Bearer video-provider";
                }
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            let number = match resource {
                "generations" => {
                    let payload: Value = serde_json::from_slice(&body)?;
                    assert_eq!(payload["model"], "upstream-video");
                    payload["duration"].as_u64().unwrap()
                }
                "edits" | "extensions" => {
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body)?["model"],
                        "upstream-video"
                    );
                    if resource == "edits" { 2 } else { 3 }
                }
                _ => 0,
            };
            let response = if method == "POST" {
                json!({"request_id":format!("provider-{number}")})
            } else {
                let host = if resource == "provider-4" {
                    "untrusted.fixture.invalid"
                } else {
                    "media.fixture.invalid"
                };
                json!({
                    "status":"done",
                    "model":"upstream-video",
                    "video":{"duration":4,"url":format!("https://{host}/video.mp4?signature=fixture")},
                    "usage":{"cost_in_usd_ticks":500000000}
                })
            }.to_string();
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });

    static QUEUE_TABLES: &[openrust::database::migrations::MigrationEntry] =
        &[openrust::database::migrations::MigrationEntry::new(
            "database/migrations/2026_11_01_000001_create_queue_tables.rs",
            &openrust::queue::QueueTables,
        )];
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_migrations(QUEUE_TABLES).with_config(|base, env| {
            let mut gateway = openrust_ai_gateway::default_config(env)?;
            gateway["unversioned_paths"] = true.into();
            gateway["video_task_result_origins"] = json!(["https://media.fixture.invalid"]);
            gateway["models"] = json!({"video":{"provider":"video","model":"upstream-video","xai_video_tasks":true}});
            gateway["keys"] = json!({"a":{"key_env":"VIDEO_KEY_A","models":["video"]},
                "b":{"key_env":"VIDEO_KEY_B","models":["video"]}});
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["groups"]["team"] = json!({"models":["video"],
                "budget":{"currency":"USD","daily_limit":"3","max_output_tokens":5}});
            gateway["keys"]["a"]["group"] = json!("team");
            gateway["accounts"]["video"]["budget"] =
                json!({"currency":"USD","daily_limit":"0.25","max_output_tokens":5});
            gateway["billing"] = json!({
                "enabled":true,"reconciliation":true,"version":"video-fixture",
                "upstream":{"video":{"upstream-video":{"currency":"USD","input":"0","output":"0","video_max_cost":"0.1"}}},
                "downstream":{"video":{"currency":"USD","input":"0","output":"0","video_per_second":"0.075"}}
            });
            let database = match (env.get("TEST_POSTGRES_URL"),env.get("TEST_MYSQL_URL")) {
                (Some(url),_) => json!({"driver":"pgsql","url":url,"prefix":"xvt_","prefix_indexes":true}),
                (_,Some(url)) => json!({"driver":"mysql","url":url,"prefix":"xvt_"}),
                _ => json!({"driver":"sqlite","database":base.join("video.sqlite")}),
            };
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","connection":"fixture","table":"jobs","retry_after":60}},"failed":{"driver":"null"}})),
                ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"}}})),

                ("ai_gateway".into(), gateway),
                ("ai".into(), json!({"providers":{"video":{"driver":"xai",
                    "url":env.get_utf8("VIDEO_URL")?,"key_env":"VIDEO_SECRET"}}})),
                ("database".into(), json!({"default":"fixture","connections":{"fixture":database}})),
            ].into())
        })
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nVIDEO_URL={url}\nVIDEO_SECRET=video-provider\nVIDEO_KEY_A=video-a\nVIDEO_KEY_B=video-b\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(None)?;
    const VIDEO: &[u8] = b"\0\0\0\x18ftypmp42";
    let factory = app.app().make::<openrust::http::client::Factory>().await?;
    factory.fake(|request| {
        let host = request.url().host_str()?;
        if !host.ends_with(".fixture.invalid") {
            return None;
        }
        assert_eq!(host, "media.fixture.invalid");
        assert_eq!(request.url().scheme(), "https");
        assert_eq!(request.url().query(), Some("signature=fixture"));
        assert!(request.headers().get("authorization").is_none());
        let mut headers = http::HeaderMap::new();
        headers.insert("content-type", http::HeaderValue::from_static("video/mp4"));
        Some(Ok(openrust::http::client::Response::new(
            StatusCode::OK,
            headers,
            VIDEO.to_vec(),
        )))
    });

    for (index, submit, status_prefix, hold, group_booked, account_booked) in [
        (
            1,
            "/v1/videos",
            "/v1/videos/generations",
            "1.125",
            "0.3",
            "0.05",
        ),
        (2, "/videos/edits", "/videos/edits", "0.675", "0.6", "0.1"),
        (
            3,
            "/videos/extensions",
            "/videos/extensions",
            "1.875",
            "0.9",
            "0.15",
        ),
        (4, "/videos/generations", "/videos", "1.125", "1.2", "0.2"),
    ] {
        let accepted = app
            .call(
                http::Request::post(submit)
                    .header("authorization", "Bearer video-a")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"model":"video","prompt":"A square","duration":index}).to_string(),
                    ))?,
            )
            .await?;
        accepted.assert_ok();
        let data = accepted.try_json::<Value>()?;
        let id = data["request_id"].as_str().unwrap();
        assert_eq!(id.len(), 26);
        if matches!(index, 2 | 3) {
            for path in [
                format!("/v1{status_prefix}/{id}"),
                format!("/v1{status_prefix}/{id}/content"),
            ] {
                let response = app
                    .call(
                        http::Request::get(path)
                            .header("authorization", "Bearer video-b")
                            .body(Body::empty())?,
                    )
                    .await?;
                assert_eq!(response.status(), StatusCode::NOT_FOUND);
            }
        }
        let usage = || db.table("ai_gateway_usage").r#where("request_id", "=", id);
        assert_eq!(
            usage().where_null("finished_at").count_column("*").await?,
            1
        );
        for (arguments, expected) in [
            (vec!["ai:gateway:budget:show", "team"], hold),
            (vec!["ai:gateway:budget:show", "video", "--account"], "0.1"),
        ] {
            let budget = app.artisan(arguments).await;
            budget.assert_successful();
            assert_eq!(
                serde_json::from_str::<Value>(&budget.stdout)?["reserved"],
                expected
            );
        }
        if index == 4 {
            for expected in [1, 0] {
                let command = app.artisan(["ai:gateway:poll:dispatch", "--limit=1"]).await;
                command.assert_successful();
                assert_eq!(
                    serde_json::from_str::<Value>(&command.stdout)?["dispatched"],
                    expected
                );
                if expected == 1 {
                    Box::pin(app.artisan(["queue:work", "--queue=ai-gateway-polls", "--once"]))
                        .await
                        .assert_successful();
                }
            }
            assert_eq!(
                usage()
                    .where_not_null("finished_at")
                    .count_column("*")
                    .await?,
                1
            );
        }
        for (token, path, expected) in [
            (
                "video-b",
                format!("{status_prefix}/{id}"),
                StatusCode::NOT_FOUND,
            ),
            (
                "video-a",
                format!("/v1/videos/wrong/{id}"),
                StatusCode::NOT_FOUND,
            ),
            ("video-a", format!("{status_prefix}/{id}"), StatusCode::OK),
        ] {
            let response = app
                .call(
                    http::Request::get(path)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())?,
                )
                .await?;
            assert_eq!(response.status(), expected);
            if expected == StatusCode::OK {
                let mut payload =
                    json!({"request_id":id,"status":"done","model":"video","video":{"duration":4}});
                if index != 4 {
                    payload["video"]["url"] = json!(format!("/v1/videos/{id}/content"));
                }
                assert_eq!(response.try_json::<Value>()?, payload);
            }
        }
        let download = format!("{status_prefix}/{id}/content");
        let denied = app
            .call(
                http::Request::get(&download)
                    .header("authorization", "Bearer video-b")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
        let download = if index == 1 {
            format!("/v1/videos/{id}/content")
        } else {
            download
        };
        let response = app
            .call(
                http::Request::get(download)
                    .header("authorization", "Bearer video-a")
                    .body(Body::empty())?,
            )
            .await?;
        if index == 4 {
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        } else {
            response
                .assert_ok()
                .assert_header("content-type", "video/mp4")
                .assert_header("cache-control", "private, no-store")
                .assert_header("x-content-type-options", "nosniff");
            assert_eq!(response.body(), VIDEO);
        }
        let rows = usage().get_rows().await?;
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        use openrust::database::Value as DbValue;
        assert_eq!(row.get("outcome"), Some(&DbValue::Text("completed".into())));
        assert_eq!(row.get("usage_state"), Some(&DbValue::Text("final".into())));
        assert_eq!(
            row.get("upstream_request_id"),
            Some(&DbValue::Text(format!("provider-{index}")))
        );
        let Some(DbValue::Text(evidence)) = row.get("resource_usage") else {
            panic!("缺少视频用量证据");
        };
        assert_eq!(
            serde_json::from_str::<Value>(evidence)?,
            json!({"video_duration_seconds":4,"cost_in_usd_ticks":500000000})
        );
        let Some(DbValue::Text(attempt)) = row.get("id") else {
            panic!("缺少视频用量编号");
        };
        for (direction, amount) in [("cost", "0.05"), ("receivable", "0.3")] {
            let charge = db
                .table("ai_gateway_charges")
                .r#where("attempt_id", "=", attempt.as_str())
                .r#where("direction", "=", direction)
                .first_row()
                .await?
                .expect("缺少视频计费记录");
            assert_eq!(charge.get("amount"), Some(&DbValue::Text(amount.into())));
            assert_eq!(charge.get("state"), Some(&DbValue::Text("priced".into())));
        }
        for (arguments, expected) in [
            (vec!["ai:gateway:budget:show", "team"], group_booked),
            (
                vec!["ai:gateway:budget:show", "video", "--account"],
                account_booked,
            ),
        ] {
            let budget = app.artisan(arguments).await;
            budget.assert_successful();
            let budget: Value = serde_json::from_str(&budget.stdout)?;
            assert_eq!(budget["reserved"], "0");
            assert_eq!(budget["booked_within_limit"], expected);
        }
    }
    for (path, code) in [
        ("/v1/videos/extensions", "budget_exceeded"),
        ("/v1/videos", "account_budget_exceeded"),
    ] {
        let denied = app
            .call(
                http::Request::post(path)
                    .header("authorization", "Bearer video-a")
                    .header("accept-language", "ja")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"model":"video","prompt":"A square","duration":5}).to_string(),
                    ))?,
            )
            .await?;
        assert_eq!(denied.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(denied.headers().contains_key(http::header::RETRY_AFTER));
        let error = denied.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code);
        let message = if code == "budget_exceeded" {
            "グループの予算が不足しています。"
        } else {
            "上流アカウントのコスト予算が不足しています。"
        };
        assert_eq!(error["error"]["message"], message);
    }
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 4);
    upstream.await??;
    Ok(())
}
