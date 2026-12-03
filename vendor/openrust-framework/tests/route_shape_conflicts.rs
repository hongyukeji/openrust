use openrust::{
    foundation::{Application, configuration::Routing},
    routing::{RouteGroup, Router, RoutingError},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

fn same_method(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/users/{id}", || "first")?;
    router.get("/users/{name}", || "second")?;
    Ok(())
}

fn different_methods(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/exports/{year?}/{month?}", || "first")?;
    router.post("/exports/{number}", || "second")?;
    Ok(())
}

fn valid(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/reports/{id}", || "report")?;
    router.post("/reports/{id}", || "saved")?;
    router.get("/reports/published", || "published")?;
    router.group_with(RouteGroup::new().domain("staff.example.test"), |router| {
        router.get("/reports/{slug}", || "staff report")?;
        Ok(())
    })?;
    router
        .get("/entries/{number}", || "number")?
        .where_number("number")?;
    router
        .get("/entries/{word}", || "word")?
        .where_alpha("word")?;
    router.get("/assets/{*asset}", || "asset")?;
    router.get("/assets/{name}", || "name")?;
    router.get("/files/{id}.json", || "read JSON")?;
    router.get("/files/{name}.json", || "other JSON")?;
    router.get("/posts/{locale?}/recent", || "recent posts")?;
    router.get("/posts/{lang?}/recent", || "other recent posts")?;
    Ok(())
}

#[tokio::test]
async fn same_shape_conflicts_fail_at_boot_even_for_different_methods() {
    let root = tempfile::tempdir().unwrap();
    for (routes, first, second) in [
        (
            same_method as fn(&mut Router) -> Result<(), RoutingError>,
            "/users/{id}",
            "/users/{name}",
        ),
        (different_methods, "/exports/{year}", "/exports/{number}"),
    ] {
        let mut app = Application::configure(root.path().to_path_buf())
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_routing(Routing::default().routes(routes))
            .create()
            .unwrap();
        let error = app.boot().await.unwrap_err().to_string();
        assert!(error.contains(first), "{error}");
        assert!(error.contains(second), "{error}");
        assert_eq!(
            error.matches("route_shape_conflicts.rs:").count(),
            2,
            "{error}"
        );
    }
}

#[tokio::test]
async fn paths_with_the_same_name_disjoint_hosts_or_distinct_matchers_can_coexist() {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            .with_routing(Routing::default().routes(valid))
    })
    .unwrap();
    let app = fixture.app();
    for (path, content) in [
        ("/reports/42", "report"),
        ("/reports/published", "published"),
        ("/entries/42", "number"),
        ("/entries/latest", "word"),
        ("/assets/image", "name"),
        ("/assets/images/new.png", "asset"),
        ("/files/report.json", "read JSON"),
        ("/posts/en/recent", "recent posts"),
    ] {
        let response = MakesHttpRequests::get(app, path).await;
        assert_eq!(response.status().as_u16(), 200, "{path}");
        response.assert_content(content);
    }
    MakesHttpRequests::post(app, "/reports/42")
        .await
        .assert_ok()
        .assert_content("saved");
    MakesHttpRequests::get(app, "http://staff.example.test/reports/42")
        .header("host", "staff.example.test")
        .await
        .assert_ok()
        .assert_content("staff report");
}
