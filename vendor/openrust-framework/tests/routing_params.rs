use std::sync::Arc;

use axum::extract::{Path, RawPathParams};
use openrust::{
    config::{ConfigSection, Section},
    contracts::{
        config::Repository,
        http::{Kernel as _, Middleware},
    },
    foundation::{configuration::Routing, http::Kernel},
    prelude::*,
    routing::{CurrentRoute, HandlerId, RoutingError},
    testing::TestApp,
};
use serde::Deserialize;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

#[tokio::test]
async fn axum_path_adapter_preserves_the_outer_match_without_creating_a_fake_route() {
    use axum::extract::MatchedPath;
    use openrust::{foundation::Application, http::AxumParts, routing::debug_handler};
    use serde_json::{Value, json};
    use tower::{ServiceExt as _, service_fn};

    #[debug_handler]
    async fn inspect(
        AxumParts(Path(value)): AxumParts<Path<String>>,
        AxumParts(outer): AxumParts<Option<MatchedPath>>,
        direct_outer: Option<MatchedPath>,
        request: Request,
    ) -> Json<Value> {
        Json(json!({
            "value": value,
            "outer": outer.as_ref().map(MatchedPath::as_str),
            "direct_outer": direct_outer.as_ref().map(MatchedPath::as_str),
            "current": request.current_route().unwrap().uri(),
        }))
    }

    #[debug_handler]
    async fn required_match(path: MatchedPath) -> String {
        path.as_str().to_owned()
    }

    let fixture = TestApp::create(|builder| builder).unwrap();
    let app = Application::configure_at(fixture.root().to_owned())
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/inspection/{value}", inspect);
            router.get("/inspection-required", required_match);
            Ok(())
        }))
        .create()
        .into_router();
    let mounted = app.clone();
    let outer = axum::Router::new()
        .route_service(
            "/bridge/{*tail}",
            service_fn(move |mut request: axum::extract::Request| {
                let mounted = mounted.clone();
                async move {
                    let local = request
                        .uri()
                        .path_and_query()
                        .unwrap()
                        .as_str()
                        .strip_prefix("/bridge")
                        .unwrap()
                        .parse()
                        .unwrap();
                    *request.uri_mut() = local;
                    mounted.oneshot(request).await
                }
            }),
        )
        .fallback_service(service_fn(move |request| app.clone().oneshot(request)));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, outer).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    for (prefix, matched) in [("/bridge", Some("/bridge/{*tail}")), ("", None)] {
        let response = client
            .get(format!("http://{address}{prefix}/api/inspection/a%2Fb"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({
                "value":"a/b", "outer":matched, "direct_outer":matched,
                "current":"/api/inspection/{value}"
            }),
        );

        let required = client
            .get(format!("http://{address}{prefix}/api/inspection-required"))
            .send()
            .await
            .unwrap();
        if let Some(matched) = matched {
            assert_eq!(required.status(), StatusCode::OK);
            assert_eq!(required.text().await.unwrap(), matched);
        } else {
            assert_eq!(required.status(), StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(required.text().await.unwrap(), "No matched path found");
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[derive(Deserialize)]
struct ArchiveParams {
    year: u16,
    month: Option<u8>,
}

async fn archive(Params(params): Params<ArchiveParams>) -> String {
    format!("{}:{:?}", params.year, params.month)
}

async fn comment(Params((site, post, comment)): Params<(String, u64, Option<u64>)>) -> String {
    format!("{site}:{post}:{comment:?}")
}

async fn authored_mismatch(Params(id): Params<u64>) -> String {
    id.to_string()
}

#[derive(Deserialize)]
struct RouteOptions {
    label: String,
}

impl ConfigSection for RouteOptions {
    const KEY: &'static str = "route_options";
}

async fn composed(
    repository: Inject<dyn Repository>,
    Params(id): Params<u64>,
    options: Section<RouteOptions>,
) -> String {
    let locale = repository.get("app.locale").unwrap();
    format!("{}:{id}:{}", options.label, locale.as_str().unwrap())
}

struct BeforeRouting;

impl Middleware for BeforeRouting {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            assert!(request.current_route().is_none());
            assert!(!request.route_is(comment));
            Ok(next.run(request).await)
        })
    }
}

struct InspectComment;

impl Middleware for InspectComment {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let route: &CurrentRoute = request.current_route().expect("路由中间件可读取匹配结果");
            assert!(std::ptr::eq(route, request.current_route().unwrap()));
            let snapshot: CurrentRoute = route.clone();
            assert_eq!(route.uri(), "/posts/{post}/comments/{comment?}");
            assert_eq!(route.domain(), Some("{site}.example.test"));
            assert_eq!(route.param("post"), Some("13"));
            assert_eq!(route.params()[0], ("site".into(), "acme".into()));
            assert!(route.handler().ends_with("::comment"));
            assert!(route.is(comment));
            assert!(request.route_is(comment));
            assert!(!request.route_is(archive));
            assert!(request.route_is(&["posts.*"]));
            let response = next.run(request).await;
            assert_eq!(snapshot.param("post"), Some("13"));
            Ok(response)
        })
    }
}

