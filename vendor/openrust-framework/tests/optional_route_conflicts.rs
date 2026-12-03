use openrust::{
    foundation::{Application, BootstrapError, configuration::Routing},
    http::{Body, Request},
    routing::{RouteGroup, Router, RoutingError},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

fn duplicate(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/reports/{year?}/{month?}", || "optional report")?;
    router.get("/reports/{year}", || "specific report")?;
    Ok(())
}

fn duplicate_root(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/{page?}", || "optional page")?;
    router.get("/", || "root")?;
    Ok(())
}

fn valid(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/reports/{year?}/{month?}", || "report")?;
    router.post("/reports/{year}", || "save")?;
    router.get("/mixed/{lang?}/page", || "middle segment")?;
    router.get("/mixed/page", || "literal")?;
    router.get("/up/{tail?}", || "optional health path")?;
    router.group_with(RouteGroup::new().domain("staff.example.test"), |router| {
        router.get("/reports/{year}", || "staff report")?;
        Ok(())
    })?;
    Ok(())
}

#[tokio::test]
async fn detects_a_path_shared_by_trailing_optional_and_required_routes() {
    let root = tempfile::tempdir().unwrap();
    for (routes, path) in [
        (
            duplicate as fn(&mut Router) -> Result<(), RoutingError>,
            "/reports/{year}",
        ),
        (duplicate_root, "/"),
    ] {
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_routing(Routing::default().routes(routes))
            .create()
            .unwrap();
        let BootstrapError::RoutingFailed { source } = app.boot().await.unwrap_err() else {
            panic!("expected route registration error");
        };
        assert!(
            matches!(source, RoutingError::DuplicateRoute { method, uri, .. }
            if method == "GET" && uri == path)
        );
    }
}

#[tokio::test]
async fn distinct_methods_and_domains_can_use_an_expanded_path() {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_routing(Routing::default().routes(valid).health("/up"))
    })
    .unwrap();
    let app = fixture.app();
    for path in [
        "/reports",
        "/reports/2026",
        "/reports/2026/12",
        "/reports/2026%2Fwest",
    ] {
        MakesHttpRequests::get(app, path)
            .await
            .assert_ok()
            .assert_content("report");
    }
    MakesHttpRequests::post(app, "/reports/2026")
        .await
        .assert_ok()
        .assert_content("save");
    MakesHttpRequests::patch(app, "/reports/2026")
        .await
        .assert_status(405)
        .assert_header("allow", "GET, HEAD, POST");
    MakesHttpRequests::get(app, "/mixed/page")
        .await
        .assert_ok()
        .assert_content("literal");
    MakesHttpRequests::get(app, "/mixed/en/page")
        .await
        .assert_ok()
        .assert_content("middle segment");
    MakesHttpRequests::get(app, "/up").await.assert_ok();
    MakesHttpRequests::get(app, "/up/extra")
        .await
        .assert_ok()
        .assert_content("optional health path");
    MakesHttpRequests::get(app, "http://staff.example.test/reports/2026")
        .header("host", "staff.example.test")
        .await
        .assert_ok()
        .assert_content("staff report");
}

#[tokio::test]
async fn standalone_router_preserves_required_route_priority_for_the_same_method() {
    let mut router = Router::new();
    router
        .get("/reports/{year?}/{month?}", || "optional report")
        .unwrap();
    router.get("/reports/{year}", || "specific report").unwrap();
    let mut request = Request::from(
        axum::http::Request::get("/reports/2026")
            .body(Body::empty())
            .unwrap(),
    );
    let (_, body) = router.dispatch(&mut request).await.unwrap().into_parts();
    assert_eq!(
        axum::body::to_bytes(body, 64).await.unwrap(),
        "specific report"
    );
}
