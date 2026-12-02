use openrust::{
    foundation::{Application, BootstrapError, configuration::Routing},
    http::{Body, Method},
    routing::RoutingError,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Config, Route},
    },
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

struct ConfiguredRoutes;

impl ServiceProvider for ConfiguredRoutes {
    fn boot<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            Config::set("api.prefix", json!("provider-api"))?;
            self.load_routes_from(app, || {
                Route::get("/package", || async { "package" })?;
                Ok(())
            })?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn routing_configuration_reads_provider_values_and_enables_http_and_console_routes() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","fallback_locale":"en"}),
                )]
                .into())
            })
            .with_providers(vec![Box::new(ConfiguredRoutes)])
            .with_routing_config(|config| {
                assert_eq!(config.get("api.prefix"), Some(json!("provider-api")));
                Routing::default()
                    .api(|| {
                        Route::get("/probe", || async { "api" })?;
                        Ok(())
                    })
                    .commands(|| {
                        Artisan::command("probe:routing", |output| output.info("configured"))?;
                        Ok(())
                    })
                    .health("/ready")
            })
    })
    .unwrap();
    let command = app.artisan(["probe:routing"]).await;
    command.assert_successful();
    assert!(command.stdout.contains("configured"), "{}", command.stdout);
    app.get("/provider-api/probe").await.unwrap().assert_ok();
    app.get("/package").await.unwrap().assert_ok();
    app.artisan(["down"]).await.assert_successful();
    app.get("/ready").await.unwrap().assert_ok();
    app.get("/provider-api/probe")
        .await
        .unwrap()
        .assert_status(http::StatusCode::SERVICE_UNAVAILABLE);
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