fn named(request: &mut Request) -> HttpFuture<'_, Result<String, HttpError>> {
    Box::pin(async move {
        let id: u64 = request.route_as("id")?;
        let page: Option<u16> = request.route_as("page")?;
        Ok(format!("{id}:{page:?}"))
    })
}

fn missing(request: &mut Request) -> HttpFuture<'_, Result<String, HttpError>> {
    Box::pin(async move {
        let required: u64 = request.route_as("required")?;
        Ok(required.to_string())
    })
}

async fn repeated_name(
    Params(ordered): Params<(u64, u64)>,
    request: Request,
) -> Result<String, HttpError> {
    let (host, path): (u64, u64) = request.route_as("site")?;
    assert_eq!(ordered, (host, path));
    assert_eq!(request.current_route().unwrap().params().len(), 2);
    assert_eq!(request.route("site"), Some("21"));
    assert!(matches!(
        request.route_as::<u64>("site"),
        Err(HttpError::Internal { .. })
    ));
    Ok(format!("{host}:{path}"))
}

fn through_parts(request: &mut Request) -> HttpFuture<'_, Result<String, HttpError>> {
    use axum::extract::FromRequestParts as _;

    let mut parts = request.parts().clone();
    Box::pin(async move {
        let Params(value) = Params::<u64>::from_request_parts(&mut parts, &())
            .await
            .expect("匹配路由提供可提取的请求部件");
        Ok(value.to_string())
    })
}

#[tokio::test]
async fn domain_parameters_must_fill_a_nonempty_label() {
    let root = tempfile::tempdir().unwrap();
    let mut router = Router::new();
    for domain in ["pre-{site}.test", "{site}.example..test", "{a}{b}.test"] {
        let result = router.domain(domain).try_group(|router| {
            router.try_on(&[openrust::http::Method::GET], "/invalid", || "invalid")?;
            Ok(())
        });
        assert!(matches!(result, Err(RoutingError::InvalidUri { uri }) if uri == domain));
        assert!(router.get_routes().is_empty());

        let mut app = Application::configure_at(root.path().to_owned())
            .with_route_files(Routing::default().routes(move |router: &mut Router| {
                router.domain(domain).group(|router| {
                    router.get("/invalid", || "invalid");
                });
                Ok(())
            }))
            .create();
        assert!(
            matches!(app.boot().await, Err(openrust::foundation::BootstrapError::RoutingFailed {
            source: RoutingError::InvalidUri { uri }
        }) if uri == domain)
        );
    }
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/archive/{year}/{month?}", archive);
    router.domain("{site}.example.test").try_group(|router| {
        router
            .get("/posts/{post}/comments/{comment?}", comment)
            .r#where("site", ".+")?
            .name("posts.comments")
            .middleware(Arc::new(InspectComment));
        router.get("/sites/{site}", repeated_name);
        Ok(())
    })?;
    router.get("/mismatch/{id}/{also}", authored_mismatch);
    router.get("/named/{id}/{page?}", named);
    router.get("/missing", missing);
    router.get("/parts/{id}", through_parts);
    router.get("/composed/{id}", composed);
    router
        .get("/axum-wire/{id}/{*tail}", axum_wire)
        .middleware(axum_wire_header);
    Ok(())
}

