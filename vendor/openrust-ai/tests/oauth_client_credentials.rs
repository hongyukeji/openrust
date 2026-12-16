use std::{error::Error, time::Duration};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    support::facades::{App, Route},
    testing::TestApp,
};
use openrust_ai::{Ai, AiError};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestError = Box<dyn Error + Send + Sync>;
type OldRequest = tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>;

#[derive(Clone, Copy)]
enum RefreshFailure {
    InvalidClient,
    InvalidGrant,
    Unavailable,
}

#[tokio::test]
async fn oauth_credentials_are_cached_and_isolated_per_connection() -> Result<(), TestError> {
    exercise_oauth(false, RefreshFailure::InvalidClient, false).await
}

#[tokio::test]
async fn oauth_refresh_rotation_survives_application_restart() -> Result<(), TestError> {
    exercise_oauth(true, RefreshFailure::InvalidClient, false).await
}

#[tokio::test]
async fn oauth_rejected_refresh_is_not_retried_after_restart() -> Result<(), TestError> {
    exercise_oauth(true, RefreshFailure::InvalidGrant, false).await
}

#[tokio::test]
async fn oauth_uncertain_refresh_is_not_retried_after_restart() -> Result<(), TestError> {
    exercise_oauth(true, RefreshFailure::Unavailable, false).await
}

#[tokio::test]
async fn oauth_revocation_uses_rotated_token_and_is_idempotent() -> Result<(), TestError> {
    exercise_oauth(true, RefreshFailure::InvalidClient, true).await
}

