use std::sync::Arc;

use openrust::{
    contracts::http::Middleware,
    foundation::configuration::Routing,
    http::{Body, BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    testing::TestApp,
};
use serde_json::json;

struct GroupHeader(&'static str);

impl Middleware for GroupHeader {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let response = next.run(request).await;
            Ok(response.header(
                format!("x-group-{}", self.0).parse().unwrap(),
                axum::http::HeaderValue::from_static("present"),
            ))
        })
    }
}

fn catalog(router: &mut Router) -> Result<(), RoutingError> {
    router
        .prefix("/v1/")
        .prefix("/catalog/")
        .domain("example.test")
        .middleware(Arc::new(GroupHeader("outer")))
        .try_group(|router| {
            router.try_group(|router| {
                router.get("/status", || "catalog");
                Ok(())
            })?;
            router
                .domain("internal.example.test")
                .middleware(Arc::new(GroupHeader("inner")))
                .try_group(|router| {
                    router.get("/internal", || "internal");
                    Ok(())
                })
        })?;
    router
        .middleware(Arc::new(GroupHeader("standalone")))
        .try_group(|router| {
            router.get("/middle", || "standalone");
            Ok(())
        })?;
    router.group_with(RouteGroup::new().prefix("/legacy"), |router| {
        router.get("/status", || "legacy");
        Ok(())
    })?;
    router.get("/outside", || "outside");
    Ok(())
}

#[tokio::test]
async fn chained_groups_apply_to_http_and_artisan_without_leaking() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_route_files(Routing::default().routes(catalog))
    })
    .unwrap();

    for (uri, host, body, header) in [
        (
            "/v1/catalog/status",
            "example.test",
            "catalog",
            Some("outer"),
        ),
        (
            "/v1/catalog/internal",
            "internal.example.test",
            "internal",
            Some("inner"),
        ),
        (
            "/middle",
            "unrelated.test",
            "standalone",
            Some("standalone"),
        ),
        ("/legacy/status", "unrelated.test", "legacy", None),
        ("/outside", "unrelated.test", "outside", None),
    ] {
        let request = axum::http::Request::get(format!("http://{host}{uri}"))
            .header("host", host)
            .body(Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_ok().assert_content(body);
        if body == "internal" {
            response.assert_header("x-group-outer", "present");
        }
        match header {
            Some(value) => {
                response.assert_header(&format!("x-group-{value}"), "present");
            }
            None => {
                for name in ["outer", "inner", "standalone"] {
                    response.assert_header_missing(&format!("x-group-{name}"));
                }
            }
        }
    }

    let request = axum::http::Request::get("http://example.test/v1/catalog/internal")
        .header("host", "example.test")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.call(request).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    let commands = app.artisan(["route:list", "--json"]).await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    assert!(rows.iter().any(|route| {
        route["uri"] == "v1/catalog/internal" && route["domain"] == "internal.example.test"
    }));
}

#[test]
fn failing_group_leaves_later_routes_outside_its_prefix() {
    let mut router = Router::new();
    assert!(matches!(
        router
            .prefix("/discard")
            .try_group(|router| router.try_group(|_| Err(RoutingError::MissingMethods))),
        Err(RoutingError::MissingMethods)
    ));
    router.get("/outside", || "outside");
    assert_eq!(router.get_routes()[0].uri, "outside");
}

#[tokio::test]
async fn forgery_builder_limits_same_site_and_exceptions_to_its_group() {
    use openrust::session::PreventRequestForgery;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                let guard = PreventRequestForgery::new()
                    .except(["hooks/*"])
                    .except(["callback"])
                    .origin_only()
                    .allow_same_site();
                router.middleware(Arc::new(guard)).try_group(|router| {
                    router.post("/hooks/payment", || "payment");
                    router.post("/callback", || "callback");
                    router.post("/save", || "saved");
                    Ok(())
                })?;
                let strict = PreventRequestForgery::new().origin_only();
                router.middleware(Arc::new(strict)).try_group(|router| {
                    router.post("/strict", || "strict");
                    Ok(())
                })
            }))
    })
    .unwrap();

    for (path, site, expected) in [
        ("/hooks/payment", "cross-site", StatusCode::OK),
        ("/callback", "cross-site", StatusCode::OK),
        ("/save", "same-site", StatusCode::OK),
        ("/save", "cross-site", StatusCode::FORBIDDEN),
        ("/strict", "same-site", StatusCode::FORBIDDEN),
        ("/strict", "same-origin", StatusCode::OK),
    ] {
        let request = axum::http::Request::post(path)
            .header("sec-fetch-site", site)
            .body(Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        assert_eq!(response.status(), expected, "{path} {site}");
        response.assert_header_missing("set-cookie");
    }
}