async fn axum_wire(params: RawPathParams) -> String {
    let mut response = String::new();
    for (name, value) in &params {
        use std::fmt::Write as _;
        writeln!(response, "{name}={value}").unwrap();
    }
    response
}

#[openrust::http::middleware]
async fn axum_wire_header(
    path: Path<(u32, String)>,
    request: Request,
    next: openrust::http::Next,
) -> Response {
    let Path((id, _)) = path;
    next.run(request).await.header(
        http::HeaderName::from_static("x-axum-id"),
        id.to_string().parse().unwrap(),
    )
}

fn facade_routes() -> Result<(), RoutingError> {
    Route::get("/ids/{id}", authored_mismatch)?;
    Ok(())
}

#[test]
fn handler_id_distinguishes_closures_with_the_same_display_name() {
    let first = || "one";
    let second = || "two";
    assert_ne!(HandlerId::of(first), HandlerId::of(second));
    assert_eq!(HandlerId::of(first), HandlerId::of(first));
}

#[tokio::test]
async fn parameter_extraction_requires_a_match_or_an_explicit_route_resolver() {
    use axum::extract::FromRequestParts as _;
    use openrust::http::{ResolvedRoute, RouteResolver};

    let mut request = Request::from(axum::http::Request::new(Body::empty()));
    assert!(matches!(
        request.route_as::<Option<u64>>("id"),
        Err(HttpError::Internal { .. })
    ));
    let mut parts = request.parts().clone();
    let err = Params::<Option<u64>>::from_request_parts(&mut parts, &())
        .await
        .unwrap_err();
    assert_eq!(err.status(), StatusCode::INTERNAL_SERVER_ERROR);

    request.set_route_resolver(RouteResolver(Arc::new(|| ResolvedRoute {
        parameters: [("id".into(), "42".into())].into(),
        ..ResolvedRoute::default()
    })));
    assert_eq!(request.route_as::<u64>("id").unwrap(), 42);
    assert_eq!(request.route_as::<Option<u64>>("absent").unwrap(), None);
}

#[tokio::test]
async fn params_only_routes_work_without_an_application_container() {
    let mut router = Router::new();
    router.get("/archive/{year}", archive);
    let mut request = Request::from(
        axum::http::Request::get("/archive/2026")
            .body(Body::empty())
            .unwrap(),
    );
    let response = router.dispatch(&mut request).await.unwrap();
    let (_, body) = response.into_parts();
    assert_eq!(axum::body::to_bytes(body, 64).await.unwrap(), "2026:None");
}

#[tokio::test]
async fn axum_path_extracts_only_matched_path_values_through_native_handlers() {
    use axum::extract::Path;

    #[derive(Deserialize)]
    struct NamedPath {
        id: u32,
    }

    async fn scalar(Path(id): Path<u32>) -> String {
        id.to_string()
    }

    async fn pair(Path((id, label)): Path<(u32, String)>) -> String {
        format!("{id}:{label}")
    }

    async fn named(Path(NamedPath { id }): Path<NamedPath>) -> String {
        id.to_string()
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/path/{id}/{label}", pair);
            router.get("/named-path/{id}", named);
            router.get("/invalid-path-name/{other}", named);
            router.get("/missing-path", scalar);
            router.domain("{site}.example.test").try_group(|router| {
                router.get("/path/{site}", scalar);
                Ok(())
            })?;
            Ok(())
        }))
    })
    .unwrap();

    for (uri, expected) in [
        ("http://tenant.example.test/path/42", "42"),
        ("/path/42/a%2Fb%20c", "42:a/b c"),
        ("/named-path/42", "42"),
    ] {
        app.get(uri)
            .await
            .unwrap()
            .assert_ok()
            .assert_content(expected);
    }
    app.get("http://tenant.example.test/path/invalid")
        .await
        .unwrap()
        .assert_status(400);
    app.get("/invalid-path-name/42")
        .await
        .unwrap()
        .assert_status(400);
    app.get("/missing-path").await.unwrap().assert_status(500);
}

