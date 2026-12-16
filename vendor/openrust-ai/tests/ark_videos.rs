use std::{error::Error, time::Duration};

use openrust::{
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::Ai;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn ark_video_tasks_use_native_paths_and_credentials()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        for (method, path) in [("POST", ""), ("GET", "/cgt-test"), ("DELETE", "/cgt-test")] {
            let (stream, _) = timeout(Duration::from_secs(8), listener.accept()).await??;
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
                assert_eq!(
                    serde_json::from_slice::<Value>(&body)?["model"],
                    "video-fixture-model"
                );
            }
            let body = if method == "POST" {
                r#"{"id":"cgt-test"}"#
            } else if method == "GET" {
                r#"{"status":"succeeded","content":{"video_url":"https://media.example/video.mp4"}}"#
            } else {
                "{}"
            };
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"})), ("ai".into(), json!({"providers":{"video":{
            "driver":"openai-compatible","ark_video_tasks":true,"url":env.get_utf8("VIDEO_TEST_URL")?,"key_env":"VIDEO_TEST_TOKEN"
        }}}))].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/video-test", || async {
                    let provider = Ai::text_provider(Some("video")).unwrap();
                    let video = provider.ark_video_gateway().unwrap();
                    assert!(video.get_ark_video("../other").await.is_err());
                    assert!(video.delete_ark_video("../other").await.is_err());
                    let body = json!({"model":"video-fixture-model"});
                    let created = video.create_ark_video(&body).await.unwrap();
                    assert_eq!(created.json::<Value>().unwrap()["id"], "cgt-test");
                    let result = video.get_ark_video("cgt-test").await.unwrap();
                    assert!(video.delete_ark_video("cgt-test").await.unwrap().successful());
                    Response::json(StatusCode::OK, result.json::<Value>().unwrap())
                })?;
                Ok(())
            }))
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!("VIDEO_TEST_URL=http://{address}/api/v3\nVIDEO_TEST_TOKEN=video-fixture\n"),
    )?;
    let result = app.get("/video-test").await?;
    result.assert_ok();
    assert_eq!(result.try_json::<Value>()?["status"], "succeeded");
    upstream.await??;
    Ok(())
}
