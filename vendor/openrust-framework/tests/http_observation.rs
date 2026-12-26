use openrust::{
    container::ParameterValue,
    contracts::{
        container::Container as _,
        events::{Dispatcher as _, Event, Listener},
        foundation::Application as _,
        http::Kernel as _,
    },
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::{
        Application,
        configuration::Routing,
        http::{Kernel, events::RequestHandled},
    },
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError, events::RouteMatched},
    validation::{Rule, Rules, ValidatesRequest},
};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const HANDLED: &str = r"OpenRust\Foundation\Http\Events\RequestHandled";

const DATABASE_QUERY_LINE: u32 = line!() + 3;
async fn database_error_location(_: Request) -> Result<Response, HttpError> {
    let db = openrust::database::Db::default_connection()?;
    let query = db.query("SELECT ?").bind("hidden marker");
    query.unprepared().await?;
    Ok(Response::from("unexpected"))
}
fn ok(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        request
            .attributes()
            .insert("trace", ParameterValue::new("correlation-1".to_owned()));
        request.attributes().insert(
            "handler_started",
            ParameterValue::new(jiff::Timestamp::now().as_millisecond()),
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
        Ok(Response::from("hello"))
    })
}
fn error(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Err(openrust::http::abort(
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad input",
            Default::default(),
        ))
    })
}
fn stream(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Ok(Response::new((
            StatusCode::OK,
            Body::from_stream(futures_util::stream::pending::<
                Result<&'static str, std::io::Error>,
            >()),
        )))
    })
}
fn slow(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        Ok(Response::from("late"))
    })
}
#[tokio::test]
async fn cancelled_kernel_requests_release_their_trace_before_reuse() {
    use openrust::foundation::observability::{self, Observation, Observer, Operation, Outcome};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tracing::instrument::WithSubscriber as _;
    use tracing_subscriber::{Layer, Registry, layer::Context, prelude::*};

    struct ClosedRequestSpans(Arc<AtomicUsize>);

    impl Layer<Registry> for ClosedRequestSpans {
        fn on_close(&self, id: tracing::Id, context: Context<'_, Registry>) {
            if context.span(&id).is_some_and(|span| {
                span.metadata().target() == "http" && span.metadata().name() == "request"
            }) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    #[derive(Clone, Default)]
    struct RuntimeObserver(Arc<Mutex<Vec<&'static str>>>);

    impl Observer for RuntimeObserver {
        fn begin(&self, operation: Operation<'_>) -> Option<Box<dyn Observation>> {
            matches!(operation, Operation::Http { .. })
                .then(|| Box::new(self.clone()) as Box<dyn Observation>)
        }
    }

    impl Observation for RuntimeObserver {
        fn in_scope(&self, poll: &mut dyn FnMut()) {
            poll();
        }

        fn finish(&mut self, outcome: Outcome) {
            let name = match outcome {
                Outcome::Cancelled => "cancelled",
                Outcome::Http(StatusCode::NO_CONTENT) => "completed",
                _ => "unexpected",
            };
            self.0.lock().unwrap().push(name);
        }
    }

    fn wait_for_cancellation(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        request
            .extensions()
            .get::<Arc<tokio::sync::Notify>>()
            .unwrap()
            .notify_one();
        Box::pin(std::future::pending())
    }

    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_route_files(Routing::new(|_| {
            let mut router = Router::new();
            router.get("/span", wait_for_cancellation);
            router.r#match(&[http::Method::HEAD], "/span", || {
                Response::empty(StatusCode::NO_CONTENT)
            })?;
            Ok(router)
        }))
        .create();
    let observer = RuntimeObserver::default();
    observability::register(app.container(), Arc::new(observer.clone())).unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let entered = Arc::new(tokio::sync::Notify::new());
    let mut request = Request::from_http(
        http::Request::builder()
            .uri("/span")
            .extension(entered.clone())
            .body(Body::empty())
            .unwrap(),
    );
    let closed = Arc::new(AtomicUsize::new(0));
    let subscriber =
        tracing::Dispatch::new(Registry::default().with(ClosedRequestSpans(closed.clone())));
    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::select! {
            _ = kernel.handle(&mut request).with_subscriber(subscriber.clone()) => {
                panic!("等待中的路由提前结束");
            }
            _ = entered.notified() => {}
        }
    })
    .await
    .unwrap();
    assert_eq!(
        closed.load(Ordering::Relaxed),
        1,
        "取消时应立即释放请求跨度"
    );

    request.set_method(http::Method::HEAD);
    let untraced = kernel
        .handle(&mut request)
        .with_subscriber(tracing::subscriber::NoSubscriber::default())
        .await;
    assert_eq!(untraced.status(), StatusCode::NO_CONTENT);
    assert_eq!(closed.load(Ordering::Relaxed), 1);
    let traced = kernel
        .handle(&mut request)
        .with_subscriber(subscriber)
        .await;
    assert_eq!(traced.status(), StatusCode::NO_CONTENT);
    assert_eq!(closed.load(Ordering::Relaxed), 2);
    assert_eq!(
        *observer.0.lock().unwrap(),
        ["cancelled", "completed", "completed"]
    );
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.get("/ok", ok).name("observed");
    router.get("/matched/{id}", ok).name("observed.parameter");
    router.get("/error", error);
    router.get("/stream", stream);
    router.get("/slow", slow);
    router.post("/diagnostic", diagnostic);
    router.get("/query-diagnostic", query_diagnostic);
    router.get("/query-diagnostic-owned", query_diagnostic_owned);
    router.get("/database-error-location", database_error_location);
    Ok(router)
}

