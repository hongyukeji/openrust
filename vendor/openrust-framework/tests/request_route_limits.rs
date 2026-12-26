use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{Router as TransportRouter, extract::State};
use openrust::{
    contracts::{
        http::{Kernel as _, Middleware},
        session::Session as _,
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{
        Body, BorrowedNext, HttpError, HttpFuture, Layer, MiddlewareGroup, Request, Response,
        StatusCode, layer,
        middleware::{LimitBody, LimitUploads},
    },
    routing::{Action, Resource, Router, RoutingError},
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct ReadInMiddleware(Arc<AtomicUsize>);

#[derive(Clone)]
struct InspectLayer;

#[derive(Clone)]
struct InspectService<S>(S);

impl<S> tower::Layer<S> for InspectLayer {
    type Service = InspectService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        InspectService(inner)
    }
}

impl<S> tower::Service<::http::Request<Body>> for InspectService<S>
where
    S: tower::Service<
            ::http::Request<Body>,
            Response = ::http::Response<Body>,
            Error = std::convert::Infallible,
        >,
    S::Future: Send + 'static,
{
    type Response = ::http::Response<Body>;
    type Error = std::convert::Infallible;
    type Future = HttpFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(
        &mut self,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, mut request: ::http::Request<Body>) -> Self::Future {
        if request.headers().contains_key("x-short-circuit") {
            return Box::pin(async {
                let mut response = ::http::Response::new(Body::from("stopped by layer"));
                *response.status_mut() = StatusCode::FORBIDDEN;
                Ok(response)
            });
        }
        if request.headers().contains_key("x-rewrite") {
            request.headers_mut().insert("content-length", 3.into());
            *request.body_mut() = Body::from("new");
        }
        request
            .headers_mut()
            .insert("x-tower-in", "visible".parse().unwrap());
        let inner = self.0.call(request);
        Box::pin(async move {
            let mut response = inner.await?;
            response
                .headers_mut()
                .insert("x-tower-out", "visible".parse().unwrap());
            Ok(response)
        })
    }
}

fn layered_item(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = request.route("item").unwrap().to_owned();
        let trace = request.try_header("x-tower-in")?.map(str::to_owned);
        let payload = request.body_bytes().await?;
        Response::json(
            StatusCode::OK,
            json!([key, trace, String::from_utf8_lossy(&payload)]),
        )
    })
}

#[tokio::test]
async fn tower_layer_forwards_resources_and_can_be_excluded_by_type() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|route: &mut Router| {
            route.middleware(layer(InspectLayer)).try_group(|route| {
                route
                    .resource(
                        "items",
                        Resource::new().update(layered_item).show(layered_item),
                    )
                    .middleware_for(Action::Update, LimitBody::bytes(8))
                    .without_middleware_for::<Layer<InspectLayer>>(Action::Show)
                    .register()?;
                route
                    .get("/excluded/{item}", layered_item)
                    .without_middleware_type::<InspectLayer>();
                Ok(())
            })
        }))
    })
    .unwrap();

    for (method, path, header, status, json) in [
        (
            "PUT",
            "/items/42",
            "x-rewrite",
            200,
            Some(json!(["42", "visible", "new"])),
        ),
        ("PUT", "/items/42", "x-short-circuit", 403, None),
        (
            "GET",
            "/items/42",
            "x-other",
            200,
            Some(json!(["42", null, "old"])),
        ),
        (
            "GET",
            "/excluded/42",
            "x-other",
            200,
            Some(json!(["42", null, "old"])),
        ),
    ] {
        let response = app
            .call(
                ::http::Request::builder()
                    .method(method)
                    .uri(path)
                    .header(header, "1")
                    .header("content-type", "text/plain")
                    .body(Body::from("old"))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_status(status);
        if let Some(json) = json {
            response.assert_exact_json(json);
        }
        if header == "x-rewrite" {
            response.assert_header("x-tower-out", "visible");
        } else {
            response.assert_header_missing("x-tower-out");
        }
    }
}