#[tokio::test]
async fn session_seed_is_read_only_from_request_extensions() {
    use openrust::session::SessionSeed;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/seed", || "ok");
                Ok(())
            }))
    })
    .unwrap();

    for seeded in [true, false] {
        let mut request = axum::http::Request::get("/seed")
            .header("x-session-seed", r#"{"cart":{"count":99}}"#)
            .body(Body::empty())
            .unwrap();
        if seeded {
            request.extensions_mut().insert(SessionSeed(
                [("cart".into(), json!({"count": 2}))].into_iter().collect(),
            ));
        }
        let response = app.call(request).await.unwrap();
        response.assert_ok();
        if seeded {
            response.assert_session_has("cart.count", 2);
        } else {
            response.assert_session_missing("cart");
        }
    }
}

struct ReplaceRedirect;

impl Middleware for ReplaceRedirect {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let response = next.run(request).await;
            assert!(
                response
                    .parts()
                    .extensions
                    .get::<openrust::session::Flash>()
                    .is_some()
            );
            Ok(Response::from("replaced"))
        })
    }
}

#[tokio::test]
async fn only_the_final_redirect_flashes_data() {
    use openrust::http::Redirect;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/keep", || Redirect::to("/done").with("status", "saved"));
                router
                    .middleware(Arc::new(ReplaceRedirect))
                    .try_group(|router| {
                        router.get("/replace", || Redirect::to("/done").with("status", "saved"));
                        Ok(())
                    })
            }))
    })
    .unwrap();

    let request = axum::http::Request::get("/keep")
        .body(Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    assert!(response.status().is_redirection());
    response.assert_session_has("status", "saved");
    let request = axum::http::Request::get("/replace")
        .body(Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    response
        .assert_ok()
        .assert_content("replaced")
        .assert_session_missing("status");
}

#[tokio::test]
async fn flash_key_lists_are_validated_before_expiring_session_data() {
    use openrust::session::SessionSeed;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                    ),
                    (
                        "session".into(),
                        json!({"driver": "array", "cookie": "flash_test"}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/flash", || "ok");
                Ok(())
            }))
    })
    .unwrap();

    for (old, new, valid) in [
        (json!(["expired"]), json!(["next"]), true),
        (json!(["expired", false]), json!([null, "next"]), false),
    ] {
        let mut first = axum::http::Request::get("/flash")
            .body(Body::empty())
            .unwrap();
        first.extensions_mut().insert(SessionSeed(
            [
                ("expired".into(), json!(1)),
                ("next".into(), json!(2)),
                ("persistent".into(), json!(3)),
                ("_flash".into(), json!({"old": old, "new": new})),
            ]
            .into_iter()
            .collect(),
        ));
        let response = app.call(first).await.unwrap();
        response.assert_ok().assert_session_has("next", 2);
        if valid {
            response.assert_session_missing("expired");
        } else {
            response.assert_session_has("expired", 1);
        }

        let cookie = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|header| header.to_str().ok()?.split(';').next())
            .find(|pair| pair.starts_with("flash_test="))
            .unwrap();
        let second = axum::http::Request::get("/flash")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap();
        let response = app.call(second).await.unwrap();
        response.assert_ok().assert_session_has("persistent", 3);
        if valid {
            response.assert_session_missing("next");
        } else {
            response
                .assert_session_has("expired", 1)
                .assert_session_has("next", 2);
        }
    }
}

struct ContextSession;

impl Middleware for ContextSession {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            use openrust::context::Context;
            use openrust::session::{Session, SessionInternals};