#[openrust::input]
struct DiagnosticQueryMember {
    #[serde(alias = "private_key")]
    credential: openrust::hash::Password,
}

#[openrust::query]
struct DiagnosticQuery {
    count: u32,
    members: Vec<DiagnosticQueryMember>,
    #[validate(password(min = 1))]
    recovery: String,
    label: String,
}

fn query_diagnostic(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let query = request.query_as().await?;
        query_response(request, query)
    })
}

async fn query_diagnostic_owned(request: Request) -> Result<Response, HttpError> {
    let query = request.query_as().await?;
    query_response(&request, query)
}

fn query_response(request: &Request, query: DiagnosticQuery) -> Result<Response, HttpError> {
    assert_eq!(query.members[0].credential.as_str(), "fixture-query-key");
    assert_eq!(query.recovery, "fixture-query-recovery");
    request
        .attributes()
        .insert("query_debug", ParameterValue::new(format!("{request:?}")));
    Response::json(
        StatusCode::OK,
        serde_json::json!({"count":query.count,"label":query.label}),
    )
}

#[openrust::input]
struct DiagnosticInput {
    count: u32,
    #[serde(alias = "typed_alias")]
    passphrase: openrust::hash::Password,
}

impl ValidatesRequest for DiagnosticInput {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        request.input(None).await?;
        request.attributes().insert(
            "authorize_debug",
            ParameterValue::new(format!("{request:?}")),
        );
        Ok(!request.headers().contains_key("deny-validation"))
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        Ok(rules.field("token_code", [Rule::password()]))
    }
}

fn diagnostic(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let input = request.validate_input::<DiagnosticInput>().await;
        request
            .attributes()
            .insert("handler_debug", ParameterValue::new(format!("{request:?}")));
        let input = input?;
        assert_eq!(input.passphrase.as_str(), "fixture-typed");
        Response::json(StatusCode::OK, serde_json::json!({"count": input.count}))
    })
}