#[tokio::test]
async fn global_tower_layers_wrap_routes_and_routing_errors_in_declaration_order() {
    use axum::{extract::Request as TowerRequest, middleware::Next as TowerNext};

    let trace = |label: &'static str| {
        layer(axum::middleware::from_fn(
            move |mut request: TowerRequest, next: TowerNext| async move {
                let label = ::http::HeaderValue::from_static(label);
                request.headers_mut().append("x-layer-order", label.clone());
                let mut response = next.run(request).await;
                response.headers_mut().append("x-layer-order", label);
                response
            },
        ))
    };
    let first = trace("first");
    let last = trace("last");
    let mut app =
        TestApp::create(|builder| {
            builder
                .with_middleware(move |middleware, _| {
                    middleware
                        .prepend((first, layer(InspectLayer)))
                        .append(MiddlewareGroup::new().with(("global-limit", last)))
                        .alias("global-limit", Arc::new(LimitBody::bytes(8)));
                })
                .with_route_files(Routing::default().health("/ready").routes(
                    |router: &mut Router| {
                        router.post("/items/{item}", layered_item);
                        Ok(())
                    },
                ))
        })
        .unwrap();

    for (method, path, header, status, order) in [
        ("POST", "/items/42", "x-rewrite", 200, vec!["last", "first"]),
        ("GET", "/missing", "x-other", 404, vec!["last", "first"]),
        ("POST", "/items/42", "x-short-circuit", 403, vec!["first"]),
        ("GET", "/ready", "x-short-circuit", 200, vec![]),
    ] {
        let response = app
            .call(
                ::http::Request::builder()
                    .method(method)
                    .uri(path)
                    .header(header, "1")
                    .body(Body::from("old"))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_status(status);
        assert_eq!(
            response
                .headers()
                .get_all("x-layer-order")
                .iter()
                .map(|value| value.to_str().unwrap())
                .collect::<Vec<_>>(),
            order,
        );
        if header == "x-rewrite" {
            response.assert_exact_json(json!(["42", "visible", "new"]));
        }
    }

    app.call(
        ::http::Request::post("/items/42")
            .header("content-length", "9")
            .body(Body::from("too large"))
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn unknown_global_middleware_alias_fails_http_bootstrap() {
    use openrust::foundation::BootstrapError;

    let app = TestApp::create(|builder| {
        builder.with_middleware(|middleware, _| {
            middleware.append("unknown-global");
        })
    })
    .unwrap();
    assert!(matches!(
        app.http_kernel().bootstrap().await,
        Err(BootstrapError::RoutingFailed {
            source: RoutingError::UnknownMiddleware { name },
        }) if name == "unknown-global",
    ));
}

#[derive(Clone)]
struct RetryUnavailable(bool);

impl tower::retry::Policy<::http::Request<Body>, ::http::Response<Body>, std::convert::Infallible>
    for RetryUnavailable
{
    type Future = std::future::Ready<()>;

    fn retry(
        &mut self,
        request: &mut ::http::Request<Body>,
        result: &mut Result<::http::Response<Body>, std::convert::Infallible>,
    ) -> Option<Self::Future> {
        if self.0 || result.as_ref().unwrap().status() != StatusCode::SERVICE_UNAVAILABLE {
            return None;
        }
        self.0 = true;
        let mut uri = request.uri().clone().into_parts();
        uri.path_and_query = Some(
            format!("{}?attempt=2", request.uri().path())
                .parse()
                .unwrap(),
        );
        *request.uri_mut() = ::http::Uri::from_parts(uri).unwrap();
        Some(std::future::ready(()))
    }

    fn clone_request(&mut self, request: &::http::Request<Body>) -> Option<::http::Request<Body>> {
        let mut replay = ::http::Request::new(Body::from("replayed"));
        *replay.method_mut() = request.method().clone();
        *replay.uri_mut() = request.uri().clone();
        *replay.version_mut() = request.version();
        *replay.headers_mut() = request.headers().clone();
        replay.headers_mut().insert("content-length", 8.into());
        *replay.extensions_mut() = request.extensions().clone();
        Some(replay)
    }
}

fn retry_probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request.body_bytes().await?;
        let mut visits = None;
        if let Ok(session) = request.session_mut() {
            visits = Some(session.get("attempts").and_then(Value::as_u64).unwrap_or(0) + 1);
            session.put("attempts", json!(visits))?;
        }
        if request.query(Some("attempt"))? == Some(json!("1")) {
            assert_eq!(body.as_ref(), b"initial");
            return Ok(Response::empty(StatusCode::SERVICE_UNAVAILABLE));
        }
        assert_eq!(body.as_ref(), b"replayed");
        Response::json(
            StatusCode::OK,
            json!([
                request.route("item"),
                request.query(Some("attempt"))?,
                visits
            ]),
        )
    })
}

#[tokio::test]
async fn tower_retry_replays_supplied_bodies_in_global_and_web_stacks() {
    use tower::retry::RetryLayer;

    for global in [false, true] {
        let mut app = TestApp::create(move |builder| {
            builder
                .with_config(|_, _| {
                    Ok([
                        (
                            "app".into(),
                            json!({"name":"Example","locale":"en","key":"a".repeat(32)}),
                        ),
                        ("session".into(), json!({"driver":"array"})),
                    ]
                    .into())
                })
                .with_middleware(move |middleware, _| {
                    if global {
                        middleware.append(layer(RetryLayer::new(RetryUnavailable(false))));
                    }
                })
                .with_route_files(Routing::default().web(move |router: &mut Router| {
                    let route = router.get("/retry/{item}", retry_probe);
                    if !global {
                        route.middleware(layer(RetryLayer::new(RetryUnavailable(false))));
                    }
                    Ok(())
                }))
        })
        .unwrap();

        let response = app
            .call(
                ::http::Request::get("/retry/42?attempt=1")
                    .body(Body::from("initial"))
                    .unwrap(),
            )
            .await
            .unwrap();
        response
            .assert_ok()
            .assert_exact_json(json!(["42", "2", if global { 1 } else { 2 }]));
        assert!(response.headers().contains_key(::http::header::SET_COOKIE));
    }
}

