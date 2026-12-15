use std::sync::Arc;

use openrust::{
    contracts::http::Middleware,
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, BorrowedNext, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    testing::TestApp,
};
use serde_json::json;

struct GroupHeader(&'static str);

impl Middleware for GroupHeader {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let response = next.run(request).await;
            Ok(response.header(
                format!("x-group-{}", self.0).parse().unwrap(),
                axum::http::HeaderValue::from_static("present"),
            ))
        })
    }
}

fn catalog(router: &mut Router) -> Result<(), RoutingError> {
    router
        .prefix("/v1/")
        .prefix("/catalog/")
        .domain("example.test")
        .middleware(Arc::new(GroupHeader("outer")))
        .group(|router| {
            router.group(|router| {
                router.get("/status", || "catalog")?;
                Ok(())
            })?;
            router
                .domain("internal.example.test")
                .middleware(Arc::new(GroupHeader("inner")))
                .group(|router| {
                    router.get("/internal", || "internal")?;
                    Ok(())
                })
        })?;
    router
        .middleware(Arc::new(GroupHeader("standalone")))
        .group(|router| {
            router.get("/middle", || "standalone")?;
            Ok(())
        })?;
    router.group_with(RouteGroup::new().prefix("/legacy"), |router| {
        router.get("/status", || "legacy")?;
        Ok(())
    })?;
    router.get("/outside", || "outside")?;
    Ok(())
}

#[tokio::test]
async fn chained_groups_apply_to_http_and_artisan_without_leaking() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_routing(Routing::default().routes(catalog))
    })
    .unwrap();

    for (uri, host, body, header) in [
        (
            "/v1/catalog/status",
            "example.test",
            "catalog",
            Some("outer"),
        ),
        (
            "/v1/catalog/internal",
            "internal.example.test",
            "internal",
            Some("inner"),
        ),
        (
            "/middle",
            "unrelated.test",
            "standalone",
            Some("standalone"),
        ),
        ("/legacy/status", "unrelated.test", "legacy", None),
        ("/outside", "unrelated.test", "outside", None),
    ] {
        let request = axum::http::Request::get(format!("http://{host}{uri}"))
            .header("host", host)
            .body(Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_ok().assert_content(body);
        if body == "internal" {
            response.assert_header("x-group-outer", "present");
        }
        match header {
            Some(value) => {
                response.assert_header(&format!("x-group-{value}"), "present");
            }
            None => {
                for name in ["outer", "inner", "standalone"] {
                    response.assert_header_missing(&format!("x-group-{name}"));
                }
            }
        }
    }

    let request = axum::http::Request::get("http://example.test/v1/catalog/internal")
        .header("host", "example.test")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.call(request).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    let commands = app.artisan(["route:list", "--json"]).await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    assert!(rows.iter().any(|route| {
        route["uri"] == "v1/catalog/internal" && route["domain"] == "internal.example.test"
    }));
}

#[test]
fn failing_group_leaves_later_routes_outside_its_prefix() {
    let mut router = Router::new();
    assert!(matches!(
        router
            .prefix("/discard")
            .group(|router| router.group(|_| Err(RoutingError::MissingMethods))),
        Err(RoutingError::MissingMethods)
    ));
    router.get("/outside", || "outside").unwrap();
    assert_eq!(router.get_routes()[0].uri, "outside");
}

fn csrf_routes(router: &mut Router) -> Result<(), RoutingError> {
    use openrust::foundation::http::middleware::PreventRequestForgery;

    router
        .without_middleware::<PreventRequestForgery>()
        .prefix("/callbacks")
        .group(|router| {
            router.post("/stripe", || "stripe")?;
            router.prefix("/other").group(|router| {
                router.post("/provider", || "provider")?;
                Ok(())
            })
        })?;

    router
        .post("/single", || "single")?
        .without_middleware_type::<PreventRequestForgery>();
    router.post("/protected", || "protected")?;
    Ok(())
}

#[tokio::test]
async fn middleware_type_exclusions_are_inherited_and_remain_local() {
    let mut app = TestApp::create(|builder| {
        builder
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
            .with_routing(Routing::default().web(csrf_routes))
    })
    .unwrap();

    for (uri, result) in [
        ("/callbacks/stripe", Some("stripe")),
        ("/callbacks/other/provider", Some("provider")),
        ("/single", Some("single")),
        ("/protected", None),
    ] {
        let request = axum::http::Request::post(uri).body(Body::empty()).unwrap();
        let response = app.call(request).await.unwrap();
        if let Some(body) = result {
            response.assert_ok().assert_content(body);
        } else {
            assert_eq!(response.status().as_u16(), 403);
        }
    }

    let commands = app.artisan(["route:list", "--json", "-vv"]).await;
    commands.assert_successful();
    let rows: Vec<serde_json::Value> = serde_json::from_str(&commands.stdout).unwrap();
    for path in [
        "callbacks/stripe",
        "callbacks/other/provider",
        "single",
        "protected",
    ] {
        let row = rows.iter().find(|row| row["uri"] == path).unwrap();
        let middleware = row["middleware"].as_array().unwrap();
        assert_eq!(
            middleware
                .iter()
                .any(|name| name.as_str().unwrap().ends_with("::PreventRequestForgery")),
            path == "protected"
        );
        assert!(
            middleware
                .iter()
                .any(|name| name.as_str().unwrap().ends_with("::StartSession"))
        );
    }
}
