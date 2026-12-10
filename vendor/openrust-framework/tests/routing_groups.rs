use std::{ffi::OsString, net::SocketAddr, path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{
        Application,
        configuration::Routing,
        http::{Kernel, middleware::PreventRequestForgery},
    },
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::Route,
};
use serde_json::json;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let tenant = request.route("tenant").unwrap_or("public");
    let id = request.route("id").unwrap_or("unset");
    let response = Response::new((StatusCode::OK, Body::from(format!("{tenant}:{id}"))));
    Box::pin(async move { Ok(response) })
}

fn dynamic(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("dynamic")))) })
}

fn literal(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("literal")))) })
}

fn register() -> Result<(), RoutingError> {
    Route::group(
        RouteGroup::new()
            .domain("{tenant}.example.test")
            .prefix("admin")
            .name("admin.")
            .r#where("id", "[0-9]+")?,
        |router| {
            router.group_with(RouteGroup::new().name("reports."), |router| {
                router
                    .get("/reports/{id?}", report)?
                    .name("show")
                    .defaults("id", "7");
                router.post("/reports/{id?}", report)?.name("update");
                Ok(())
            })
        },
    )?;
    Route::group(
        RouteGroup::new().domain("other.test").prefix("admin"),
        |router| {
            router.get("/reports/{id?}", report)?.defaults("id", "99");
            Ok(())
        },
    )?;
    Route::get("/outside/{id}", report)?;
    Route::get("/{first}/overlap", dynamic)?;
    Route::get("/literal/overlap", literal)?;
    Ok(())
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(incoming).await
}

async fn send(
    address: SocketAddr,
    method: &str,
    host: &str,
    path: &str,
    status: u16,
) -> (String, String) {
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let browser_context = if path == "/admin/reports" {
        "Sec-Fetch-Site: same-origin\r\n"
    } else {
        ""
    };
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{browser_context}Connection: close\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {status} ")),
        "{method} {host}{path} expected {status}, got {response}"
    );
    (headers.to_owned(), body.to_owned())
}

#[tokio::test]
async fn route_groups_match_domains_constraints_and_http_methods() {
    let root = tempfile::tempdir().unwrap();
    check_routes(root.path(), false).await;
}

#[tokio::test]
async fn cached_and_invalid_indexes_preserve_http_routing() {
    let root = tempfile::tempdir().unwrap();
    let cache = root.path().join("storage/framework/cache/routes.json");
    for command in ["route:cache", "route:clear", "route:clear"] {
        let app = configure(root.path());
        assert_eq!(
            app.handle_command(&[OsString::from(command)])
                .await
                .unwrap(),
            0
        );
        if command == "route:cache" {
            let bytes = std::fs::read(&cache).unwrap();
            let mut payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert!(payload["methods"]["GET"]["literal"]["admin"].is_array());
            assert!(payload["methods"]["GET"]["dynamic"].is_array());
            check_routes(root.path(), true).await;
            payload["methods"]["GET"]["literal"]["admin"] = serde_json::json!([usize::MAX]);
            std::fs::write(&cache, serde_json::to_vec(&payload).unwrap()).unwrap();
            check_routes(root.path(), false).await;
        } else {
            assert!(!cache.exists());
        }
    }
}

fn configure(root: &Path) -> Application {
    Application::configure(root.to_owned())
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
        .with_routing(
            Routing::default()
                .web(register)
                .web(register_callbacks)
                .routes(register_catalog),
        )
        .create()
        .unwrap()
}

async fn check_routes(root: &Path, cached: bool) {
    let app = configure(root);
    assert_eq!(app.get_cached_routes_path(), None);
    assert!(!app.routes_are_cached());
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let table = kernel.get_application().routes();
    assert!(table.handled_by(report).any(|info| {
        info.uri == "/admin/reports/{id?}"
            && info.domain.as_deref() == Some("{tenant}.example.test")
    }));
    assert_eq!(kernel.get_application().routes_are_cached(), cached);
    assert_eq!(
        kernel.get_application().get_cached_routes_path(),
        Some(
            root.canonicalize()
                .unwrap()
                .join("storage/framework/cache/routes.json")
                .as_path()
        )
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let host = "demo.example.test";
    let catalog_path = "/v1/catalog/status";
    assert_eq!(
        send(address, "GET", "example.test", catalog_path, 200)
            .await
            .1,
        "catalog"
    );
    send(address, "GET", "other.test", catalog_path, 404).await;
    assert_eq!(
        send(address, "POST", "example.test", "/callbacks/provider", 200)
            .await
            .1,
        "callback"
    );
    send(address, "POST", "example.test", "/normal", 403).await;
    let path = "/admin/reports";
    assert_eq!(send(address, "GET", host, path, 200).await.1, "demo:7");
    assert_eq!(
        send(address, "GET", host, "/admin/reports/42", 200).await.1,
        "demo:42"
    );
    assert_eq!(send(address, "POST", host, path, 200).await.1, "demo:unset");
    let (head, body) = send(address, "HEAD", host, path, 200).await;
    assert!(body.is_empty());
    assert!(head.contains("\r\ncontent-length: 6"));
    let (options, body) = send(address, "OPTIONS", host, path, 200).await;
    assert!(body.is_empty());
    assert!(options.contains("\r\nallow: GET, HEAD, POST"));
    let (method, _) = send(address, "DELETE", host, path, 405).await;
    assert!(method.contains("\r\nallow: GET, HEAD, POST"));
    send(address, "GET", host, "/admin/reports/invalid", 404).await;
    send(address, "GET", "example.test", path, 404).await;
    send(address, "OPTIONS", "example.test", path, 404).await;
    assert_eq!(
        send(address, "GET", "other.test", path, 200).await.1,
        "public:99"
    );
    let (only_get, _) = send(address, "OPTIONS", "other.test", path, 200).await;
    assert!(only_get.contains("\r\nallow: GET, HEAD"));
    assert_eq!(
        send(address, "GET", "example.test", "/outside/letters", 200)
            .await
            .1,
        "public:letters"
    );
    assert_eq!(
        send(address, "GET", "example.test", "/literal/overlap", 200)
            .await
            .1,
        "literal"
    );
    server.abort();
}

fn register_catalog(router: &mut Router) -> Result<(), RoutingError> {
    router
        .prefix("/v1")
        .prefix("/catalog")
        .domain("example.test")
        .group(|router| {
            router.get("/status", || "catalog")?;
            Ok(())
        })
}

fn register_callbacks(router: &mut Router) -> Result<(), RoutingError> {
    router
        .prefix("/callbacks")
        .without_middleware::<PreventRequestForgery>()
        .group(|router| {
            router.post("/provider", || "callback")?;
            Ok(())
        })?;
    router.post("/normal", || "normal")?;
    Ok(())
}