#[tokio::test]
async fn tower_can_cancel_one_downstream_call_and_continue_with_another() {
    use axum::{extract::Request as TowerRequest, middleware::Next as TowerNext};

    fn probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let signal = request.extension::<Arc<tokio::sync::Notify>>().unwrap();
            if request.headers().contains_key("x-live") {
                return Ok(Response::new("second call"));
            }
            signal.notify_one();
            std::future::pending().await
        })
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            let layer = axum::middleware::from_fn(
                |mut request: TowerRequest, next: TowerNext| async move {
                    let dropped = Arc::new(tokio::sync::Notify::new());
                    let mut abandoned = TowerRequest::new(Body::empty());
                    *abandoned.uri_mut() = request.uri().clone();
                    abandoned.extensions_mut().insert(dropped.clone());
                    {
                        let call = next.clone().run(abandoned);
                        tokio::pin!(call);
                        tokio::select! {
                            () = dropped.notified() => {}
                            _ = &mut call => panic!("abandoned call must still be running"),
                        }
                    }
                    request.extensions_mut().insert(dropped);
                    request.headers_mut().insert("x-live", "1".parse().unwrap());
                    next.run(request).await
                },
            );
            router
                .get("/probe", probe)
                .middleware(openrust::http::layer(layer));
            Ok(())
        }))
    })
    .unwrap();
    tokio::time::timeout(Duration::from_secs(5), app.get("/probe"))
        .await
        .unwrap()
        .unwrap()
        .assert_ok()
        .assert_content("second call");
}

#[tokio::test]
async fn parallel_tower_calls_isolate_request_context_and_cancel_the_loser() {
    parallel_tower_calls(false, false).await;
}

#[tokio::test]
async fn parallel_tower_calls_commit_only_the_selected_open_session() {
    parallel_tower_calls(true, false).await;
}

#[tokio::test]
async fn parallel_global_tower_calls_share_the_session_lock_and_commit_the_selected_session() {
    parallel_tower_calls(true, true).await;
}