            let previous = request
                .with_container(async {
                    let context = Context::current().unwrap();
                    let session = Session::of(&context).unwrap();
                    session.destroy_other_sessions(json!(17));
                    let child = context.clone();
                    tokio::spawn(async move {
                        child
                            .clone()
                            .scope(async {
                                Session::of(&child)
                                    .unwrap()
                                    .try_put("retained", true)
                                    .unwrap();
                            })
                            .await;
                    })
                    .await
                    .unwrap();
                    assert_eq!(session.get::<bool>("retained"), Some(true));
                    context
                })
                .await;
            previous
                .clone()
                .scope(async {
                    assert!(Session::of(&previous).is_none());
                })
                .await;
            let mut cancelled_context = None;
            {
                let mut resolution = Box::pin(request.with_container(async {
                    let context = Context::current().unwrap();
                    assert_eq!(
                        Session::of(&context).unwrap().get::<bool>("retained"),
                        Some(true)
                    );
                    cancelled_context = Some(context);
                    std::future::pending::<()>().await;
                }));
                std::future::poll_fn(|cx| {
                    assert!(resolution.as_mut().poll(cx).is_pending());
                    std::task::Poll::Ready(())
                })
                .await;
            }
            let cancelled_context = cancelled_context.unwrap();
            cancelled_context
                .clone()
                .scope(async {
                    assert!(Session::of(&cancelled_context).is_none());
                })
                .await;
            request
                .with_container(async {
                    assert!(Session::of(&previous).is_none());
                    let session = Session::of(&Context::current().unwrap()).unwrap();
                    session.try_put("after_cancellation", true).unwrap();
                })
                .await;
            Ok(next.run(request).await)
        })
    }
}

#[tokio::test]
async fn context_session_remains_writable_after_scheduling_cleanup() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router
                    .middleware(Arc::new(ContextSession))
                    .try_group(|router| {
                        router.get("/context", || "ok");
                        Ok(())
                    })
            }))
    })
    .unwrap();
    let request = axum::http::Request::get("/context")
        .body(Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    response
        .assert_ok()
        .assert_session_has("retained", true)
        .assert_session_has("after_cancellation", true);
}

struct DisconnectSession {
    entered: Arc<tokio::sync::Notify>,
    dropped: Arc<tokio::sync::Notify>,
}

impl Middleware for DisconnectSession {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        use openrust::{contracts::session::Session as _, session::SessionInternals as _};

        Box::pin(async move {
            match request.path().trim_start_matches('/') {
                "seed" => request.session_mut()?.put("state", json!("persisted"))?,
                "disconnect" => {
                    struct NotifyOnDrop<'a>(&'a tokio::sync::Notify);
                    impl Drop for NotifyOnDrop<'_> {
                        fn drop(&mut self) {
                            self.0.notify_one();
                        }
                    }
                    let _notify = NotifyOnDrop(&self.dropped);
                    request
                        .with_container(async {
                            let context = openrust::context::Context::current().unwrap();
                            let session = openrust::session::Session::of(&context).unwrap();
                            assert_eq!(
                                session.get::<String>("state").as_deref(),
                                Some("persisted")
                            );
                            session.try_put("state", "interrupted").unwrap();
                            self.entered.notify_one();
                            std::future::pending::<()>().await;
                        })
                        .await;
                }
                "resume" => {
                    let session = request.session_mut()?;
                    assert_eq!(session.get("state"), Some(&json!("persisted")));
                    session.put("state", json!("resumed"))?;
                }
                "read" => {
                    assert_eq!(request.session()?.get("state"), Some(&json!("resumed")));
                }
                _ => unreachable!(),
            }
            Ok(next.run(request).await)
        })
    }
}

#[tokio::test]
async fn disconnected_http_request_leaves_file_session_writable() {
    verify_disconnected_http_session("file", None).await;
}

#[tokio::test]
async fn disconnected_http_request_leaves_database_session_writable() {
    verify_disconnected_http_session("database", None).await;
}

#[cfg(feature = "redis")]
#[tokio::test]
#[ignore = "需要通过 TEST_REDIS_PORT 提供独立 Redis 实例"]
async fn disconnected_http_request_leaves_redis_session_writable() {
    let port = std::env::var("TEST_REDIS_PORT").unwrap().parse().unwrap();
    verify_disconnected_http_session("redis", Some(port)).await;
}