#[tokio::test]
async fn request_debug_and_observed_payload_mask_validation_credentials() {
    use axum::{extract::State, handler::Handler as _};
    use serde_json::json;

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    let (kernel, dispatcher) = kernel().await;
    let fake = dispatcher.fake(&[HANDLED]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/diagnostic?query_label=fixture-label&current_password=fixture-query",
        listener.local_addr().unwrap()
    );
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    for (index, denied, count, status) in [
        (0, true, json!(3), StatusCode::FORBIDDEN),
        (1, false, json!("invalid"), StatusCode::UNPROCESSABLE_ENTITY),
        (2, false, json!(3), StatusCode::OK),
    ] {
        let mut pending = client
            .post(&url)
            .header("accept", "application/json")
            .header("authorization", "Bearer fixture-auth")
            .header("proxy-authorization", "fixture-proxy")
            .header("cookie", "item=fixture-cookie")
            .header("x-demo-label", "fixture-header")
            .json(&json!({
                "count": count,
                "typed_alias": "fixture-typed",
                "typed_alias_confirmation": "fixture-confirm",
                "token_code": "fixture-dynamic-123",
                "nested": {"password":"fixture-password"}
            }));
        if denied {
            pending = pending.header("deny-validation", "yes");
        }
        let response = pending.send().await.unwrap();
        assert_eq!(response.status(), status);
        if status == StatusCode::OK {
            assert_eq!(
                response.json::<serde_json::Value>().await.unwrap(),
                json!({"count":3})
            );
        }
        let dispatches = fake.dispatched(HANDLED);
        let event = dispatches[index].downcast_ref::<RequestHandled>().unwrap();
        let payload = event.payload.as_ref().unwrap();
        assert_eq!(payload["query_label"], "fixture-label");
        assert_eq!(payload["count"], count);
        assert_eq!(payload["typed_alias"], "[redacted]");
        assert_eq!(payload["typed_alias_confirmation"], "[redacted]");
        assert_eq!(payload["current_password"], "[redacted]");
        assert_eq!(payload["nested"]["password"], "[redacted]");
        for attribute in ["authorize_debug", "handler_debug"] {
            let text = event.attributes[attribute].downcast::<String>().unwrap();
            assert!(text.contains("fixture-label"));
            assert!(text.contains("fixture-header"));
            assert!(!text.contains("query_label="));
            assert!(text.contains("[redacted]"));
            for secret in [
                "fixture-auth",
                "fixture-proxy",
                "fixture-cookie",
                "fixture-query",
                "fixture-typed",
                "fixture-confirm",
                "fixture-password",
            ] {
                assert!(!text.contains(secret));
            }
        }
        if !denied {
            assert_eq!(payload["token_code"], "[redacted]");
            let text = event.attributes["handler_debug"]
                .downcast::<String>()
                .unwrap();
            assert!(!text.contains("fixture-dynamic-123"));
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn managed_database_error_reports_query_location_over_tcp() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_path_buf())
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    serde_json::json!({"env":"testing","locale":"en","debug":true}),
                ),
                (
                    "database".into(),
                    serde_json::json!({
                        "default":"main",
                        "connections":{"main":{"driver":"sqlite","database":":memory:"}}
                    }),
                ),
            ]
            .into())
        })
        .with_route_files(Routing::new(routes))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let response = reqwest::Client::new()
        .get(format!("http://{address}/database-error-location"))
        .header("accept", "application/json")
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["line"], DATABASE_QUERY_LINE);
    let file = std::path::Path::new(body["file"].as_str().unwrap());
    assert!(file.ends_with("tests/http_observation.rs"), "{file:?}");
    assert!(!body.to_string().contains("hidden marker"));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn typed_query_credentials_are_hidden_in_actual_request_diagnostics() {
    let (kernel, dispatcher) = kernel().await;
    let kernel = Arc::new(kernel);
    let fake = dispatcher.fake(&[HANDLED]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();

    for (index, (path, count, status)) in [
        ("/query-diagnostic", "3", StatusCode::OK),
        ("/query-diagnostic-owned", "3", StatusCode::OK),
        ("/query-diagnostic", "invalid", StatusCode::BAD_REQUEST),
    ]
    .into_iter()
    .enumerate()
    {
        let response = client
            .get(format!("http://{address}{path}"))
            .header("accept", "application/json")
            .query(&[
                ("count", count),
                ("members[0][private_key]", "fixture-query-key"),
                (
                    "members[0][private_key_confirmation]",
                    "fixture-query-confirm",
                ),
                ("recovery", "fixture-query-recovery"),
                ("label", "fixture-query-label"),
            ])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let dispatches = fake.dispatched(HANDLED);
        let event = dispatches[index].downcast_ref::<RequestHandled>().unwrap();
        let payload = event.payload.as_ref().unwrap();
        assert_eq!(payload["members"][0]["private_key"], "[redacted]");
        assert_eq!(
            payload["members"][0]["private_key_confirmation"],
            "[redacted]"
        );
        assert_eq!(payload["recovery"], "[redacted]");
        assert_eq!(payload["label"], "fixture-query-label");
        if status == StatusCode::OK {
            let text = event.attributes["query_debug"]
                .downcast::<String>()
                .unwrap();
            assert!(text.contains("fixture-query-label"));
            for secret in [
                "fixture-query-key",
                "fixture-query-confirm",
                "fixture-query-recovery",
            ] {
                assert!(!text.contains(secret));
            }
        }
    }
    let response = client
        .get(format!("http://{address}/ok"))
        .query(&[("recovery", "ordinary-value")])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let dispatches = fake.dispatched(HANDLED);
    let event = dispatches[3].downcast_ref::<RequestHandled>().unwrap();
    assert_eq!(
        event.payload.as_ref().unwrap()["recovery"],
        "ordinary-value"
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[test]
fn request_debug_does_not_poll_an_unread_body() {
    async fn unread_body() -> Result<&'static str, std::io::Error> {
        panic!("格式化诊断时不得读取正文");
    }

    let request = Request::from(
        http::Request::post("/diagnostic?name=visible")
            .header("content-type", "application/json")
            .body(Body::from_stream(futures_util::stream::once(unread_body())))
            .unwrap(),
    );
    let debug = format!("{request:?}");
    assert!(debug.contains("visible"));
    assert!(!debug.contains("name=visible"));
}
async fn kernel() -> (Kernel, Arc<Dispatcher>) {
    let app = Application::configure_at(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                serde_json::json!({"locale":"en","fallback_locale":"en"}),
            )]
            .into())
        })
        .with_route_files(Routing::new(routes))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let events = kernel
        .get_application()
        .container()
        .make::<Dispatcher>()
        .unwrap();
    (kernel, events)
}
fn request(method: &str, path: &str) -> Request {
    let (parts, _) = http::Request::builder()
        .method(method)
        .uri(path)
        .body(())
        .unwrap()
        .into_parts();
    Request::from_parts(parts, Body::empty())
}
#[tokio::test]
async fn http_lifecycle_snapshots_reach_a_fake_installed_during_deferral() {
    use openrust::foundation::http::events::RequestReceived;

    let (kernel, dispatcher) = kernel().await;
    let deferred_names = [RequestReceived::NAME, RequestHandled::NAME];
    let fake = dispatcher
        .defer(Some(&deferred_names), async {
            let mut incoming = request("GET", "/ok?source=original");
            let response = kernel.handle(&mut incoming).await;
            assert_eq!(response.status(), StatusCode::OK);
            let fake = dispatcher.fake(&deferred_names);
            for name in deferred_names {
                assert!(fake.dispatched(name).is_empty());
            }
            incoming.attributes().remove("trace");
            Ok(fake)
        })
        .await
        .unwrap();
    let received = fake.dispatched(RequestReceived::NAME);
    assert_eq!(received.len(), 1);
    let received = received[0].downcast_ref::<RequestReceived>().unwrap();
    assert_eq!(received.request.uri.query(), Some("source=original"));

    let handled = fake.dispatched(RequestHandled::NAME);
    assert_eq!(handled.len(), 1);
    let handled = handled[0].downcast_ref::<RequestHandled>().unwrap();
    assert_eq!(handled.route_name.as_deref(), Some("observed"));
    assert_eq!(handled.response.status, StatusCode::OK);
    assert!(handled.attributes.contains_key("trace"));
}