async fn parallel_tower_calls(with_session: bool, global: bool) {
    use axum::{extract::Request as TowerRequest, middleware::Next as TowerNext};
    use openrust::{
        cookie::middleware::AddQueuedCookiesToResponse,
        database::DatabaseManager,
        head::{self, Head},
        support::facades::{Cookie, Url},
        testing::MakesHttpRequests,
    };
    use std::sync::atomic::AtomicBool;
    use tokio::sync::{Barrier, Notify};

    struct Branches {
        barrier: Barrier,
        cancelled: AtomicBool,
        ready_to_cancel: Notify,
    }
    struct Cancelled<'a>(&'a AtomicBool);
    impl Drop for Cancelled<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    struct CheckWinner;
    impl Middleware for CheckWinner {
        fn handle<'a>(
            &'a self,
            request: &'a mut Request,
            next: BorrowedNext<'a>,
        ) -> HttpFuture<'a, Result<Response, HttpError>> {
            Box::pin(async move {
                let check = request.path() == "/parallel";
                let response = next.run(request).await;
                if check {
                    assert_branch(request, "fast");
                    assert!(head::render()?.to_string().contains("selected-fast"));
                    if let Ok(session) = request.session() {
                        assert_eq!(session.get("branch"), Some(&json!("fast")));
                    }
                }
                Ok(response)
            })
        }
    }

    fn assert_branch(request: &Request, branch: &str) {
        assert_eq!(
            request
                .attributes()
                .get("branch")
                .unwrap()
                .downcast::<String>()
                .unwrap()
                .as_str(),
            branch,
        );
        assert!(Url::full().unwrap().ends_with(&format!("?branch={branch}")));
    }

    fn seed_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            request.session_mut()?.put("signed_in", json!(true))?;
            Ok(Response::new("seeded"))
        })
    }

    fn read_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            assert_eq!(request.session()?.get("signed_in"), Some(&json!(true)));
            assert_eq!(request.session()?.get("branch"), Some(&json!("fast")));
            Ok(Response::new("persisted"))
        })
    }

    fn probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let state = request.extension::<Arc<Branches>>().unwrap().clone();
            let query = request.query(Some("branch"))?.unwrap();
            let branch = query.as_str().unwrap();
            let cancel_request = request.headers().contains_key("x-cancel-request");
            let session_value = if cancel_request { "discarded" } else { branch };
            assert!(head::render()?.to_string().contains("Parallel route"));
            let _cancelled = (branch == "slow").then(|| Cancelled(&state.cancelled));
            state.barrier.wait().await;
            request.attributes().insert(
                "branch",
                openrust::container::ParameterValue::new(branch.to_owned()),
            );
            Cookie::queue(Cookie::make(branch, "seen", 1, &Default::default())?)?;
            head::merge(Head::new().meta("choice", format!("selected-{branch}")));
            if let Ok(session) = request.session_mut() {
                assert_eq!(session.get("signed_in"), Some(&json!(true)));
                if branch == "slow" {
                    session.invalidate().await?;
                }
                session.put("branch", json!(session_value))?;
                session.save().await?;
            }
            state.barrier.wait().await;
            assert_branch(request, branch);
            let sibling = if branch == "slow" { "fast" } else { "slow" };
            assert!(Cookie::queued(sibling, None)?.is_none());
            if let Ok(session) = request.session() {
                assert_eq!(session.get("branch"), Some(&json!(session_value)));
            }
            assert!(
                head::render()?
                    .to_string()
                    .contains(&format!("selected-{branch}"))
            );
            state.barrier.wait().await;
            if cancel_request {
                state.ready_to_cancel.notify_one();
                return std::future::pending().await;
            }
            if branch == "slow" {
                return std::future::pending().await;
            }
            Ok(Response::new("fast response"))
        })
    }

    let state = Arc::new(Branches {
        barrier: Barrier::new(2),
        cancelled: AtomicBool::default(),
        ready_to_cancel: Notify::new(),
    });
    let race = layer(axum::middleware::from_fn({
        let state = state.clone();
        move |mut fast: TowerRequest, next: TowerNext| {
            let state = state.clone();
            async move {
                if fast.uri().path() != "/parallel" {
                    return next.run(fast).await;
                }
                let mut slow = TowerRequest::new(Body::empty());
                *slow.extensions_mut() = fast.extensions().clone();
                *slow.headers_mut() = fast.headers().clone();
                *slow.uri_mut() = "http://localhost/parallel?branch=slow".parse().unwrap();
                *fast.uri_mut() = "http://localhost/parallel?branch=fast".parse().unwrap();
                slow.extensions_mut().insert(state.clone());
                fast.extensions_mut().insert(state);
                let pending = next.clone().run(slow);
                tokio::pin!(pending);
                tokio::select! {
                    biased;
                    _ = &mut pending => panic!("slow branch must still be running"),
                    response = next.run(fast) => response,
                }
            }
        }
    }));
    let route_layer = race.clone();
    let mut app = TestApp::create(move |builder| {
        let routes = move |router: &mut Router| {
            let route = router
                .get("/parallel", probe)
                .with_head(Head::new().title("Parallel route"))
                .middleware(AddQueuedCookiesToResponse);
            if global {
                route.block(30, 2);
            } else {
                route.middleware((CheckWinner, route_layer.clone()));
            }
            if with_session {
                router.get("/seed-session", seed_session);
                let check = router.get("/read-session", read_session);
                if global {
                    check.block(30, 2);
                }
            }
            Ok(())
        };
        let routing = if with_session {
            Routing::default().web(routes)
        } else {
            Routing::default().routes(routes)
        };
        builder
            .with_route_files(routing)
            .with_middleware(move |config, _| {
                if global {
                    config.append((CheckWinner, race.clone()));
                }
            })
            .with_config(|_, _| {
                let mut config = std::collections::BTreeMap::from([
                    ("app".into(), json!({"key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array"})),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                ]);
                if let Ok(database) = std::env::var("TEST_TOWER_SESSION_URL") {
                    let connection = if database == "sqlite" {
                        json!({"driver":"sqlite","database":":memory:"})
                    } else {
                        json!({"url":database})
                    };
                    config.insert(
                        "database".into(),
                        json!({"default":"fixture","connections":{"fixture":connection}}),
                    );
                    config.insert(
                        "session".into(),
                        json!({"driver":"database","table":"tower_sessions","lottery":[0,1]}),
                    );
                }
                Ok(config)
            })
    })
    .unwrap();
    let database = if std::env::var_os("TEST_TOWER_SESSION_URL").is_some() {
        app.boot().await.unwrap();
        let connection = app
            .app()
            .make::<DatabaseManager>()
            .await
            .unwrap()
            .connection(None)
            .unwrap();
        connection
            .get_schema_builder()
            .create("tower_sessions", |table| {
                table.string("id", 255).primary();
                table.big_integer("user_id").nullable();
                table.string("ip_address", 45).nullable();
                table.text("user_agent").nullable();
                table.long_text("payload");
                table.integer("last_activity");
            })
            .await
            .unwrap();
        Some(connection)
    } else {
        None
    };
    let response = if with_session {
        let seed = app.get("/seed-session").await.unwrap();
        seed.assert_ok().assert_session_has("signed_in", true);
        let response = tokio::time::timeout(
            Duration::from_secs(3),
            MakesHttpRequests::get(app.app(), "/parallel").with_cookies_from(&seed),
        )
        .await
        .expect("expected two concurrent downstream calls");
        response.assert_ok();
        MakesHttpRequests::get(app.app(), "/read-session")
            .with_cookies_from(&seed)
            .await
            .assert_ok()
            .assert_content("persisted");
        if global {
            state.cancelled.store(false, Ordering::SeqCst);
            {
                let pending = MakesHttpRequests::get(app.app(), "/parallel")
                    .with_cookies_from(&seed)
                    .header("x-cancel-request", "1")
                    .into_future();
                tokio::pin!(pending);
                tokio::time::timeout(Duration::from_secs(3), async {
                    tokio::select! {
                        () = state.ready_to_cancel.notified() => {},
                        _ = &mut pending => panic!("both global branches must still be running"),
                    }
                })
                .await
                .expect("both global branches should acquire the session before cancellation");
            }
            assert!(state.cancelled.load(Ordering::SeqCst));
            MakesHttpRequests::get(app.app(), "/read-session")
                .with_cookies_from(&seed)
                .await
                .assert_ok()
                .assert_content("persisted");
        }
        response
    } else {
        tokio::time::timeout(Duration::from_secs(3), app.get("/parallel"))
            .await
            .expect("expected two concurrent downstream calls")
            .unwrap()
    };
    response
        .assert_ok()
        .assert_content("fast response")
        .assert_cookie("fast", "seen")
        .assert_cookie_missing("slow");
    assert!(state.cancelled.load(Ordering::SeqCst));
    if with_session {
        response.assert_session_has("branch", "fast");
    }
    if let Some(database) = database {
        database
            .get_schema_builder()
            .drop_if_exists("tower_sessions")
            .await
            .unwrap();
    }
}

#[derive(Clone, Copy)]
struct Stamp(&'static str);

impl Middleware for Stamp {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await.with_header(self.0, "seen")) })
    }
}

