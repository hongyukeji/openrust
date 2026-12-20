use std::{collections::BTreeMap, path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    config::{ConfigError, Environment},
    contracts::http::Kernel as _,
    foundation::configuration::Routing,
    foundation::{Application, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response},
    routing::{Router, table::CurrentRoute},
    support::facades::Route,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

fn configuration(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok(BTreeMap::from([
        (
            "session".into(),
            json!({"driver":"array","cookie":"prefix_session"}),
        ),
        (
            "app".into(),
            json!({"locale":"en","debug":false,"key":"a".repeat(32)}),
        ),
        (
            "api".into(),
            json!({
                "prefix": env.get_utf8("API_PREFIX")?.unwrap_or("api"),
            }),
        ),
    ]))
}

fn unauthenticated(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Err(HttpError::Unauthenticated) })
}

fn invalid_with_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        request.session()?;
        let errors = openrust::support::MessageBag::new([("email", ["Email is required."])]);
        Err(HttpError::Validation(Box::new(
            openrust::validation::ValidationException::new(errors),
        )))
    })
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body) = incoming.into_parts();
    let mut request = Request::from_parts(parts, body);
    let (parts, body) = kernel.handle(&mut request).await.into_parts();
    axum::response::Response::from_parts(parts, body)
}

async fn send(address: std::net::SocketAddr, path: &str, accept: &str) -> (String, String) {
    send_method(address, "GET", path, accept).await
}

async fn send_method(
    address: std::net::SocketAddr,
    method: &str,
    path: &str,
    accept: &str,
) -> (String, String) {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    stream.write_all(format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nAccept: {accept}\r\nSec-Fetch-Site: cross-site\r\nConnection: close\r\n\r\n"
    ).as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    (headers.to_owned(), body.to_owned())
}

#[test]
fn request_span_names_use_effective_methods_and_route_templates() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "request_span_subscriber_fixture"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn request_span_subscriber_fixture() {
    use openrust::{
        contracts::http::Middleware,
        http::{BorrowedNext, Method},
    };
    use std::{fmt::Debug, sync::Mutex};
    use tracing::{
        Event, Instrument as _, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    struct TracedMiddleware;

    impl Middleware for TracedMiddleware {
        fn handle<'a>(
            &'a self,
            request: &'a mut Request,
            next: BorrowedNext<'a>,
        ) -> HttpFuture<'a, Result<Response, HttpError>> {
            Box::pin(async move {
                Ok(next
                    .run(request)
                    .instrument(tracing::info_span!("application middleware"))
                    .await)
            })
        }
    }

    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let application = Application::configure_at(root.path().to_owned())
        .with_config(configuration)
        .with_middleware(|middleware, _| {
            middleware.append(Arc::new(TracedMiddleware));
        })
        .with_route_files(
            Routing::default()
                .api_prefix("api")
                .api(|router: &mut Router| {
                    router.get("/orders/{order}", || "read");
                    router.delete("/orders/{order}", || "deleted");
                    router.r#match(
                        &[Method::from_bytes(b"PROPFIND").unwrap()],
                        "/orders/{order}",
                        || "properties",
                    )?;
                    Ok(())
                }),
        )
        .create();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let order_url = format!("http://{address}/api/orders/sensitive-order?token=sensitive-query");
    let cases = [
        (
            client.get(&order_url),
            "GET /api/orders/{order}",
            200,
            Some("/api/orders/{order}"),
        ),
        (
            client
                .post(&order_url)
                .header("content-type", "application/x-www-form-urlencoded")
                .body("_method=delete"),
            "DELETE /api/orders/{order}",
            200,
            Some("/api/orders/{order}"),
        ),
        (
            client.request(Method::from_bytes(b"PROPFIND").unwrap(), &order_url),
            "HTTP /api/orders/{order}",
            200,
            Some("/api/orders/{order}"),
        ),
        (client.post(&order_url), "POST", 405, None),
        (
            client.get(format!("http://{address}/api/sensitive-missing")),
            "GET /api/{fallbackPlaceholder?}",
            404,
            Some("/api/{fallbackPlaceholder?}"),
        ),
        (
            client.post(format!("http://{address}/api/sensitive-missing")),
            "POST",
            404,
            None,
        ),
    ];
    for (request, _, status, _) in &cases {
        let response = request.try_clone().unwrap().send().await.unwrap();
        assert_eq!(response.status().as_u16(), *status);
        response.bytes().await.unwrap();
    }
    server.abort();
    let _ = server.await;

    let spans = spans.0.lock().unwrap();
    let requests = spans
        .iter()
        .filter(|span| span.0.contains_key("sentry.op"))
        .collect::<Vec<_>>();
    assert_eq!(requests.len(), cases.len());
    for (span, (_, name, status, route)) in requests.into_iter().zip(cases) {
        let fields = &span.0;
        assert_eq!(fields["sentry.op"], "http.server");
        assert_eq!(fields["sentry.name"], name);
        assert_eq!(fields["http.response.status_code"], status.to_string());
        assert_eq!(fields.get("http.route").map(String::as_str), route);
        assert_eq!(fields.get("url.path").map(String::as_str), route);
        assert!(fields.values().all(|value| !value.contains("sensitive-")));
    }
}