#[tokio::test]
async fn http_lifecycle_copies_received_metadata_only_for_observed_requests() {
    use openrust::foundation::http::events::RequestReceived;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountedExtension(Arc<AtomicUsize>);

    impl Clone for CountedExtension {
        fn clone(&self) -> Self {
            self.0.fetch_add(1, Ordering::Relaxed);
            Self(self.0.clone())
        }
    }

    let (kernel, dispatcher) = kernel().await;
    let control = Arc::new(AtomicUsize::new(0));
    let observed = Arc::new(AtomicUsize::new(0));
    let mut unobserved_request = request("GET", "/ok");
    unobserved_request
        .extensions_mut()
        .insert(CountedExtension(control.clone()));
    assert_eq!(
        kernel.handle(&mut unobserved_request).await.status(),
        StatusCode::OK
    );

    let fake = dispatcher.fake(&[RequestReceived::NAME]);
    let mut observed_request = request("GET", "/ok");
    observed_request
        .extensions_mut()
        .insert(CountedExtension(observed.clone()));
    assert_eq!(
        kernel.handle(&mut observed_request).await.status(),
        StatusCode::OK
    );
    let received = fake.dispatched(RequestReceived::NAME);
    assert_eq!(received.len(), 1);
    assert!(
        received[0]
            .downcast_ref::<RequestReceived>()
            .unwrap()
            .request
            .extensions
            .get::<CountedExtension>()
            .is_some()
    );
    assert_eq!(
        observed.load(Ordering::Relaxed),
        control.load(Ordering::Relaxed) + 1
    );
}