#[tokio::test]
async fn middleware_configuration_replaces_and_removes_across_stacks() {
    use openrust::{
        http::MiddlewareConfig,
        http::middleware::{ConvertEmptyStringsToNull, TrimStrings},
    };

    fn configure(config: &mut MiddlewareConfig) {
        let mut trim = TrimStrings::except(["keep"]);
        trim.skip_when(|request| request.has_header("x-skip-trim"))
            .extend_exceptions(["extra"]);
        config
            .append((Stamp("x-old-global"), layer(InspectLayer)))
            .web(|group| {
                group.append((Stamp("x-old-web"), layer(InspectLayer)));
            })
            .api(|group| {
                group.prepend((Stamp("x-old-api"), layer(InspectLayer)));
            })
            .replace((Stamp("x-new"), layer(InspectLayer)))
            .remove::<Layer<InspectLayer>>()
            .replace(trim)
            .remove::<ConvertEmptyStringsToNull>();
        config.web(|group| {
            assert!(group.contains::<Stamp>());
            assert!(!group.contains::<InspectLayer>());
            assert!(!group.contains::<Layer<InspectLayer>>());
        });
    }

    fn query(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let keep = request.input("keep").await?;
            let trim = request.input("trim").await?;
            let blank = request.input("blank").await?;
            let extra = request.input("extra").await?;
            Response::json(StatusCode::OK, json!([keep, trim, blank, extra]))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_middleware(move |middleware, _| configure(middleware))
            .with_route_files(
                Routing::default()
                    .routes(|route: &mut Router| {
                        route.get("/plain", query);
                        Ok(())
                    })
                    .web(|route: &mut Router| {
                        route.get("/web", query);
                        Ok(())
                    })
                    .api(|route: &mut Router| {
                        route.get("/sample", query);
                        fn query_only(
                            request: &mut Request,
                        ) -> HttpFuture<'_, Result<Response, HttpError>> {
                            Box::pin(
                                async move { Response::json(StatusCode::OK, request.query(None)?) },
                            )
                        }
                        route.put("/query-only", query_only);
                        Ok(())
                    }),
            )
    })
    .unwrap();
    let listed = app.artisan(["route:list", "--json", "-vv"]).await;
    listed.assert_successful();
    let rows: Vec<Value> = serde_json::from_str(&listed.stdout).unwrap();
    for uri in ["web", "api/sample"] {
        let row = rows.iter().find(|row| row["uri"] == uri).unwrap();
        let middleware = row["middleware"].as_array().unwrap();
        assert!(
            middleware
                .iter()
                .any(|name| name == std::any::type_name::<Stamp>())
        );
        assert!(
            !middleware
                .iter()
                .any(|name| name == std::any::type_name::<InspectLayer>())
        );
    }
    for skip in [false, true] {
        let mut request = http::Request::put("/api/query-only?trim=+query+")
            .header("content-type", "application/json");
        if skip {
            request = request.header("x-skip-trim", "yes");
        }
        let unread = Body::from_stream(futures_util::stream::poll_fn(
            |_| -> std::task::Poll<Option<Result<axum::body::Bytes, std::io::Error>>> {
                panic!("仅读取查询参数时不应读取正文")
            },
        ));
        app.call(request.body(unread).unwrap())
            .await
            .unwrap()
            .assert_ok()
            .assert_exact_json(json!({"trim":if skip {" query "} else {"query"}}));
    }
    for path in ["/plain", "/web", "/api/sample"] {
        app.get(&format!(
            "{path}?keep=+keep+&trim=+trim+&blank=&extra=+extra+"
        ))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([" keep ", "trim", "", " extra "]))
        .assert_header("x-new", "seen")
        .assert_header_missing("x-old-global")
        .assert_header_missing("x-old-web")
        .assert_header_missing("x-old-api")
        .assert_header_missing("x-tower-out");
    }
}

#[derive(Clone)]
struct RecordOrder<const ID: usize>(&'static str, Arc<Mutex<Vec<&'static str>>>);

impl<const ID: usize> Middleware for RecordOrder<ID> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        self.1.lock().unwrap().push(self.0);
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

