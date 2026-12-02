use openrust::{
    foundation::{Application, BootstrapError, configuration::Routing},
    http::{Body, Method},
    routing::RoutingError,
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::TestApp,
};
use serde_json::json;

struct PackageHealthRoute;

impl ServiceProvider for PackageHealthRoute {
    fn boot<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_routes_from(app, || {
                Route::r#match(&[Method::HEAD], "/up", || async { "package" })?;
                Ok(())
            })?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn health_rejects_application_and_package_routes_on_the_same_path() {
    let mut application = TestApp::create(|builder| {
        builder.with_routing(Routing::default().health("up/").web(|| {
            Route::get("/up", || async { "application" })?;
            Ok(())
        }))
    })
    .unwrap();
    let mut package = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(PackageHealthRoute)])
            .with_routing(Routing::default().health("/up"))
    })
    .unwrap();
    for app in [&mut application, &mut package] {
        assert!(matches!(
            app.boot().await,
            Err(BootstrapError::RoutingFailed {
                source: RoutingError::ConflictingHealthRoute { uri }
            }) if uri == "/up"
        ));
    }
}

#[tokio::test]
async fn health_get_and_head_share_the_path_with_application_post() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","fallback_locale":"en"}),
                )]
                .into())
            })
            .with_routing(
                Routing::new(|_| {
                    let mut router = openrust::routing::Router::new();
                    router.post("/up", || async { "application" })?;
                    Ok(router)
                })
                .health("/up"),
            )
    })
    .unwrap();
    for method in [Method::GET, Method::HEAD, Method::POST] {
        let request = http::Request::builder()
            .method(method.clone())
            .uri("http://example.test/up")
            .body(Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_ok();
        if method == Method::POST {
            assert_eq!(response.body(), b"application");
        }
    }
}