#[tokio::test]
async fn handled_observes_rendered_errors_context_and_headers_without_consuming_bodies() {
    let (kernel, dispatcher) = kernel().await;
    let fake = dispatcher.fake(&[HANDLED]);
    let mut incoming = request("GET", "/ok");
    let before = jiff::Timestamp::now().as_millisecond();
    let response = kernel.handle(&mut incoming).await;
    assert_eq!(response.status(), StatusCode::OK);
    let captured = fake.dispatched(HANDLED);
    assert_eq!(captured.len(), 1);
    let event = captured[0].downcast_ref::<RequestHandled>().unwrap();
    assert_eq!(event.route_name.as_deref(), Some("observed"));
    assert_eq!(event.response_content.as_deref(), Some(b"hello".as_slice()));
    let metadata = event
        .request
        .extensions
        .get::<openrust::routing::RouteMetadata>()
        .unwrap();
    assert_eq!(metadata.uri, "/ok");
    assert!(metadata.domain.is_none());
    assert!(metadata.action.ends_with("::ok"));
    assert_eq!(
        event.attributes["trace"]
            .downcast::<String>()
            .unwrap()
            .as_str(),
        "correlation-1"
    );
    assert!(event.duration >= Duration::from_millis(5));
    let handler_started = *event.attributes["handler_started"]
        .downcast::<i64>()
        .unwrap();
    assert!(before <= event.request_started_at);
    assert!(event.request_started_at <= handler_started);
    assert!(handler_started < jiff::Timestamp::now().as_millisecond());
    incoming.attributes().remove("trace");
    assert!(event.attributes.contains_key("trace"));
    let (_, body) = response.into_parts();
    assert_eq!(axum::body::to_bytes(body, 1024).await.unwrap(), "hello");
    for (method, path, status) in [
        ("GET", "/error", 422),
        ("GET", "/missing", 404),
        ("HEAD", "/ok", 200),
        ("GET", "/stream", 200),
        ("GET", "/%FF", 404),
    ] {
        let before = jiff::Timestamp::now().as_millisecond();
        let mut incoming = request(method, path);
        let response = tokio::time::timeout(Duration::from_secs(1), kernel.handle(&mut incoming))
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
        let captured = fake.dispatched(HANDLED);
        let event = captured
            .last()
            .unwrap()
            .downcast_ref::<RequestHandled>()
            .unwrap();
        assert!(before <= event.request_started_at);
        assert!(event.request_started_at <= jiff::Timestamp::now().as_millisecond());
        assert_eq!(event.response.status.as_u16(), status);
        assert_eq!(event.request.method.as_str(), method);
        if path == "/stream" {
            assert!(event.response_content.is_none());
        }
        assert_eq!(
            event
                .request
                .extensions
                .get::<openrust::routing::RouteMetadata>()
                .is_some(),
            status != 404
        );
        if path != "/ok" {
            assert!(event.route_name.is_none());
        }
        if method == "HEAD" {
            assert_eq!(event.response.headers["content-length"], "5");
            assert!(
                axum::body::to_bytes(response.into_parts().1, 1024)
                    .await
                    .unwrap()
                    .is_empty()
            );
        }
    }
    assert_eq!(fake.dispatched(HANDLED).len(), 6);
    let mut incoming = request("GET", "/slow");
    assert!(
        tokio::time::timeout(Duration::from_millis(10), kernel.handle(&mut incoming))
            .await
            .is_err()
    );
    assert_eq!(fake.dispatched(HANDLED).len(), 6);
}