#[tokio::test]
async fn fallbacks_and_refused_api_methods_use_the_registered_route_group() {
    for explicit in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let application = Application::configure_at(root.path().to_owned())
            .with_config(configuration)
            .with_route_files(
                Routing::default()
                    .api_prefix("service/v2")
                    .web(|| {
                        Route::fallback(|| "web fallback")?;
                        Ok(())
                    })
                    .api(move || {
                        Route::get("/version", || "api version")?;
                        if explicit {
                            Route::fallback(|| "custom API fallback")?;
                        }
                        Ok(())
                    }),
            )
            .create();
        let mut kernel = Kernel::new(application);
        kernel.bootstrap().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

        let (headers, body) = send_method(address, "POST", "/missing", "text/html").await;
        assert!(headers.starts_with("HTTP/1.1 404 "), "{headers}");
        assert!(!headers.contains("set-cookie:"), "{headers}");
        assert!(!body.contains("web fallback"), "{body}");
        let (headers, body) = send_method(address, "HEAD", "/missing", "text/html").await;
        assert!(headers.starts_with("HTTP/1.1 200 "), "{headers}");
        assert!(body.is_empty(), "{body}");

        for path in ["/service/v2", "/service/v2/missing/deep"] {
            let (headers, _) = send_method(address, "POST", path, "text/html").await;
            assert!(headers.starts_with("HTTP/1.1 404 "), "{headers}");
            assert!(
                headers.contains("content-type: application/json"),
                "{headers}"
            );
            assert!(!headers.contains("set-cookie:"), "{headers}");
            let (headers, body) = send(address, path, "text/html").await;
            if explicit {
                assert!(headers.starts_with("HTTP/1.1 200 "), "{headers}");
                assert_eq!(body, "custom API fallback");
            } else {
                assert!(headers.starts_with("HTTP/1.1 404 "), "{headers}");
                assert!(
                    headers.contains("content-type: application/json"),
                    "{headers}"
                );
            }
        }
        let (headers, _) = send_method(address, "POST", "/service/v2/version", "text/html").await;
        assert!(headers.starts_with("HTTP/1.1 405 "), "{headers}");
        assert!(
            headers.contains("content-type: application/json"),
            "{headers}"
        );
        assert!(headers.contains("allow: GET, HEAD"), "{headers}");
        server.abort();
        let _ = server.await;
    }
}

async fn inspect_group(request: Request) -> Value {
    let route: &CurrentRoute = request.current_route().unwrap();
    json!({"uri": route.uri(), "expects_json": request.expects_json()})
}

