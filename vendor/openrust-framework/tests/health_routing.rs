use openrust::{
    contracts::{
        config::Repository,
        http::{Kernel as _, Middleware},
    },
    foundation::{
        Application, BootstrapError,
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::{Body, BorrowedNext, HttpError, HttpFuture, Method, Request, Response, StatusCode},
    routing::RoutingError,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Route},
    },
    testing::TestApp,
};
use serde_json::json;
use std::sync::Arc;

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
    fn config(&self, config: &dyn Repository, _: &openrust::config::Environment) -> ProviderResult {
        config.set("api.prefix", json!("provider-api"))?;
        Ok(())
    }

    fn boot<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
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
            .with_routing(|routing, config| {
                assert_eq!(config.get("api.prefix"), Some(json!("provider-api")));
                routing
                    .api(|router| {
                        router.get("/probe", || async { "api" });
                        Ok(())
                    })
                    .commands(|| {
                        Artisan::command("probe:routing", |output| output.info("configured"))?;
                        Ok(())
                    })
                    .health("/ready");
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
        builder.with_route_files(Routing::default().health("up/").web(|| {
            Route::get("/up", || async { "application" })?;
            Ok(())
        }))
    })
    .unwrap();
    let mut package = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(PackageHealthRoute)])
            .with_route_files(Routing::default().health("/up"))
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
    let failed = Application::configure_at(package.root().to_owned())
        .with_providers(vec![Box::new(PackageHealthRoute)])
        .with_route_files(Routing::default().health("/up"))
        .create();
    let mut kernel = Kernel::new(failed);
    assert!(kernel.bootstrap().await.is_err());
    let request = http::Request::get("/up").body(Body::empty()).unwrap();
    let mut request = Request::from(request);
    assert_eq!(
        kernel.handle(&mut request).await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn failed_boot_reports_the_cause_to_artisan_and_keeps_http_responses_generic() {
    const DIAGNOSTIC: &str = "fixture boot diagnostic";

    async fn fail_boot() {
        tokio::task::yield_now().await;
        panic!("{DIAGNOSTIC}");
    }

    fn failing_application(builder: ApplicationBuilder) -> ApplicationBuilder {
        builder
            .with_route_files(Routing::default().health("/ready"))
            .booted(|_| fail_boot())
    }

    let mut fixture = TestApp::create(failing_application).unwrap();
    fixture
        .artisan(["list"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("Application startup failed")
        .assert_error_output_contains("health_routing.rs:")
        .assert_error_output_contains(DIAGNOSTIC);

    let application =
        failing_application(Application::configure_at(fixture.root().to_owned())).create();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, application.into_router()).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    for (path, expected) in [
        ("/ready", StatusCode::SERVICE_UNAVAILABLE),
        ("/business", StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let response = client
            .get(format!("http://{address}{path}"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        let body = response.text().await.unwrap();
        assert!(!body.contains(DIAGNOSTIC));
        assert!(!body.contains("health_routing.rs"));
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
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
            .with_route_files(
                Routing::new(|_| {
                    let mut router = openrust::routing::Router::new();
                    router.post("/up", || async { "application" });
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

#[tokio::test]
async fn registrar_keeps_console_routes_and_typed_channels() {
    let mut app = TestApp::create(|builder| {
        builder.with_services(|services| {
            services
                .routing()
                .commands(|| {
                    Artisan::command("package:probe", |output| output.info("registered"))?;
                    Ok(())
                })
                .channels(|channels| {
                    channels.private("news", || async { true });
                });
        })
    })
    .unwrap();
    let output = app.artisan(["package:probe"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("registered"));
    let list = app.artisan(["route:list", "--json"]).await;
    list.assert_successful();
    assert!(list.stdout.contains("broadcasting/auth"), "{list:?}");
}

#[tokio::test]
async fn application_route_files_take_precedence_and_console_only_keeps_package_commands() {
    for console_only in [false, true] {
        let mut app = TestApp::create(|builder| {
            let builder = builder.with_services(|services| {
                services
                    .routing()
                    .commands(|| {
                        Artisan::command("origin", |output| output.info("package"))?;
                        Ok(())
                    })
                    .channels(|_| panic!("应用覆盖或纯命令模式不应装配扩展频道"));
            });
            if console_only {
                builder.with_console_only()
            } else {
                builder.with_routing(|routing, _| {
                    routing
                        .commands(|| {
                            Artisan::command("origin", |output| output.info("application"))?;
                            Ok(())
                        })
                        .channels(|channels| {
                            channels.private("app", || async { true });
                        });
                })
            }
        })
        .unwrap();
        let result = app.artisan(["origin"]).await;
        result.assert_successful();
        assert!(result.stdout.contains(if console_only {
            "package"
        } else {
            "application"
        }));
    }
}

struct Trace(&'static str);
impl Middleware for Trace {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let (mut parts, body) = next.run(request).await.into_parts();
            parts
                .headers
                .append("x-stage", http::HeaderValue::from_static(self.0));
            Ok(Response::from_parts(parts, body))
        })
    }
}

fn packages(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_services(|services| {
            services
                .routing()
                .api_prefix("old")
                .health("old-probe")
                .assets(
                    "sample",
                    openrust::embed!("tests/fixtures/package_assets/base"),
                )
                .api(|router| {
                    router
                        .get("/one", || "one")
                        .name("first")
                        .middleware("gate");
                });
            services
                .middleware()
                .alias("gate", Arc::new(RejectRequests))
                .api(|api| {
                    api.append(Arc::new(RejectRequests));
                })
                .append(Arc::new(Trace("one")))
                .append(Arc::new(RejectRequests));
        })
        .with_services(|services| {
            services
                .routing()
                .api_prefix("packages")
                .health("package-probe")
                .api(|router| {
                    router.get("/two", || "two").name("second");
                });
            services.middleware().append(Arc::new(Trace("two")));
        })
        .with_middleware(|middleware, _| {
            middleware
                .remove::<RejectRequests>()
                .alias("gate", Arc::new(Trace("gate")))
                .append(Arc::new(Trace("app")));
        })
}

#[tokio::test]
async fn registrar_runs_before_application_middleware_and_routes_even_with_cache() {
    let root = tempfile::tempdir().unwrap();
    let create = || {
        packages(Application::configure_at(root.path().to_owned()))
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","url":"http://localhost"}),
                )]
                .into())
            })
            .with_routing(|routing, _| {
                routing.api_prefix("v3").health("alive").api(|router| {
                    router.get("/three", || "three").name("third");
                });
            })
            .create()
    };
    for cached in [false, true] {
        if cached {
            assert_eq!(
                create()
                    .handle_command(&["route:cache".into()])
                    .await
                    .unwrap(),
                0
            );
        }
        let mut kernel = Kernel::new(create());
        kernel.bootstrap().await.unwrap();
        let app = kernel.get_application();
        assert_eq!(app.routes_are_cached(), cached);
        let names: Vec<_> = app
            .routes()
            .iter()
            .filter(|r| r.uri.starts_with("/v3/") && r.name.is_some())
            .map(|r| r.uri.as_str())
            .collect();
        assert_eq!(names, ["/v3/one", "/v3/two", "/v3/three"]);
        let kernel = Arc::new(kernel);
        let service = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap();
        for path in [
            "v3/one",
            "v3/two",
            "v3/three",
            "vendor/sample/css/site.css",
            "alive",
            "package-probe",
            "packages/one",
        ] {
            let response = client
                .get(format!("http://{address}/{path}"))
                .header("accept", "application/json")
                .send()
                .await
                .unwrap();
            if matches!(path, "package-probe" | "packages/one") {
                assert_eq!(response.status(), StatusCode::NOT_FOUND);
                continue;
            }
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            if path == "alive" {
                assert!(!response.headers().contains_key("x-stage"));
            } else if let Some(endpoint) = path.strip_prefix("v3/") {
                let trace: Vec<_> = response
                    .headers()
                    .get_all("x-stage")
                    .iter()
                    .map(|v| v.to_str().unwrap())
                    .collect();
                if endpoint == "one" {
                    assert_eq!(trace, ["gate", "app", "two", "one"]);
                } else {
                    assert_eq!(trace, ["app", "two", "one"]);
                }
                assert_eq!(response.text().await.unwrap(), endpoint);
            } else {
                assert!(response.text().await.unwrap().contains("color: navy"));
            }
        }
        server.abort();
        let _ = server.await;
    }
}

#[tokio::test]
async fn registrar_uses_last_package_defaults_and_rejects_application_conflicts() {
    let mut app = TestApp::create(packages).unwrap();
    let list = app.artisan(["route:list", "--json"]).await;
    list.assert_successful();
    assert!(
        list.stdout.contains("packages/one") && list.stdout.contains("packages/two"),
        "{list:?}"
    );
    app.get("/package-probe").await.unwrap().assert_ok();
    app.get("/old-probe").await.unwrap().assert_not_found();
    let mut conflict = TestApp::create(|builder| {
        packages(builder).with_routing(|routing, _| {
            routing.api(|router| {
                router.get("/two", || "duplicate");
            });
        })
    })
    .unwrap();
    assert!(matches!(
        conflict.boot().await,
        Err(BootstrapError::RoutingFailed { .. })
    ));
}

struct RejectRequests;

impl Middleware for RejectRequests {
    fn handle<'a>(
        &'a self,
        _: &'a mut Request,
        _: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::empty(StatusCode::FORBIDDEN)) })
    }
}

#[tokio::test]
async fn health_probes_bypass_global_middleware_only_for_get_and_head() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_middleware(|middleware, _| {
                middleware.prepend(Arc::new(RejectRequests));
            })
            .with_routing(|routing, _| {
                routing.health("/ready").web(|router| {
                    router.get("/{page}", || async { "application" });
                    Ok(())
                });
            })
    })
    .unwrap();
    for (method, path, expected) in [
        (Method::GET, "/ready", StatusCode::OK),
        (Method::HEAD, "/ready", StatusCode::OK),
        (Method::POST, "/ready", StatusCode::FORBIDDEN),
        (Method::GET, "/other", StatusCode::FORBIDDEN),
    ] {
        let head = method == Method::HEAD;
        let request = http::Request::builder()
            .method(method)
            .uri(format!("http://example.test{path}"))
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(expected);
        if head {
            assert!(response.body().is_empty());
        }
        if expected == StatusCode::OK && !head {
            assert_eq!(response.body(), br#"{"status":"up"}"#);
        }
    }
}
