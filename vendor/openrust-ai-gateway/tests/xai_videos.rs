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
            ("POST", "edits"),
            ("GET", "provider-2"),
            ("POST", "extensions"),
            ("GET", "provider-3"),
            ("POST", "generations"),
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
                json!({"status":"done","video":{"duration":4,"url":"https://media.example/video.mp4"}})
            }.to_string();
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });

    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::openrust_providers();
        providers.extend(openrust_ai_gateway::openrust_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut gateway = openrust_ai_gateway::default_config(env)?;
            gateway["unversioned_paths"] = true.into();
            gateway["models"] = json!({"video":{"provider":"video","model":"upstream-video","xai_video_tasks":true}});
            gateway["keys"] = json!({"a":{"key_env":"VIDEO_KEY_A","models":["video"]},
                "b":{"key_env":"VIDEO_KEY_B","models":["video"]}});
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            let database = match (env.get("OPENRUST_TEST_POSTGRES_URL"),env.get("OPENRUST_TEST_MYSQL_URL")) {
                (Some(url),_) => json!({"driver":"pgsql","url":url,"prefix":"xvt_","prefix_indexes":true}),
                (_,Some(url)) => json!({"driver":"mysql","url":url,"prefix":"xvt_"}),
                _ => json!({"driver":"sqlite","database":base.join("video.sqlite")}),
            };
            Ok([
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

    for (index, submit, status_prefix) in [
        (1, "/v1/videos", "/v1/videos/generations"),
        (2, "/v1/videos/edits", "/v1/videos/edits"),
        (3, "/v1/videos/extensions", "/v1/videos/extensions"),
        (4, "/videos/generations", "/videos"),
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
        let data = accepted.json::<Value>()?;
        let id = data["request_id"].as_str().unwrap();
        assert_eq!(id.len(), 26);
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
                assert_eq!(
                    response.json::<Value>()?,
                    json!({
                        "request_id":id,"status":"done","model":"video","video":{"duration":4}
                    })
                );
            }
        }
    }
    upstream.await??;
    Ok(())
}