#[tokio::test]
async fn expects_json_uses_matched_api_route_file_with_or_without_a_prefix() {
    for prefix in ["service", ""] {
        let root = tempfile::tempdir().unwrap();
        let application = Application::configure_at(root.path().to_owned())
            .with_config(configuration)
            .with_route_files(
                Routing::default()
                    .api_prefix(prefix)
                    .web(move |router: &mut Router| {
                        router.get("/web-probe", inspect_group);
                        let path = format!("/{prefix}/nested/api-probe");
                        router.put(&format!("/{}", path.trim_start_matches('/')), || "web");
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.prefix("nested").try_group(|router| {
                            router.get("/api-probe", inspect_group);
                            Ok(())
                        })
                    })
                    .routes(|router: &mut Router| {
                        router
                            .get("/api/ungrouped-probe", inspect_group)
                            .middleware_name("api");
                        Ok(())
                    }),
            )
            .create();
        let mut kernel = Kernel::new(application);
        kernel.bootstrap().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let api_uri = format!("/{prefix}/nested/api-probe");
        let api_uri = format!("/{}", api_uri.trim_start_matches('/'));
        for (path, expected) in [
            (api_uri.as_str(), true),
            ("/web-probe", false),
            ("/api/ungrouped-probe", false),
        ] {
            let (headers, body) = send(address, path, "text/html").await;
            assert!(headers.starts_with("HTTP/1.1 200 "), "{headers}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap(),
                json!({"uri": path, "expects_json": expected})
            );
        }
        let (headers, _) = send_method(address, "POST", &api_uri, "text/html").await;
        assert!(headers.starts_with("HTTP/1.1 405 "), "{headers}");
        assert!(
            headers.contains("content-type: application/json"),
            "{headers}"
        );
        assert!(headers.contains("allow: GET, HEAD, PUT"), "{headers}");
        server.abort();
        let _ = server.await;
    }
}

