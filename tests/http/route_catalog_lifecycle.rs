use openrust::{
    contracts::http::Kernel as _,
    foundation::{BootstrapError, configuration::Routing},
    http::{Body, StatusCode},
    routing::{Router, RoutingError},
    support::facades::Route,
    testing::{TestApp, TestResponse},
};
use serde_json::{Value, json};

#[tokio::test]
async fn booted_http_keeps_routes_available_to_artisan_and_another_kernel() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/catalog-probe", || "ready")?.name("catalog-probe")?;
                Ok(())
            }))
    })
    .unwrap();
    let before = app.artisan(["route:list", "--json", "-vv"]).await;
    before.assert_successful();
    let expected: Value = serde_json::from_str(&before.stdout).unwrap();
    assert!(
        expected
            .as_array()
            .unwrap()
            .iter()
            .any(|route| route["name"] == "catalog-probe")
    );

    app.get("/catalog-probe")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("ready");
    let mut second = app.http_kernel();
    second.bootstrap().await.unwrap();

    let after = app.artisan(["route:list", "--json", "-vv"]).await;
    after.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&after.stdout).unwrap(),
        expected
    );
    app.artisan(["route:cache"]).await.assert_successful();
    let path = app.app().get_cached_routes_path().unwrap().to_owned();
    assert!(path.is_file());
    app.artisan(["route:clear"]).await.assert_successful();
    assert!(!path.exists());
}

async fn post(app: &mut TestApp, path: &str) -> TestResponse {
    let request = axum::http::Request::post(path).body(Body::empty()).unwrap();
    app.call(request).await.unwrap()
}

fn api_routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/status", || "ready");
    Ok(())
}

#[tokio::test]
async fn route_files_append_in_order_and_apply_only_their_declared_group() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({
                            "env": "testing", "locale": "en",
                            "key": "base64:YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE="
                        }),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                    ("fixture".into(), json!({"body": "received"})),
                ]
                .into())
            })
            .with_routing(|routing, config| {
                let body = config.string("fixture.body").unwrap();
                routing
                    .web(|router| {
                        router
                            .post("/first-page", || "first-page")
                            .name("first-page");
                        Ok(())
                    })
                    .api(api_routes)
                    .api(|router: &mut Router| {
                        router.post("/first-api", || "first-api").name("first-api");
                        Ok(())
                    })
                    .routes(move |router: &mut Router| {
                        router
                            .post("/callbacks/received", move || body.clone())
                            .name("callback");
                        Ok(())
                    })
                    .web(|router| {
                        router
                            .post("/second-page", || "second-page")
                            .name("second-page");
                        Ok(())
                    })
                    .api(|router| {
                        router
                            .post("/second-api", || "second-api")
                            .name("second-api");
                        Ok(())
                    })
                    .api_prefix("/v2/internal/");
            })
    })
    .unwrap();

    for page in ["/first-page", "/second-page"] {
        assert_eq!(post(&mut app, page).await.status(), 403);
    }
    for (path, expected) in [
        ("/v2/internal/first-api", "first-api"),
        ("/v2/internal/second-api", "second-api"),
        ("/callbacks/received", "received"),
    ] {
        post(&mut app, path)
            .await
            .assert_ok()
            .assert_content(expected);
    }
    app.get("/v2/internal/status")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("ready");
    assert_eq!(
        post(&mut app, "/v2/internal/callbacks/received")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let output = app
        .artisan(["route:list", "--json", "--sort=definition"])
        .await;
    output.assert_successful();
    let rows: Vec<Value> = serde_json::from_str(&output.stdout).unwrap();
    let routes: Vec<_> = rows
        .iter()
        .filter_map(|route| {
            let name = route["name"].as_str()?;
            [
                "first-page",
                "first-api",
                "callback",
                "second-page",
                "second-api",
            ]
            .contains(&name)
            .then(|| (name, route["middleware"][0].as_str()))
        })
        .collect();
    assert_eq!(
        routes,
        [
            ("first-page", Some("web")),
            ("first-api", Some("api")),
            ("callback", None),
            ("second-page", Some("web")),
            ("second-api", Some("api")),
        ]
    );
}

#[tokio::test]
async fn a_failing_route_file_stops_later_route_registration() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(
            Routing::default()
                .routes(|| Err(RoutingError::MissingMethods))
                .web(|| panic!("route registration must stop on error")),
        )
    })
    .unwrap();
    assert!(matches!(
        app.boot().await,
        Err(BootstrapError::RoutingFailed {
            source: RoutingError::MissingMethods,
        })
    ));
}

async fn shared_handler() -> &'static str {
    "shared"
}

async fn replacement_handler() -> &'static str {
    "replacement"
}

async fn fallback_handler() -> &'static str {
    "fallback"
}

#[tokio::test]
async fn application_exposes_the_same_active_routes_by_handler_identity() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.fallback(fallback_handler);
                router.post("/overlap", shared_handler);
                router.get("/second", shared_handler);
                router.get("/overlap", replacement_handler);
                Ok(())
            }))
    })
    .unwrap();

    assert!(app.app().routes().is_empty());
    app.boot().await.unwrap();
    let table = app.app().routes();
    assert_eq!(
        table.len(),
        5 + usize::from(cfg!(feature = "sanctum")),
        "{:?}",
        table
            .iter()
            .map(|route| (&route.methods, &route.uri))
            .collect::<Vec<_>>()
    );
    assert!(table.iter().any(|route| route.uri == "/_workflow/resume"));
    let fallback = table.iter().last().unwrap();
    assert_eq!(fallback.uri, "/{fallbackPlaceholder}");
    assert_eq!(fallback.methods, ["GET", "HEAD"]);
    assert_eq!(
        table
            .handled_by(shared_handler)
            .map(|info| (info.uri.as_str(), info.methods.join("|")))
            .collect::<Vec<_>>(),
        [
            ("/overlap", "POST".to_owned()),
            ("/second", "GET|HEAD".to_owned())
        ]
    );
    assert_eq!(table.handled_by(replacement_handler).count(), 1);

    for (method, path, body) in [
        ("POST", "/overlap", "shared"),
        ("GET", "/overlap", "replacement"),
        ("GET", "/second", "shared"),
        ("GET", "/not-registered", "fallback"),
    ] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        app.call(request)
            .await
            .unwrap()
            .assert_ok()
            .assert_content(body);
    }

    let commands = app
        .artisan(["route:list", "--json", "--sort=definition"])
        .await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    assert_eq!(rows.len(), app.app().routes().len());
    assert_eq!(rows[0]["uri"], "{fallbackPlaceholder}");
    assert_eq!(rows[0]["method"], "GET|HEAD");
    assert!(rows.iter().any(|row| {
        row["uri"] == "overlap"
            && row["method"] == "GET|HEAD"
            && row["action"]
                .as_str()
                .unwrap()
                .ends_with("::replacement_handler")
    }));
}