#[tokio::test]
async fn global_middleware_positions_compose_with_typed_replacement() {
    use openrust::http::middleware::{ConvertEmptyStringsToNull, TrimStrings};

    let order = Arc::new(Mutex::new(Vec::new()));
    let recorded = order.clone();
    let mut app = TestApp::create(move |builder| {
        builder
            .with_middleware(move |middleware, _| {
                middleware
                    .insert_before::<ConvertEmptyStringsToNull>("discarded")
                    .replace_global::<ConvertEmptyStringsToNull>((
                        RecordOrder::<1>("replacement-a", recorded.clone()),
                        "replacement-b",
                    ))
                    .insert_before::<ConvertEmptyStringsToNull>(RecordOrder::<2>(
                        "before-empty",
                        recorded.clone(),
                    ))
                    .insert_after::<ConvertEmptyStringsToNull>(RecordOrder::<3>(
                        "after-empty-first",
                        recorded.clone(),
                    ))
                    .insert_after::<ConvertEmptyStringsToNull>(RecordOrder::<4>(
                        "after-empty-second",
                        recorded.clone(),
                    ))
                    .insert_before::<TrimStrings>(RecordOrder::<5>(
                        "before-trim-first",
                        recorded.clone(),
                    ))
                    .insert_before::<TrimStrings>(RecordOrder::<6>(
                        "before-trim-second",
                        recorded.clone(),
                    ))
                    .insert_after::<TrimStrings>(RecordOrder::<7>("after-trim", recorded.clone()))
                    .insert_after::<Stamp>("absent")
                    .alias(
                        "replacement-b",
                        Arc::new(RecordOrder::<8>("replacement-b", recorded.clone())),
                    );
            })
            .with_route_files(Routing::default().routes(|routes: &mut Router| {
                fn query(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
                    Box::pin(async move { Response::json(StatusCode::OK, request.query(None)?) })
                }
                routes.get("/positioned", query);
                Ok(())
            }))
    })
    .unwrap();

    app.get("/positioned?blank=&trim=+value+")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"blank": "", "trim": "value"}));
    let expected = [
        "before-trim-second",
        "before-trim-first",
        "after-trim",
        "before-empty",
        "replacement-a",
        "replacement-b",
        "after-empty-first",
        "after-empty-second",
    ];
    assert_eq!(std::mem::take(&mut *order.lock().unwrap()), expected);

    app.get("/missing")
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND);
    assert_eq!(*order.lock().unwrap(), expected);
}

#[tokio::test]
async fn middleware_group_replacement_keeps_first_slot_and_matches_both_layer_types() {
    let mut group = MiddlewareGroup::new().with((
        Stamp("x-old-first"),
        LimitBody::bytes(8),
        layer(InspectLayer),
        Stamp("x-old-last"),
    ));
    assert!(group.contains::<InspectLayer>());
    assert!(group.contains::<Layer<InspectLayer>>());
    group.remove::<InspectLayer>();
    assert!(!group.contains::<Layer<InspectLayer>>());
    group.replace((Stamp("x-new"), layer(InspectLayer)));
    assert_eq!(
        group.names().collect::<Vec<_>>(),
        [
            std::any::type_name::<Stamp>(),
            std::any::type_name::<InspectLayer>(),
            std::any::type_name::<LimitBody>(),
        ],
    );

    let mut app = TestApp::create(move |builder| {
        builder.with_route_files(Routing::default().routes(move |route: &mut Router| {
            route.get("/probe", || "ok").middleware(group.clone());
            Ok(())
        }))
    })
    .unwrap();
    app.get("/probe")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-new", "seen")
        .assert_header("x-tower-out", "visible")
        .assert_header_missing("x-old-first")
        .assert_header_missing("x-old-last");
}

fn layered_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let visits = request
            .session()?
            .get("visits")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        request.session_mut()?.put("visits", json!(visits))?;
        Ok(Response::json(StatusCode::OK, visits)?
            .with_cookie(openrust::cookie::Cookie::new("layer-value", "kept")))
    })
}

#[tokio::test]
async fn tower_layer_preserves_web_session_and_response_cookie() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"a".repeat(32)}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"layer-session","lottery":[0,100]}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|route: &mut Router| {
                route
                    .get("/layer-session", layered_session)
                    .middleware((layer(InspectLayer), layer(InspectLayer)));
                Ok(())
            }))
    })
    .unwrap();

    let response = app.get("/layer-session").await.unwrap();
    response
        .assert_exact_json(1)
        .assert_encrypted_cookie("layer-value", Some("kept"))
        .assert_session_has("visits", json!(1));
    let cookie = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("layer-session="))
        .unwrap();
    let cookie = cookie.split_once(';').unwrap().0;
    app.call(
        ::http::Request::get("/layer-session")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_exact_json(2);
}

struct BodyTrace(&'static str);

impl Middleware for BodyTrace {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let mut response = next.run(request).await;
            response
                .parts_mut()
                .headers
                .append("x-trace", self.0.parse().unwrap());
            Ok(response)
        })
    }
}

#[tokio::test]
async fn resource_middlewares_compose_with_group_edits_and_action_limits() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|route: &mut Router| {
            let mut common =
                MiddlewareGroup::new().with((BodyTrace("unused"), LimitBody::bytes(4)));
            common.remove::<BodyTrace>();
            common.prepend((BodyTrace("first"), BodyTrace("second")));
            route
                .middleware(BodyTrace("outer"))
                .try_group(move |route| {
                    route
                        .resource(
                            "items",
                            Resource::new().store(body_size).update(raw_body_size),
                        )
                        .middleware(common)
                        .middleware_for(Action::Update, (LimitBody::bytes(8), BodyTrace("action")))
                        .register()?;
                    route
                        .resource("open", Resource::new().store(body_size))
                        .middleware((LimitBody::bytes(4), BodyTrace("unused")))
                        .without_middleware_for::<LimitBody>(Action::Store)
                        .without_middleware::<BodyTrace>();
                    Ok(())
                })?;
            Ok(())
        }))
    })
    .unwrap();

    for (method, path, bytes, status) in [
        ("POST", "/items", "12345", 413),
        ("POST", "/items", "1234", 200),
        ("PUT", "/items/1", "123456789", 413),
        ("PUT", "/items/1", "12345678", 200),
        ("POST", "/open", "12345", 200),
    ] {
        let request = ::http::Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "text/plain")
            .header("content-length", bytes.len())
            .body(openrust::http::Body::from(bytes))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        let headers: Vec<_> = response
            .headers()
            .get_all("x-trace")
            .iter()
            .map(|header| header.to_str().unwrap())
            .collect();
        match (method, path, status) {
            ("POST", "/items", 200) => assert_eq!(headers, ["second", "first", "outer"]),
            ("PUT", _, 200) => assert_eq!(headers, ["action", "second", "first", "outer"]),
            _ => assert!(headers.is_empty()),
        }
    }
}

