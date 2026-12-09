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
async fn ark_aliases_preserve_task_ownership() -> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        for (index, method, path) in [
            (1, "POST", ""),
            (4, "GET", "/cgt-1"),
            (2, "POST", ""),
            (1, "DELETE", "/cgt-1"),
            (1, "GET", "/cgt-1"),
            (3, "GET", "/cgt-2"),
            (2, "GET", "/cgt-2"),
            (2, "GET", "/cgt-2"),
            (2, "GET", "/cgt-2"),
        ] {
            let (stream, _) = timeout(Duration::from_secs(45), listener.accept()).await??;
            let mut socket = BufReader::new(stream);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(
                line.trim_end(),
                format!("{method} /api/v3/contents/generations/tasks{path} HTTP/1.1")
            );
            let mut authorized = false;
            let mut length = 0;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                if name.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == "Bearer video-fixture";
                }
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if method == "POST" {
                let payload: Value = serde_json::from_slice(&body)?;
                assert_eq!(payload["model"], "private-ark");
                if index == 2 {
                    assert_eq!(payload["content"][0]["draft_task"]["id"], "cgt-1");
                }
            }
            let body = match method {
                "POST" => json!({"id":format!("cgt-{index}")}),
                "GET" if index == 4 => {
                    json!({"id":"cgt-1","model":"private-ark","status":"queued"})
                }
                "GET" if index == 1 => {
                    json!({"id":"cgt-1","model":"private-ark","status":"cancelled"})
                }
                "GET" if index == 3 => json!({"id":"unrelated","status":"succeeded",
                    "usage":{"completion_tokens":999}}),
                "GET" => json!({"id":"cgt-2","model":"private-ark","status":"succeeded",
                    "usage":{"completion_tokens":250000,"total_tokens":250000}}),
                _ => json!({}),
            }
            .to_string();
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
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
            gateway["models"] = json!({
                "public-ark":{"provider":"ark","model":"private-ark","ark_video_tasks":true},
                "other":{"provider":"ark","model":"private-other"}
            });
            gateway["keys"] = json!({
                "a":{"key_env":"ARK_A","models":["public-ark"]},
                "b":{"key_env":"ARK_B","models":["public-ark"]},
                "c":{"key_env":"ARK_C","models":["other"]},
                "quota":{"key_env":"ARK_QUOTA","group":"quota"}
            });
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            gateway["groups"]["team"] = json!({"models":["public-ark"],
                "budget":{"currency":"USD","daily_limit":"3","max_output_tokens":5}});
            gateway["keys"]["a"]["group"] = json!("team");
            gateway["groups"]["quota"] = json!({"models":["public-ark"],
                "quota":{"output_tokens_per_day":1000000,"max_output_tokens":500000}});
            gateway["accounts"]["ark"]["budget"] =
                json!({"currency":"CNY","daily_limit":"1.6","max_output_tokens":5});
            gateway["billing"] = json!({
                "enabled":true,"reconciliation":true,"version":"ark-fixture",
                "upstream":{"ark":{"private-ark":{"currency":"CNY","input":"0","output":"2","video_max_cost":"0.8"}}},
                "downstream":{"public-ark":{"currency":"USD","input":"0","output":"4","video_max_cost":"1.5"}}
            });
            let database = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                (Some(url), _) => json!({"driver":"pgsql","url":url,"prefix":"ark_","prefix_indexes":true}),
                (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":"ark_"}),
                _ => json!({"driver":"sqlite","database":base.join("ark.sqlite")}),
            };
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("queue".into(), json!({"default":"database","connections":{"database":{"driver":"database","connection":"fixture","table":"jobs","retry_after":60}},"failed":{"driver":"null"}})),
                ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"}}})),

                ("ai_gateway".into(), gateway),
                ("ai".into(), json!({"providers":{"ark":{"driver":"openai-compatible","ark_video_tasks":true,"url":env.get_utf8("ARK_URL")?,"key_env":"ARK_SECRET"}}})),
                ("database".into(),json!({"default":"fixture","connections":{"fixture":database}})),
            ].into())
        })
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nARK_URL=http://{address}/api/v3\nARK_SECRET=video-fixture\nARK_A=ark-a\nARK_B=ark-b\nARK_C=ark-c\nARK_QUOTA=ark-quota\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let tasks = "/contents/generations/tasks";
    let payload = json!({"model":"public-ark","content":[{"type":"text","text":"A square"}]});
    let denied = app
        .call(request(
            "POST",
            format!("/api/v3{tasks}"),
            "ark-c",
            &payload,
        )?)
        .await?;
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    let limited = app
        .call(request(
            "POST",
            format!("/api/v3{tasks}"),
            "ark-quota",
            &payload,
        )?)
        .await?;
    assert_eq!(limited.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        limited.try_json::<Value>()?["error"]["message"],
        "方舟视频任务暂无法核定输出 Token 配额"
    );
    let created = app
        .call(request(
            "POST",
            format!("/api/v3{tasks}"),
            "ark-a",
            &payload,
        )?)
        .await?;
    created.assert_ok();
    let data = created.try_json::<Value>()?;
    let id = data["id"].as_str().unwrap();
    assert_eq!(id.len(), 26);
    for method in ["GET", "DELETE"] {
        let denied = app
            .call(request(
                method,
                format!("/v3{tasks}/{id}"),
                "ark-b",
                &Value::Null,
            )?)
            .await?;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    }
    let status = app
        .call(request(
            "GET",
            format!("/v3{tasks}/{id}"),
            "ark-a",
            &Value::Null,
        )?)
        .await?;
    status.assert_ok();
    assert_eq!(
        status.try_json::<Value>()?,
        json!({"id":id,"model":"public-ark","status":"queued"})
    );
    let draft =
        json!({"model":"public-ark","content":[{"type":"draft_task","draft_task":{"id":id}}]});
    let denied = app
        .call(request("POST", tasks.into(), "ark-b", &draft)?)
        .await?;
    assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    let completion = app
        .call(request("POST", tasks.into(), "ark-a", &draft)?)
        .await?;
    completion.assert_ok();
    let completion = completion.try_json::<Value>()?;
    let completed_id = completion["id"].as_str().unwrap();
    for (key, code) in [
        ("ark-a", "budget_exceeded"),
        ("ark-b", "account_budget_exceeded"),
    ] {
        let mut request = request("POST", tasks.into(), key, &payload)?;
        request
            .headers_mut()
            .insert("accept-language", "ja".parse()?);
        let denied = app.call(request).await?;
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
    for (name, flag, reserved) in [("team", None, "3"), ("ark", Some("--account"), "1.6")] {
        let balance = app
            .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
            .await;
        balance.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
            reserved
        );
    }
    let deleted = app
        .call(request(
            "DELETE",
            format!("/v1{tasks}/{id}"),
            "ark-a",
            &Value::Null,
        )?)
        .await?;
    deleted.assert_ok();
    assert_eq!(deleted.try_json::<Value>()?, json!({}));
    let status = app
        .call(request(
            "GET",
            format!("{tasks}/{id}"),
            "ark-a",
            &Value::Null,
        )?)
        .await?;
    status.assert_ok();
    assert_eq!(status.try_json::<Value>()?["id"], id);
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await?
        .connection(Some("fixture"))?;
    for dispatched in [1, 0] {
        let recovery = app.artisan(["ai:gateway:videos:recover", "--ark"]).await;
        recovery.assert_successful();
        assert_eq!(
            serde_json::from_str::<Value>(&recovery.stdout)?,
            json!({"dispatched":dispatched})
        );
        if dispatched == 1 {
            Box::pin(app.artisan(["queue:work", "--queue=ai-gateway-polls", "--once"]))
                .await
                .assert_successful();
        }
    }
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("resource_id", "=", completed_id)
            .where_null("finished_at")
            .update(
                [("background_poll_at".into(), 1_i64.into())]
                    .into_iter()
                    .collect()
            )
            .await?,
        1
    );
    app.artisan(["ai:gateway:poll:dispatch"])
        .await
        .assert_successful();
    Box::pin(app.artisan(["queue:work", "--queue=ai-gateway-polls", "--once"]))
        .await
        .assert_successful();
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("resource_id", "=", completed_id)
            .where_not_null("finished_at")
            .count_column("*")
            .await?,
        1
    );
    for _ in 0..2 {
        let status = app
            .call(request(
                "GET",
                format!("/v3{tasks}/{completed_id}"),
                "ark-a",
                &Value::Null,
            )?)
            .await?;
        status.assert_ok();
        assert_eq!(
            status.try_json::<Value>()?["usage"]["completion_tokens"],
            250000
        );
    }
    assert_eq!(db.table("ai_gateway_usage").count_column("*").await?, 2);
    assert_eq!(
        db.table("ai_gateway_ark_video_tasks")
            .count_column("*")
            .await?,
        2
    );
    for (name, flag, reserved, booked) in [
        ("team", None, "0", "1"),
        ("ark", Some("--account"), "0.8", "0"),
    ] {
        let balance = app
            .artisan(["ai:gateway:budget:show", name].into_iter().chain(flag))
            .await;
        balance.assert_successful();
        let balance = serde_json::from_str::<Value>(&balance.stdout)?;
        assert_eq!(balance["reserved"], reserved);
        assert_eq!(balance["booked_within_limit"], booked);
    }
    assert_eq!(
        db.table("ai_gateway_usage")
            .r#where("resource_id", "=", completed_id)
            .r#where("upstream_request_id", "=", "cgt-2")
            .r#where("outcome", "=", "completed")
            .r#where("input_tokens", "=", 0_i64)
            .r#where("output_tokens", "=", 250000_i64)
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(db.table("ai_gateway_charges").count_column("*").await?, 4);
    assert_eq!(
        db.table("ai_gateway_charges")
            .r#where("direction", "=", "receivable")
            .r#where("state", "=", "priced")
            .r#where("amount", "=", "1")
            .count_column("*")
            .await?,
        1
    );
    assert_eq!(
        db.table("ai_gateway_charges")
            .r#where("direction", "=", "cost")
            .r#where("state", "=", "awaiting_usage")
            .count_column("*")
            .await?,
        1
    );
    let usage = app
        .artisan([
            "ai:gateway:usage:list",
            &format!("--request-id={completed_id}"),
        ])
        .await;
    usage.assert_successful();
    let usage: Value = serde_json::from_str(&usage.stdout)?;
    let attempt = usage["usage"][0]["id"].as_str().unwrap();
    let dispatch = usage["usage"][0]["dispatch_started_at"].as_i64().unwrap();
    let invoice = app.root().join("ark-invoice.json");
    let mut statement = json!({
            "source":"fixture-invoice","statement_id":"ark-video-unmatched","revision":1,
            "complete":true,"starts_at":dispatch,"ends_at":dispatch + 60,
            "entries":[
                {"id":"ark-video-wrong-provider","provider":"another-connection",
                    "upstream_request_id":"cgt-2","currency":"CNY","amount":"0.5"}
            ]
    });
    std::fs::write(&invoice, serde_json::to_vec(&statement)?)?;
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
    let reconcile = [
        "ai:gateway:budget:reconcile",
        attempt,
        "--direction=cost",
        "--actor=fixture",
    ];
    let wrong = app
        .artisan(
            reconcile
                .into_iter()
                .chain(["--reference=ark-video-wrong-provider"]),
        )
        .await;
    assert_ne!(wrong.status, 0);
    let balance = app
        .artisan(["ai:gateway:budget:show", "ark", "--account"])
        .await;
    balance.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&balance.stdout)?["reserved"],
        "0.8"
    );
    statement["statement_id"] = "ark-video".into();
    statement["entries"][0]["id"] = "ark-video-cost".into();
    statement["entries"][0]["provider"] = "ark".into();
    std::fs::write(&invoice, serde_json::to_vec(&statement)?)?;
    for duplicate in [false, true] {
        let imported = app.artisan(import).await;
        imported.assert_successful();
        let imported: Value = serde_json::from_str(&imported.stdout)?;
        assert_eq!(imported["duplicate"], duplicate);
        assert_eq!(imported["entries"][0]["state"], "matched");
        assert_eq!(imported["entries"][0]["attempt_id"], attempt);
    }
    for _ in 0..2 {
        app.artisan(reconcile.into_iter().chain(["--reference=ark-video-cost"]))
            .await
            .assert_successful();
    }
    let balance = app
        .artisan(["ai:gateway:budget:show", "ark", "--account"])
        .await;
    balance.assert_successful();
    let balance: Value = serde_json::from_str(&balance.stdout)?;
    assert_eq!(balance["reserved"], "0");
    assert_eq!(balance["booked_within_limit"], "0.5");
    upstream.await??;
    Ok(())
}

fn request(
    method: &str,
    path: String,
    key: &str,
    body: &Value,
) -> Result<http::Request<Body>, http::Error> {
    http::Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(if body.is_null() {
            Body::empty()
        } else {
            Body::from(body.to_string())
        })
}