#[tokio::test]
async fn optional_axum_path_distinguishes_absent_and_invalid_captures() {
    use axum::extract::Path;

    async fn optional(path: Option<Path<u32>>) -> String {
        path.map_or_else(|| "missing".into(), |Path(id)| id.to_string())
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/optional-path/{id?}", optional);
            router
                .get("/optional-default/{id?}", optional)
                .defaults("id", "17");
            router
                .get("/unmatched-default", optional)
                .defaults("metadata", "42");
            Ok(())
        }))
    })
    .unwrap();
    app.get("/optional-path")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("missing");
    app.get("/optional-path/42")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("42");
    app.get("/optional-path/invalid")
        .await
        .unwrap()
        .assert_status(400);
    app.get("/optional-default")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("17");
    app.get("/unmatched-default")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("missing");
}

#[tokio::test]
async fn typed_params_use_real_http_and_do_not_change_the_route_catalog() {
    let root = tempfile::tempdir().unwrap();
    let app =
        Application::configure_at(root.path().to_owned())
            .with_config(|_, _| {
                Ok([
                (
                    "app".into(),
                    serde_json::json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
                ),
                ("route_options".into(), serde_json::json!({"label": "report"})),
            ]
            .into())
            })
            .with_middleware(|middleware, _| {
                middleware.append(Arc::new(BeforeRouting));
            })
            .with_route_files(Routing::default().routes(routes).routes(facade_routes))
            .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (host, path, status, content) in [
        ("localhost", "/archive/2026", 200, "2026:None"),
        ("localhost", "/archive/2026/10", 200, "2026:Some(10)"),
        ("localhost", "/archive/not-a-year", 404, ""),
        ("localhost", "/archive/2026/256", 404, ""),
        (
            "AcME.Example.Test",
            "/posts/13/comments",
            200,
            "acme:13:None",
        ),
        (
            "acme.example.test",
            "/posts/13/comments/88",
            200,
            "acme:13:Some(88)",
        ),
        ("localhost", "/mismatch/1/2", 500, ""),
        ("localhost", "/named/18", 200, "18:None"),
        ("localhost", "/named/18/2", 200, "18:Some(2)"),
        ("localhost", "/named/overflow", 404, ""),
        ("17.example.test", "/sites/21", 200, "17:21"),
        ("a.b.example.test", "/posts/13/comments", 404, ""),
        ("17.example.test", "/sites/invalid", 404, ""),
        ("localhost", "/missing", 500, ""),
        ("localhost", "/parts/91", 200, "91"),
        ("localhost", "/composed/12", 200, "report:12:en"),
        ("localhost", "/composed/wrong", 404, ""),
        (
            "localhost",
            "/axum-wire/13/teams/a%2Fb%252Fc+",
            200,
            "id=13\ntail=teams/a/b%2Fc+\n",
        ),
        ("localhost", "/axum-wire/invalid/teams", 400, ""),
        ("localhost", "/ids/92", 200, "92"),
    ] {
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status} ")),
            "{host}{path}: {response}"
        );
        if status == 200 {
            assert_eq!(response.split_once("\r\n\r\n").unwrap().1, content);
            if path.starts_with("/axum-wire/") {
                assert!(response.contains("\r\nx-axum-id: 13\r\n"));
            }
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(routes).routes(facade_routes))
    })
    .unwrap();
    let listed = app.artisan(["route:list", "--json"]).await;
    listed.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&listed.stdout).unwrap();
    assert!(
        rows.iter()
            .any(|row| row["uri"] == "archive/{year}/{month?}")
    );
    assert!(rows.iter().any(|row| row["uri"] == "ids/{id}"));
}
