use std::sync::Arc;

use openrust::{
    contracts::http::{Kernel as _, Middleware},
    foundation::{configuration::Routing, http::Kernel},
    prelude::*,
    routing::{HandlerId, RoutingError},
    testing::TestApp,
};
use serde::Deserialize;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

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

struct BeforeRouting;

impl Middleware for BeforeRouting {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::Next<'a>,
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
        next: openrust::http::Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let route = request.current_route().expect("路由中间件可读取匹配结果");
            assert_eq!(route.uri(), "/posts/{post}/comments/{comment?}");
            assert_eq!(route.domain(), Some("{site}.example.test"));
            assert_eq!(route.param("post"), Some("13"));
            assert_eq!(route.params()[0], ("site".into(), "acme".into()));
            assert!(route.handler().ends_with("::comment"));
            assert!(route.is(comment));
            assert!(request.route_is(comment));
            assert!(!request.route_is(archive));
            assert!(request.route_is(&["posts.*"]));
            Ok(next.run(request).await)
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

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/archive/{year}/{month?}", archive)?;
    router.domain("{site}.example.test").group(|router| {
        router
            .get("/posts/{post}/comments/{comment?}", comment)?
            .name("posts.comments")
            .middleware(Arc::new(InspectComment));
        Ok(())
    })?;
    router.get("/mismatch/{id}/{also}", authored_mismatch)?;
    router.get("/named/{id}/{page?}", named)?;
    router.get("/missing", missing)?;
    router.get("/parts/{id}", through_parts)?;
    Ok(())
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
async fn typed_params_use_real_http_and_do_not_change_the_route_catalog() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                serde_json::json!({"env": "testing", "key": "a".repeat(32), "locale": "en"}),
            )]
            .into())
        })
        .with_middleware(|middleware| {
            middleware.append(Arc::new(BeforeRouting));
        })
        .with_routing(Routing::default().routes(routes).routes(facade_routes))
        .create()
        .unwrap();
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
            "acme.example.test",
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
        ("localhost", "/missing", 500, ""),
        ("localhost", "/parts/91", 200, "91"),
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
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().routes(routes).routes(facade_routes))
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