struct Observe(Arc<Mutex<Vec<String>>>);
impl Listener for Observe {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let handled = event.downcast_ref::<RequestHandled>().unwrap();
            // Dispatch is inside this application's facade lifecycle.
            openrust::http::client::Http::global_middleware(|request, next| {
                Box::pin(async move { next.run(request).await })
            })
            .unwrap();
            openrust::http::client::Http::prevent_stray_requests(true).unwrap();
            self.0
                .lock()
                .unwrap()
                .push(handled.request.uri.path().to_owned());
            Ok(None)
        })
    }
}
#[tokio::test]
async fn handled_listeners_run_in_the_owning_application_and_remain_isolated() {
    let (first, a) = kernel().await;
    let (second, b) = kernel().await;
    let observed = Arc::new(Mutex::new(Vec::new()));
    a.listen(HANDLED, Arc::new(Observe(observed.clone())), Delivery::Sync)
        .unwrap();
    let fake = b.fake(&[HANDLED]);
    let mut one = request("GET", "/ok");
    let mut two = request("GET", "/ok");
    let (r1, r2) = tokio::join!(first.handle(&mut one), second.handle(&mut two));
    assert_eq!(r1.status(), StatusCode::OK);
    assert_eq!(r2.status(), StatusCode::OK);
    assert_eq!(observed.lock().unwrap().as_slice(), ["/ok"]);
    assert_eq!(fake.dispatched(HANDLED).len(), 1);
    assert!(
        first
            .get_application()
            .container()
            .make::<openrust::http::client::Factory>()
            .unwrap()
            .preventing_stray_requests()
    );
    assert!(
        !second
            .get_application()
            .container()
            .make::<openrust::http::client::Factory>()
            .unwrap()
            .preventing_stray_requests()
    );
}

struct Reject;
impl Listener for Reject {
    fn handle<'a>(
        &'a self,
        _: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async { Err(openrust::events::EventError::InvalidPayload) })
    }
}

#[tokio::test]
async fn route_matched_exposes_bound_parameters_and_skips_unmatched_requests() {
    let (kernel, dispatcher) = kernel().await;
    let fake = dispatcher.fake(&[RouteMatched::NAME]);
    for (method, path, status) in [
        ("GET", "/matched/ada%20lovelace", StatusCode::OK),
        ("POST", "/matched/ada", StatusCode::METHOD_NOT_ALLOWED),
        ("GET", "/missing", StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            kernel.handle(&mut request(method, path)).await.status(),
            status
        );
    }
    let events = fake.dispatched(RouteMatched::NAME);
    assert_eq!(events.len(), 1);
    let event = events[0].downcast_ref::<RouteMatched>().unwrap();
    assert_eq!(event.route_name.as_deref(), Some("observed.parameter"));
    assert_eq!(event.route.uri, "/matched/{id}");
    assert_eq!(event.request.uri.path(), "/matched/ada%20lovelace");
    assert_eq!(event.parameters, [("id".into(), "ada lovelace".into())]);
}

#[tokio::test]
async fn route_matched_listener_errors_prevent_the_route_handler() {
    let (kernel, dispatcher) = kernel().await;
    dispatcher
        .listen(RouteMatched::NAME, Arc::new(Reject), Delivery::Sync)
        .unwrap();
    let mut incoming = request("GET", "/ok");
    assert_eq!(
        kernel.handle(&mut incoming).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(incoming.attributes().get("handler_started").is_none());
}

#[tokio::test]
async fn handled_listener_errors_are_rendered_once_without_recursive_dispatch() {
    let (kernel, dispatcher) = kernel().await;
    dispatcher
        .listen(HANDLED, Arc::new(Reject), Delivery::Sync)
        .unwrap();
    let mut incoming = request("GET", "/ok");
    assert_eq!(
        kernel.handle(&mut incoming).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[tokio::test]
async fn handled_is_emitted_for_real_http_success_and_rendered_failure() {
    use axum::{extract::State, handler::Handler as _};
    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    let (kernel, dispatcher) = kernel().await;
    let fake = dispatcher.fake(&[HANDLED]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::new();
    let first = client.get(format!("{base}/ok")).send().await.unwrap();
    assert_eq!(first.text().await.unwrap(), "hello");
    let second = client.get(format!("{base}/error")).send().await.unwrap();
    assert_eq!(second.status().as_u16(), 422);
    assert_eq!(fake.dispatched(HANDLED).len(), 2);
    server.abort();
}