async fn verify_disconnected_http_session(driver: &'static str, redis_port: Option<u16>) {
    use openrust::contracts::foundation::Application as _;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::time::{Duration, timeout};

    let sandbox = TestApp::create(|builder| builder).unwrap();
    let root = sandbox.app().base_path();
    if driver == "database" {
        std::fs::File::create_new(root.join("disconnect.sqlite")).unwrap();
    }
    let entered = Arc::new(tokio::sync::Notify::new());
    let dropped = Arc::new(tokio::sync::Notify::new());
    let middleware = Arc::new(DisconnectSession {
        entered: entered.clone(),
        dropped: dropped.clone(),
    });
    let mut application = openrust::Application::configure_at(root.to_owned())
        .with_env("DISCONNECT_SESSION_DRIVER", driver)
        .with_env(
            "DISCONNECT_REDIS_PORT",
            redis_port.unwrap_or_default().to_string(),
        )
        .with_config(|root, env| {
            let mut database = json!({"default":"sqlite","connections":{"sqlite":{
                "driver":"sqlite","database":root.join("disconnect.sqlite")
            }}});
            if let Some(port) = env
                .get_utf8("DISCONNECT_REDIS_PORT")?
                .and_then(|value| value.parse::<u16>().ok().filter(|port| *port != 0))
            {
                database["redis"] = json!({"default":{"host":"127.0.0.1","port":port}});
            }
            Ok([
                (
                    "app".into(),
                    json!({"env":"testing", "key":"a".repeat(32), "locale":"en"}),
                ),
                (
                    "session".into(),
                    json!({"driver":env.get_utf8("DISCONNECT_SESSION_DRIVER")?}),
                ),
                ("database".into(), database),
                (
                    "cache".into(),
                    json!({"stores":{"redis":{"driver":"redis","connection":"default"}}}),
                ),
            ]
            .into())
        })
        .with_route_files(Routing::default().web(move |router: &mut Router| {
            router.middleware(middleware.clone()).try_group(|router| {
                for path in ["/seed", "/disconnect", "/resume", "/read"] {
                    router.get(path, || "ok");
                }
                Ok(())
            })
        }))
        .create();
    if driver == "database" {
        application.boot().await.unwrap();
        let manager = application
            .make::<openrust::database::DatabaseManager>()
            .await
            .unwrap();
        manager
            .connection(None)
            .unwrap()
            .statement(
                "CREATE TABLE sessions (id VARCHAR(40) PRIMARY KEY, user_id INTEGER, ip_address VARCHAR(45), user_agent TEXT, payload TEXT NOT NULL, last_activity BIGINT NOT NULL)",
                &[],
            )
            .await
            .unwrap();
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, application.into_router())
            .await
            .unwrap();
    });
    let send = async |path: &str, cookie: &str| {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nCookie: {cookie}\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        stream
    };
    timeout(Duration::from_secs(10), async {
        let read = async |mut stream: TcpStream| {
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
            response
        };
        let response = read(send("/seed", "").await).await;
        let cookies = response
            .lines()
            .filter_map(|line| line.strip_prefix("set-cookie: "))
            .map(|value| value.split(';').next().unwrap())
            .collect::<Vec<_>>()
            .join("; ");
        assert!(!cookies.is_empty());
        let interrupted = send("/disconnect", &cookies).await;
        entered.notified().await;
        drop(interrupted);
        dropped.notified().await;
        read(send("/resume", &cookies).await).await;
        read(send("/read", &cookies).await).await;
    })
    .await
    .unwrap();
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn csrf_routes(router: &mut Router) -> Result<(), RoutingError> {
    use openrust::foundation::http::middleware::PreventRequestForgery;

    router
        .without_middleware::<PreventRequestForgery>()
        .prefix("/callbacks")
        .try_group(|router| {
            router.post("/stripe", || "stripe");
            router.prefix("/other").try_group(|router| {
                router.post("/provider", || "provider");
                Ok(())
            })
        })?;

    router
        .post("/single", || "single")
        .without_middleware_type::<PreventRequestForgery>();
    router.post("/protected", || "protected");
    Ok(())
}

#[tokio::test]
async fn middleware_type_exclusions_are_inherited_and_remain_local() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(csrf_routes))
    })
    .unwrap();

    for (uri, result) in [
        ("/callbacks/stripe", Some("stripe")),
        ("/callbacks/other/provider", Some("provider")),
        ("/single", Some("single")),
        ("/protected", None),
    ] {
        let request = axum::http::Request::post(uri).body(Body::empty()).unwrap();
        let response = app.call(request).await.unwrap();
        if let Some(body) = result {
            response.assert_ok().assert_content(body);
        } else {
            assert_eq!(response.status().as_u16(), 403);
        }
    }

    let commands = app.artisan(["route:list", "--json", "-vv"]).await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    for path in [
        "callbacks/stripe",
        "callbacks/other/provider",
        "single",
        "protected",
    ] {
        let row = rows.iter().find(|row| row["uri"] == path).unwrap();
        let middleware = row["middleware"].as_array().unwrap();
        assert_eq!(
            middleware
                .iter()
                .any(|name| name.as_str().unwrap().ends_with("::PreventRequestForgery")),
            path == "protected"
        );
        assert!(
            middleware
                .iter()
                .any(|name| name.as_str().unwrap().ends_with("::StartSession"))
        );
    }
}
