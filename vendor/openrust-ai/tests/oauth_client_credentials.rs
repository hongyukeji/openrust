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

type TestError = Box<dyn Error + Send + Sync>;

#[tokio::test]
async fn oauth_credentials_are_cached_and_isolated_per_connection() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        let mint =
            |token, ttl| json!({"access_token":token,"token_type":"Bearer","expires_in":ttl});
        let token_path = "POST /oauth/token HTTP/1.1";
        let resource_path = "GET /api/v3/contents/generations/tasks/cgt-fixture HTTP/1.1";
        for (path, authorization, status, json) in [
            (token_path, "Basic YTphMQ==", 200, mint("token-a", 1)),
            (
                resource_path,
                "Bearer token-a",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (
                resource_path,
                "Bearer token-a",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (token_path, "Basic YjpiMQ==", 200, mint("token-b", 60)),
            (
                resource_path,
                "Bearer token-b",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (token_path, "Basic YTphMQ==", 200, mint("token-renewed", 60)),
            (resource_path, "Bearer token-renewed", 401, json!({})),
            (
                token_path,
                "Basic YTphMQ==",
                401,
                json!({"error":"invalid_client"}),
            ),
            (
                token_path,
                "Basic YTphMQ==",
                200,
                mint("token-restarted", 60),
            ),
            (
                resource_path,
                "Bearer token-restarted",
                200,
                json!({"id":"cgt-fixture"}),
            ),
        ] {
            let (socket, _) = timeout(Duration::from_secs(30), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), path);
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
                    authorized = value.trim() == authorization;
                }
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if path == token_path {
                let form: std::collections::BTreeMap<_, _> =
                    url::form_urlencoded::parse(&body).into_owned().collect();
                assert_eq!(form["grant_type"], "client_credentials");
                assert_eq!(form["scope"], "video:read");
            }
            let body = json.to_string();
            let wire = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.get_mut().write_all(wire.as_bytes()).await?;
        }
        Ok::<_, TestError>(())
    });
    let app = || -> Result<TestApp, TestError> {
        let app = TestApp::create(|builder| {
            builder.with_providers(openrust_ai::openrust_providers())
                .with_config(|_, env| {
                    let url = env.get_utf8("UPSTREAM_URL")?;
                    let token_url = env.get_utf8("TOKEN_URL")?;
                    let connection = |client_id, client_secret_env| {
                        json!({
                            "driver":"openai-compatible","ark_video_tasks":true,
                            "url":url,
                            "oauth_client_credentials":{
                                "token_url":token_url,
                                "client_id":client_id,"client_secret_env":client_secret_env,"scope":"video:read"
                            }
                        })
                    };
                    Ok([("ai".into(), json!({"providers":{
                        "a":connection("a","OAUTH_SECRET_A"), "b":connection("b","OAUTH_SECRET_B")
                    }}))].into())
                })
                .with_routing(Routing::default().web(|| {
                    Route::get("/oauth-test", || async {
                        let a = Ai::text_provider(Some("a")).unwrap();
                        let b = Ai::text_provider(Some("b")).unwrap();
                        let a = a.ark_video_gateway().unwrap();
                        let b = b.ark_video_gateway().unwrap();
                        let namespace = a.ark_video_scope().unwrap();
                        assert_ne!(namespace, b.ark_video_scope().unwrap());
                        for provider in [a, a, b] {
                            assert!(provider.get_ark_video("cgt-fixture").await.unwrap().successful());
                        }
                        tokio::time::sleep(Duration::from_millis(1100)).await;
                        assert_eq!(a.get_ark_video("cgt-fixture").await.unwrap().status(), StatusCode::UNAUTHORIZED);
                        assert!(a.get_ark_video("cgt-fixture").await.is_err());
                        assert_eq!(a.ark_video_scope().unwrap(), namespace);
                        Response::json(StatusCode::OK, json!({"namespace":namespace}))
                    })?;
                    Route::get("/oauth-restarted", || async {
                        let provider = Ai::text_provider(Some("a")).unwrap();
                        let provider = provider.ark_video_gateway().unwrap();
                        assert!(provider.get_ark_video("cgt-fixture").await.unwrap().successful());
                        Response::json(StatusCode::OK, json!({"namespace":provider.ark_video_scope().unwrap()}))
                    })?;
                    Ok(())
                }))
        })?;
        std::fs::write(
            app.root().join(".env.testing"),
            format!(
                "UPSTREAM_URL=http://{address}/api/v3\nTOKEN_URL=http://{address}/oauth/token\nOAUTH_SECRET_A=a1\nOAUTH_SECRET_B=b1\n"
            ),
        )?;
        Ok(app)
    };
    let first = app()?.get("/oauth-test").await?;
    first.assert_ok();
    let restarted = app()?.get("/oauth-restarted").await?;
    restarted.assert_ok();
    assert_eq!(first.json::<Value>()?, restarted.json::<Value>()?);
    upstream.await??;
    Ok(())
}