impl Middleware for ReadInMiddleware {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::Relaxed);
            request.body_bytes().await?;
            Ok(next.run(request).await)
        })
    }
}

fn body_size(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let bytes = request.body_bytes().await?;
        Response::json(StatusCode::OK, bytes.len())
    })
}

fn raw_body_size(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let limit = request.take_body();
        let bytes = axum::body::to_bytes(limit, usize::MAX)
            .await
            .map_err(|error| {
                if std::iter::successors(Some(&error as &dyn std::error::Error), |source| {
                    source.source()
                })
                .take(8)
                .any(|source| source.is::<http_body_util::LengthLimitError>())
                {
                    HttpError::PayloadTooLarge
                } else {
                    HttpError::InvalidRequest
                }
            })?;
        Response::json(StatusCode::OK, bytes.len())
    })
}

async fn method(request: Request) -> String {
    request.method().as_str().to_owned()
}

async fn files(mut request: Request) -> Result<openrust::http::Json<bool>, HttpError> {
    Ok(openrust::http::Json(request.has_file("file").await?))
}

async fn raw_after_upload(mut request: Request) -> Result<String, HttpError> {
    assert!(request.has_file("file").await?);
    Ok(request.body_bytes().await?.len().to_string())
}

async fn json_size(axum::Json(value): axum::Json<Value>) -> String {
    value["text"].as_str().unwrap().len().to_string()
}

async fn json_document(openrust::http::Json(value): openrust::http::Json<Value>) -> &'static str {
    assert!(value.is_object());
    "accepted"
}

async fn normalized_json_document(
    openrust::http::Json(value): openrust::http::Json<Value>,
) -> String {
    let rows = value
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(rows.first(), Some(&json!("trimmed")));
    assert!(rows.iter().skip(1).all(Value::is_null));
    rows.len().to_string()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body) = kernel
        .handle(&mut Request::from_http(incoming))
        .await
        .into_parts();
    axum::response::Response::from_parts(parts, body)
}

async fn send(
    address: SocketAddr,
    uri: &str,
    media: &str,
    headers: &str,
    body: &[u8],
    status: u16,
) -> String {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "POST {uri} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\nContent-Type: {media}\r\n{headers}\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    if !body.is_empty() {
        stream.write_all(body).await.unwrap();
    }
    let mut response = String::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        head.starts_with(&format!("HTTP/1.1 {status} ")),
        "{uri}: expected {status}, got {head} {body}"
    );
    body.to_owned()
}

async fn declared(
    address: SocketAddr,
    uri: &str,
    media: &str,
    bytes: &[u8],
    status: u16,
) -> String {
    send(
        address,
        uri,
        media,
        &format!("Content-Length: {}\r\n", bytes.len()),
        bytes,
        status,
    )
    .await
}

