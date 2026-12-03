use std::{ffi::OsString, path::Path};

use openrust::{
    foundation::{Application, BootstrapError, configuration::Routing},
    http::StatusCode,
    routing::{RouteGroup, Router, RoutingError},
    testing::TestApp,
};
use serde_json::json;

fn duplicate_first(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/jobs/{job:uuid}", || "first")?;
    Ok(())
}

fn duplicate_second(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/jobs/{job}", || "second")?;
    Ok(())
}

fn valid(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/tickets/{id}", || "get")?;
    router.on(&[openrust::http::Method::HEAD], "/tickets/{id}", || {
        openrust::http::Response::empty(StatusCode::NO_CONTENT)
    })?;
    router.post("/tickets/{id}", || "post")?;
    router.domain("staff.example.test").group(|router| {
        router.get("/tickets/{id}", || "staff")?;
        Ok(())
    })?;
    router.group_with(RouteGroup::new().prefix("/fallback"), |router| {
        router.fallback(|| "older")?;
        router.fallback(|| "newer")?;
        Ok(())
    })?;
    Ok(())
}

fn duplicate_app(root: &Path) -> Application {
    Application::configure(root.to_path_buf())
        .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
        .with_routing(
            Routing::default()
                .routes(duplicate_first)
                .routes(duplicate_second),
        )
        .create()
        .unwrap()
}

#[tokio::test]
async fn boot_rejects_identical_methods_after_stripping_binding_fields() {
    let root = tempfile::tempdir().unwrap();
    let mut app = duplicate_app(root.path());
    let error = app.boot().await.unwrap_err();
    let BootstrapError::RoutingFailed { source } = error else {
        panic!("expected route collision: {error}");
    };
    let message = source.to_string();
    assert!(message.contains("GET"), "{message}");
    assert!(message.contains("jobs/{job}"), "{message}");
    assert!(
        message.matches("route_conflicts.rs:").count() >= 2,
        "{message}"
    );
    assert_eq!(
        duplicate_app(root.path())
            .handle_command(&[OsString::from("route:list")])
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn distinct_methods_and_domains_keep_their_own_routes() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_routing(Routing::default().routes(valid))
    })
    .unwrap();
    app.get("/tickets/1")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("get");
    let request = http::Request::get("http://staff.example.test/tickets/1")
        .header("host", "staff.example.test")
        .body(openrust::http::Body::empty())
        .unwrap();
    app.call(request)
        .await
        .unwrap()
        .assert_ok()
        .assert_content("staff");

    let request = http::Request::builder()
        .method("HEAD")
        .uri("/tickets/1")
        .body(openrust::http::Body::empty())
        .unwrap();
    app.call(request)
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT)
        .assert_content("");

    let request = http::Request::post("/tickets/1")
        .body(openrust::http::Body::empty())
        .unwrap();
    app.call(request)
        .await
        .unwrap()
        .assert_ok()
        .assert_content("post");

    app.get("/fallback/unmatched")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("newer");
}
