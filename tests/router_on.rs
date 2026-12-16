use openrust::{
    foundation::configuration::Routing,
    http::{Body, Method, StatusCode},
    routing::{Router, RoutingError},
    testing::TestApp,
};
use serde_json::json;

#[test]
fn on_rejects_invalid_method_lists_without_registering_a_partial_route() {
    let mut router = Router::new();
    let extension = Method::from_bytes(b"QUERY").unwrap();
    assert!(matches!(
        router.try_on(&[], "/method", || "empty"),
        Err(RoutingError::MissingMethods)
    ));
    assert!(matches!(
        router.try_on(&[Method::GET, extension.clone()], "/method", || "mixed"),
        Err(RoutingError::UnsupportedMethod { method }) if method == extension
    ));
    assert!(router.get_routes().is_empty());
    router
        .r#match(&[extension], "/method", || "legacy")
        .unwrap();
    assert_eq!(router.get_routes()[0].method, "QUERY");
}

#[tokio::test]
async fn configured_on_routes_dispatch_through_http_and_appear_in_artisan() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_route_files(Routing::new(|_| {
                let mut router = Router::new();
                router.on(&[Method::GET, Method::POST], "/multi", || "multi");
                router.on(&[Method::TRACE, Method::CONNECT], "/tunnel", || "tunnel");
                Ok(router)
            }))
    })
    .unwrap();

    for (method, uri, expected) in [
        (Method::GET, "/multi", "multi"),
        (Method::HEAD, "/multi", ""),
        (Method::POST, "/multi", "multi"),
        (Method::TRACE, "/tunnel", "tunnel"),
        (Method::CONNECT, "/tunnel", "tunnel"),
    ] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        app.call(request)
            .await
            .unwrap()
            .assert_ok()
            .assert_content(expected);
    }
    let request = axum::http::Request::delete("/multi")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.call(request).await.unwrap().status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    let commands = app.artisan(["route:list", "--json"]).await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    assert!(rows.iter().any(|route| {
        route["uri"] == "multi" && route["method"].as_str().unwrap().split('|').count() == 3
    }));
    assert!(rows.iter().any(|route| {
        route["uri"] == "tunnel" && route["method"].as_str().unwrap().contains("CONNECT")
    }));
}

#[tokio::test]
async fn typed_route_file_rejects_invalid_registrations_before_serving() {
    use openrust::{
        Application,
        contracts::http::Kernel as _,
        foundation::{BootstrapError, http::Kernel},
    };

    for invalid in ["uri", "empty", "unsupported", "redirect"] {
        let app = Application::configure()
            .with_routing(move |routing, _| {
                routing.web(move |route: &mut Router| {
                    route.get("/valid", || "ok").name("valid");
                    let rejected: &mut openrust::routing::Route = match invalid {
                        "uri" => route.get("/{bad", || "invalid"),
                        "empty" => route.on(&[], "/", || "invalid"),
                        "unsupported" => {
                            route.on(&[Method::from_bytes(b"OTHER").unwrap()], "/", || "invalid")
                        }
                        _ => route.redirect("/source", "https://{host}.test"),
                    };
                    rejected.name("never");
                    assert_eq!(route.get_routes().len(), 1);
                    assert_eq!(route.get_routes()[0].name.as_deref(), Some("valid"));
                });
            })
            .create();
        let mut kernel = Kernel::new(app);
        assert!(
            matches!(
                kernel.bootstrap().await,
                Err(BootstrapError::RoutingFailed { .. })
            ),
            "{invalid}"
        );
    }
}