async fn fragmented(address: SocketAddr, uri: &str, media: &str, form: &str) -> String {
    let mut chunked = Vec::new();
    for bytes in form.as_bytes().chunks(3) {
        chunked.extend_from_slice(format!("{:x}\r\n", bytes.len()).as_bytes());
        chunked.extend_from_slice(bytes);
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    send(
        address,
        uri,
        media,
        "Transfer-Encoding: chunked\r\n",
        &chunked,
        200,
    )
    .await
}

#[tokio::test]
async fn real_http_enforces_route_byte_limits_before_middleware_and_when_reading() {
    let observed = Arc::new(AtomicUsize::new(0));
    let reader = observed.clone();
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
        .with_middleware(move |middleware, _| {
            middleware.append(Arc::new(LimitBody::bytes(5)));
            middleware.append(Arc::new(LimitUploads::bytes(600)));
            middleware.group(
                "measure",
                [LimitBody::bytes(3).into(), ReadInMiddleware(reader).into()],
            );
        })
        .with_route_files(Routing::default().api(
            |router: &mut Router| -> Result<(), RoutingError> {
                router.post("/small", || "done").middleware("measure");
                router
                    .post("/raised", body_size)
                    .middleware("measure")
                    .middleware(LimitBody::bytes(20));
                router.post("/read", body_size);
                router.post("/raw", raw_body_size);
                router
                    .r#match(
                        &[openrust::http::Method::POST, openrust::http::Method::PATCH],
                        "/method",
                        method,
                    )?
                    .middleware(LimitBody::bytes(80));
                router
                    .post("/unlimited", body_size)
                    .middleware(LimitBody::none());
                router
                    .post("/file", files)
                    .middleware((LimitBody::bytes(16), layer(InspectLayer)));
                router
                    .post("/file-raw", raw_after_upload)
                    .middleware(LimitBody::bytes(32));
                router
                    .post("/file-headers", files)
                    .middleware(LimitBody::bytes(128))
                    .middleware(LimitUploads::megabytes(1));
                router
                    .post("/small-file", files)
                    .middleware(LimitBody::bytes(16))
                    .middleware(LimitUploads::bytes(150));
                router
                    .post("/axum", json_size)
                    .middleware(LimitBody::megabytes(3));
                router
                    .post("/json-budget", json_document)
                    .middleware(LimitBody::bytes(512));
                router
                    .post("/json-budget-open", json_document)
                    .middleware(LimitBody::none());
                router
                    .post("/normalize-raised", normalized_json_document)
                    .middleware(LimitBody::megabytes(3));
                router
                    .post("/normalize-open", normalized_json_document)
                    .middleware(LimitBody::none());
                Ok(())
            },
        ))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = TransportRouter::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            service.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let plain = "text/plain";
    send(
        address,
        "/api/small",
        plain,
        "Content-Length: 4\r\nExpect: 100-continue\r\n",
        b"",
        413,
    )
    .await;
    assert_eq!(observed.load(Ordering::Relaxed), 0);
    let form = b"value=test";
    assert_eq!(
        declared(
            address,
            "/api/raised",
            "application/x-www-form-urlencoded",
            form,
            200
        )
        .await,
        "10"
    );
    assert_eq!(observed.load(Ordering::Relaxed), 1);
    send(
        address,
        "/api/read",
        plain,
        "Transfer-Encoding: chunked\r\n",
        b"3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n",
        413,
    )
    .await;
    assert_eq!(
        declared(address, "/api/unlimited", plain, b"0123456789", 200).await,
        "10"
    );

    for (second, status) in [("aa", 200), ("aaa", 413)] {
        let multipart = format!(
            "--field\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\naa\r\n--field\r\nContent-Disposition: form-data; name=\"b\"\r\n\r\n{second}\r\n--field\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample\"\r\n\r\nfile bytes are independent\r\n--field--\r\n"
        );
        let media = "multipart/form-data; boundary=field";
        let body = declared(address, "/api/file", media, multipart.as_bytes(), status).await;
        if status == 200 {
            assert_eq!(body, "true");
            assert_eq!(
                fragmented(address, "/api/file", media, &multipart).await,
                "true"
            );
            declared(address, "/api/small-file", media, multipart.as_bytes(), 413).await;
        }
    }

    send(
        address,
        "/api/raw",
        plain,
        "Transfer-Encoding: chunked\r\n",
        b"3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n",
        413,
    )
    .await;
    let method = "--method\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\nPATCH\r\n";
    let file = "--method\r\nContent-Disposition: form-data; name=\"file\"; filename=\"file.txt\"\r\n\r\ncontents\r\n";
    let media = "multipart/form-data; boundary=method";
    for (parts, expected) in [([method, file], "PATCH"), ([file, method], "POST")] {
        let body = format!("{}{}--method--\r\n", parts[0], parts[1]);
        assert_eq!(
            declared(address, "/api/method", media, body.as_bytes(), 200).await,
            expected
        );
    }
    let form = format!("{method}{file}--method--\r\n");
    assert_eq!(
        fragmented(address, "/api/method", media, &form).await,
        "PATCH"
    );
    let upload = format!("{file}--method--\r\n");
    declared(address, "/api/file-raw", media, upload.as_bytes(), 413).await;
    declared(address, "/api/raw", media, upload.as_bytes(), 413).await;
    declared(address, "/api/file-headers", media, upload.as_bytes(), 200).await;
    let long_header = format!(
        "--method\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.txt\"\r\nX-Fixture: {}\r\n\r\ncontents\r\n--method--\r\n",
        "x".repeat(16 * 1024)
    );
    declared(
        address,
        "/api/file-headers",
        media,
        long_header.as_bytes(),
        413,
    )
    .await;

    let text_len = 2 * 1024 * 1024;
    let large = serde_json::to_vec(&json!({"text": "a".repeat(text_len)})).unwrap();
    assert_eq!(
        declared(address, "/api/axum", "application/json", &large, 200).await,
        text_len.to_string()
    );

    for (item, count, status) in [
        (json!({"":0}), 10, 413),
        (json!([0]), 40, 413),
        (json!({}), 40, 200),
        (json!([]), 40, 200),
    ] {
        let body = serde_json::to_vec(&json!({"data":vec![item; count]})).unwrap();
        assert!(body.len() < 512);
        declared(
            address,
            "/api/json-budget",
            "application/json",
            &body,
            status,
        )
        .await;
    }
    let mut tree = json!({"title": "Home"});
    for _ in 0..31 {
        tree = json!({"children": [tree]});
    }
    let document = serde_json::to_vec(&tree).unwrap();
    assert!(document.len() < 512);
    declared(
        address,
        "/api/json-budget",
        "application/json",
        &document,
        413,
    )
    .await;
    assert_eq!(
        declared(
            address,
            "/api/json-budget-open",
            "application/json",
            &document,
            200
        )
        .await,
        "accepted"
    );
    let row_count = 2_200;
    let mut rows = vec![" "; row_count];
    rows[0] = "  trimmed  ";
    let wide_document = serde_json::to_vec(&json!({("k".repeat(10_000)): rows})).unwrap();
    for route in ["/api/normalize-raised", "/api/normalize-open"] {
        let response = declared(address, route, "application/json", &wide_document, 200).await;
        assert_eq!(response, row_count.to_string());
    }
    assert_eq!(
        declared(
            address,
            "/api/json-budget",
            "application/json",
            br#"{"title":"Home"}"#,
            200
        )
        .await,
        "accepted"
    );

    server.abort();
}