async fn exercise_oauth(
    refresh: bool,
    refresh_failure: RefreshFailure,
    revoke: bool,
) -> Result<(), TestError> {
    let refresh_blocked = !matches!(refresh_failure, RefreshFailure::InvalidClient);
    let state = TestApp::create(|builder| builder)?;
    let state_directory = state.root().join("oauth-state");
    std::fs::create_dir(&state_directory)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let (old_request_arrived, wait_for_old_request) = tokio::sync::oneshot::channel();
    let (restart_verified, wait_for_restart) = tokio::sync::oneshot::channel();
    let wait_for_old_request =
        std::sync::Arc::new(tokio::sync::Mutex::new(Some(wait_for_old_request)));
    let upstream = tokio::spawn(async move {
        let mint = |token, ttl, next| {
            let mut response = json!({"access_token":token,"token_type":"Bearer","expires_in":ttl});
            if refresh {
                response["refresh_token"] = json!(next);
            }
            response
        };
        let token_path = "POST /oauth/token HTTP/1.1";
        let revoke_path = "POST /oauth/revoke HTTP/1.1";
        let resource_path = "GET /api/v3/contents/generations/tasks/cgt-fixture HTTP/1.1";
        let refresh_inputs = [
            "initial-a",
            "initial-b",
            "rotated-a1",
            "rotated-a2",
            "rotated-a2",
        ];
        let mut token_requests = 0;
        let mut delayed_response = None;
        let mut old_request_arrived = Some(old_request_arrived);
        for (index, (path, authorization, status, json)) in [
            (
                token_path,
                "Basic YTphMQ==",
                200,
                mint("token-a", 1, "rotated-a1"),
            ),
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
            (
                token_path,
                "Basic YjpiMQ==",
                200,
                mint("token-b", 60, "rotated-b1"),
            ),
            (
                resource_path,
                "Bearer token-b",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (
                token_path,
                "Basic YTphMQ==",
                200,
                mint("token-renewed", 60, "rotated-a2"),
            ),
            (
                resource_path,
                "Bearer token-renewed",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (resource_path, "Bearer token-renewed", 401, json!({})),
            {
                let (status, body) = match refresh_failure {
                    RefreshFailure::InvalidClient => (401, json!({"error":"invalid_client"})),
                    RefreshFailure::InvalidGrant => (400, json!({"error":"invalid_grant"})),
                    RefreshFailure::Unavailable => (503, json!({})),
                };
                (token_path, "Basic YTphMQ==", status, body)
            },
            (
                token_path,
                "Basic YTphMQ==",
                200,
                mint("token-restarted", 60, "rotated-a3"),
            ),
            (
                resource_path,
                "Bearer token-restarted",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (revoke_path, "Basic YTphMQ==", 503, json!({})),
            (
                resource_path,
                "Bearer token-restarted",
                200,
                json!({"id":"cgt-fixture"}),
            ),
            (revoke_path, "Basic YTphMQ==", 200, json!({})),
        ]
        .into_iter()
        .take(if refresh_blocked {
            9
        } else if revoke {
            14
        } else {
            11
        })
        .enumerate()
        {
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
                if refresh {
                    assert_eq!(form["grant_type"], "refresh_token");
                    assert_eq!(form["refresh_token"], refresh_inputs[token_requests]);
                } else {
                    assert_eq!(form["grant_type"], "client_credentials");
                }
                token_requests += 1;
                assert_eq!(form["scope"], "video:read");
            } else if path == revoke_path {
                let form: std::collections::BTreeMap<_, _> =
                    url::form_urlencoded::parse(&body).into_owned().collect();
                assert_eq!(form["token"], "rotated-a3");
                assert_eq!(form["token_type_hint"], "refresh_token");
                assert_eq!(form.len(), 2);
            }
            if index == 1 {
                delayed_response = Some(socket.into_inner());
                old_request_arrived.take().unwrap().send(()).unwrap();
                continue;
            }
            let body = json.to_string();
            let wire = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.get_mut().write_all(wire.as_bytes()).await?;
            if index == 6 {
                delayed_response
                    .take()
                    .unwrap()
                    .write_all(
                        b"HTTP/1.1 401 Fixture\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await?;
            }
        }
        tokio::select! {
            _ = wait_for_restart => {}
            request = listener.accept() => {
                let _ = request?;
                panic!("OAuth 夹具收到预期序列以外的请求");
            }
        }
        Ok::<_, TestError>(())
    });
    let directory = state_directory
        .to_str()
        .unwrap()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/");
    let config = format!(
        "UPSTREAM_URL=http://{address}/api/v3\nTOKEN_URL=http://{address}/oauth/token\nREVOKE_URL=http://{address}/oauth/revoke\nOAUTH_SECRET_A=a1\nOAUTH_SECRET_B=b1\nOAUTH_REFRESH={refresh}\nOAUTH_INITIAL_A=initial-a\nOAUTH_INITIAL_B=initial-b\nOAUTH_STATE_DIRECTORY='{directory}'\n"
    );
    let config_path = state.root().join("fixture.env");
    std::fs::write(&config_path, &config)?;
    let mut app = oauth_app(&config, wait_for_old_request)?;
    let first = app.get("/oauth-test").await?;
    first.assert_ok();
    let namespace = first.try_json::<Value>()?["namespace"]
        .as_str()
        .unwrap()
        .to_owned();
    drop(app);
    let phases: &[&str] = if revoke {
        &["/oauth-revoke", "/oauth-revoked"]
    } else if refresh_blocked {
        &["/oauth-revoked"]
    } else {
        &["/oauth-restarted"]
    };
    for &phase in phases {
        let exe = std::env::current_exe()?;
        let config = config_path.clone();
        let namespace = namespace.clone();
        let output = tokio::task::spawn_blocking(move || {
            std::process::Command::new(exe)
                .args(["--ignored", "--exact", "oauth_process_fixture"])
                .env("AI_OAUTH_FIXTURE_CONFIG", config)
                .env("AI_OAUTH_FIXTURE_PHASE", phase)
                .env("AI_OAUTH_FIXTURE_NAMESPACE", namespace)
                .output()
        })
        .await??;
        assert!(
            output.status.success(),
            "{phase}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
    restart_verified.send(()).expect("OAuth 上游仍在监听");
    if refresh {
        let files = std::fs::read_dir(&state_directory)?.collect::<Result<Vec<_>, _>>()?;
        assert_eq!(
            files
                .iter()
                .filter(|file| file
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "oauth"))
                .count(),
            2
        );
        for file in files {
            let contents = std::fs::read_to_string(file.path())?;
            assert!(!contents.contains("rotated-"));
            assert!(!contents.contains("initial-"));
        }
    }
    upstream.await??;
    Ok(())
}

#[tokio::test]
#[ignore = "由 OAuth 跨进程验收启动"]
async fn oauth_process_fixture() -> Result<(), TestError> {
    let config = std::fs::read_to_string(std::env::var_os("AI_OAUTH_FIXTURE_CONFIG").unwrap())?;
    let phase = std::env::var("AI_OAUTH_FIXTURE_PHASE")?;
    let namespace = std::env::var("AI_OAUTH_FIXTURE_NAMESPACE")?;
    let mut app = oauth_app(&config, std::sync::Arc::new(OldRequest::new(None)))?;
    let response = app.get(&phase).await?;
    response.assert_ok();
    assert_eq!(
        response.try_json::<Value>()?,
        json!({"namespace":namespace})
    );
    Ok(())
}

fn oauth_app(
    config: &str,
    wait_for_old_request: std::sync::Arc<OldRequest>,
) -> Result<TestApp, TestError> {
    let app = TestApp::create(move |builder| {
        builder.with_providers(openrust_ai::package_providers())
            .with_singletons::<OldRequest, _>(move |_| Ok(wait_for_old_request.clone()))
            .with_config(|root, env| {
                let url = env.get_utf8("UPSTREAM_URL")?;
                let token_url = env.get_utf8("TOKEN_URL")?;
                let mode = env.get("OAUTH_REFRESH") == Some("true");
                let configured_directory = env.get_utf8("OAUTH_STATE_DIRECTORY")?;
                let connection = |client_id, client_secret_env, initial_token_env| {
                    let mut settings = json!({
                        "token_url":token_url,
                        "client_id":client_id,"client_secret_env":client_secret_env,"scope":"video:read"
                    });
                    if !mode {
                        settings["cache_store"] = "access".into();
                    }
                    if mode {
                        settings["refresh"] = json!({"initial_token_env":initial_token_env,
                            "state_directory":configured_directory,"revoke_url":env.get_utf8("REVOKE_URL").unwrap()});
                    }
                    let mut connection = json!({
                        "driver":"openai-compatible","ark_video_tasks":true,
                        "url":url,
                    });
                    connection[if mode { "oauth_refresh_token" } else { "oauth_client_credentials" }] = settings;
                    connection
                };
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"})),
                    ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"},"access":{"driver":"file","path":root.join("access-cache")}}})),
                    ("ai".into(), json!({"providers":{
                        "a":connection("a","OAUTH_SECRET_A","OAUTH_INITIAL_A"),
                        "b":connection("b","OAUTH_SECRET_B","OAUTH_INITIAL_B")
                    }})),
                ].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/oauth-test", || async {
                    let wait_for_old_request = App::get_instance().unwrap()
                        .container().make::<OldRequest>().unwrap();
                    let a = Ai::text_provider(Some("a")).unwrap();
                    let b = Ai::text_provider(Some("b")).unwrap();
                    let a = a.ark_video_gateway().unwrap();
                    let b = b.ark_video_gateway().unwrap();
                    let namespace = a.ark_video_scope().unwrap();
                    assert_ne!(namespace, b.ark_video_scope().unwrap());
                    let (old, renewed) = tokio::join!(
                        a.get_ark_video("cgt-fixture"),
                        async {
                            let signal = wait_for_old_request.lock().await.take().unwrap();
                            signal.await.unwrap();
                            assert!(a.get_ark_video("cgt-fixture").await.unwrap().successful());
                            assert!(b.get_ark_video("cgt-fixture").await.unwrap().successful());
                            tokio::time::sleep(Duration::from_millis(1100)).await;
                            a.get_ark_video("cgt-fixture").await
                        }
                    );
                    assert_eq!(old.unwrap().status(), StatusCode::UNAUTHORIZED);
                    assert!(renewed.unwrap().successful());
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
                Route::get("/oauth-revoked", || async {
                    let provider = Ai::text_provider(Some("a")).unwrap();
                    let provider = provider.ark_video_gateway().unwrap();
                    assert!(provider.get_ark_video("cgt-fixture").await.is_err());
                    Response::json(StatusCode::OK, json!({"namespace":provider.ark_video_scope().unwrap()}))
                })?;
                Route::get("/oauth-revoke", || async {
                    let provider = Ai::text_provider(Some("a")).unwrap();
                    let video = provider.ark_video_gateway().unwrap();
                    assert!(video.get_ark_video("cgt-fixture").await.unwrap().successful());
                    assert!(matches!(
                        provider.revoke_oauth_refresh_token().await,
                        Err(AiError::ProviderStatus(503))
                    ));
                    assert!(video.get_ark_video("cgt-fixture").await.unwrap().successful());
                    provider.revoke_oauth_refresh_token().await.unwrap();
                    provider.revoke_oauth_refresh_token().await.unwrap();
                    assert!(video.get_ark_video("cgt-fixture").await.is_err());
                    Response::json(StatusCode::OK, json!({"namespace":video.ark_video_scope().unwrap()}))
                })?;
                Ok(())
            }))
    })?;
    std::fs::write(app.root().join(".env.testing"), config)?;
    Ok(app)
}