#[tokio::test]
async fn exact_api_prefix_and_children_render_api_results() {
    for prefix in ["api", "api/admin"] {
        for enabled in [false, true] {
            let root = std::env::temp_dir().join(format!(
                "api-prefix-boundary-{}-{}-{enabled}",
                std::process::id(),
                prefix.replace('/', "-")
            ));
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(
                root.join(".env"),
                format!("API_PREFIX={prefix}\nAPI_RESPONSE_ENVELOPE={enabled}\n"),
            )
            .unwrap();
            let application = Application::configure_at(root.clone())
                .with_config(configuration)
                .with_exceptions(|exceptions| {
                    exceptions.should_render_json_when(|request, _| {
                        request.is_api_request() || request.expects_json()
                    });
                })
                .with_route_files(Routing::default().api(|| {
                    Route::get("/", unauthenticated)?;
                    Route::get("/child", unauthenticated)?;
                    Ok(())
                }))
                .create();
            let mut kernel = Kernel::new(application);
            kernel.bootstrap().await.unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let service = transport.with_state(Arc::new(kernel)).into_make_service();
            let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

            for path in [format!("/{prefix}"), format!("/{prefix}/child")] {
                let (headers, body) = send(address, &path, "text/html").await;
                assert!(headers.starts_with("HTTP/1.1 401 "), "{headers}");
                assert!(
                    headers.contains("content-type: application/json"),
                    "{headers}"
                );
                let value: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    value,
                    json!({"success":false,"code":"unauthenticated","message":"Unauthenticated."})
                );
            }
            for path in [format!("/{prefix}/missing"), format!("/{prefix}?query=1")] {
                let (headers, body) = send(address, &path, "text/html").await;
                assert!(headers.contains("content-type: application/json"));
                let value: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(value["success"], false);
            }
            for path in [format!("/{prefix}x"), format!("/other/{prefix}")] {
                let (headers, _) = send(address, &path, "text/html").await;
                assert!(headers.starts_with("HTTP/1.1 404 "));
                assert!(headers.contains("content-type: text/html"), "{headers}");
            }
            let (headers, body) = send(address, "/outside", "application/json").await;
            assert!(headers.contains("content-type: application/json"));
            let value: Value = serde_json::from_str(&body).unwrap();
            assert!(value.get("success").is_none());
            server.abort();
            let _ = server.await;
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}

#[tokio::test]
async fn empty_api_prefix_registers_an_api_fallback_without_path_heuristics() {
    let root = std::env::temp_dir().join(format!("api-prefix-empty-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(".env"),
        "API_PREFIX=\nAPI_RESPONSE_ENVELOPE=true\n",
    )
    .unwrap();
    let application = Application::configure_at(root.clone())
        .with_config(configuration)
        .with_exceptions(|exceptions| {
            exceptions.should_render_json_when(|request, _| {
                request.is_api_request() || request.expects_json()
            });
        })
        .with_route_files(Routing::default().api(|| {
            Route::get("/child", unauthenticated)?;
            Route::get("/invalid", invalid_with_session)?.middleware("web")?;
            Ok(())
        }))
        .create();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for path in ["/", "/api", "/api/child"] {
        let (headers, _) = send(address, path, "text/html").await;
        assert!(
            headers.contains("content-type: application/json"),
            "{headers}"
        );
    }
    let (headers, body) = send(address, "/child", "text/html").await;
    assert!(headers.starts_with("HTTP/1.1 401"));
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"success":false,"code":"unauthenticated","message":"Unauthenticated."})
    );
    let (headers, body) = send(address, "/invalid", "text/html").await;
    assert!(headers.starts_with("HTTP/1.1 422 "), "{headers}");
    assert!(
        headers.contains("content-type: application/json"),
        "{headers}"
    );
    assert!(headers.contains("set-cookie: prefix_session="), "{headers}");
    assert!(!headers.contains("location:"), "{headers}");
    let value: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(value["success"], false);
    assert_eq!(value["code"], "validation_failed");
    assert_eq!(value["errors"]["email"], json!(["Email is required."]));
    server.abort();
    let _ = server.await;
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn explicit_exception_representation_is_respected_on_matched_and_missing_api_routes() {
    for explicit in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut builder = Application::configure_at(root.path().to_owned())
            .with_config(configuration)
            .prefers_json_responses(true)
            .with_route_files(Routing::default().api(|| {
                Route::get("/child", unauthenticated)?;
                Route::get("/invalid", invalid_with_session)?.middleware("web")?;
                Ok(())
            }));
        if explicit {
            builder = builder.with_exceptions(|exceptions| {
                exceptions.should_render_json_when(|request, _| {
                    request.try_header("accept").ok().flatten() == Some("application/json")
                });
            });
        }
        let mut kernel = Kernel::new(builder.create());
        kernel.bootstrap().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

        for (method, path, status) in [
            ("GET", "/api/child", 401),
            ("GET", "/api/missing", 404),
            ("POST", "/api/missing", 404),
            ("POST", "/api/child", 405),
        ] {
            for accept in ["application/json", "text/html"] {
                let (headers, body) = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    send_method(address, method, path, accept),
                )
                .await
                .unwrap();
                assert!(
                    headers.starts_with(&format!("HTTP/1.1 {status} ")),
                    "{headers}"
                );
                let json = !explicit || accept == "application/json";
                if json {
                    assert!(
                        headers.contains("content-type: application/json"),
                        "{headers}"
                    );
                    let payload: Value = serde_json::from_str(&body).unwrap();
                    assert_eq!(payload["success"], false);
                } else {
                    assert!(headers.contains("content-type: text/html"), "{headers}");
                    assert!(serde_json::from_str::<Value>(&body).is_err());
                }
            }
        }
        let (headers, body) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            send(address, "/api/invalid", "text/html"),
        )
        .await
        .unwrap();
        assert!(headers.contains("set-cookie: prefix_session="), "{headers}");
        if explicit {
            assert!(headers.starts_with("HTTP/1.1 302 "), "{headers}");
            assert!(headers.contains("location: /"), "{headers}");
        } else {
            assert!(headers.starts_with("HTTP/1.1 422 "), "{headers}");
            assert_eq!(
                serde_json::from_str::<Value>(&body).unwrap()["code"],
                "validation_failed"
            );
        }
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}
