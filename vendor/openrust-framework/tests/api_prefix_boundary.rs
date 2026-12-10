use std::{collections::BTreeMap, path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    config::{ConfigError, Environment},
    contracts::http::Kernel as _,
    foundation::{Application, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response},
    routing::{Router, Routing, table::CurrentRoute},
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
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    stream.write_all(format!(
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nAccept: {accept}\r\nConnection: close\r\n\r\n"
    ).as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    (headers.to_owned(), body.to_owned())
}

async fn inspect_group(request: Request) -> Value {
    let route: &CurrentRoute = request.current_route().unwrap();
    json!({"uri": route.uri(), "expects_json": request.expects_json()})
}

#[tokio::test]
async fn expects_json_uses_matched_api_route_file_with_or_without_a_prefix() {
    for prefix in ["service", ""] {
        let root = tempfile::tempdir().unwrap();
        let application = Application::configure(root.path().to_owned())
            .with_config(configuration)
            .with_routing(
                Routing::default()
                    .api_prefix(prefix)
                    .api(|router: &mut Router| {
                        router.prefix("nested").group(|router| {
                            router.get("/api-probe", inspect_group)?;
                            Ok(())
                        })
                    })
                    .web(|router: &mut Router| {
                        router.get("/web-probe", inspect_group)?;
                        Ok(())
                    })
                    .routes(|router: &mut Router| {
                        router
                            .get("/api/ungrouped-probe", inspect_group)?
                            .middleware_name("api");
                        Ok(())
                    }),
            )
            .create()
            .unwrap();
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
            let application = Application::configure(root.clone())
                .with_config(configuration)
                .with_exceptions(|exceptions| {
                    exceptions.should_render_json_when(|request, _| {
                        request.is_api_request() || request.expects_json()
                    });
                })
                .with_routing(Routing::default().api(|| {
                    Route::get("/", unauthenticated)?;
                    Route::get("/child", unauthenticated)?;
                    Ok(())
                }))
                .create()
                .unwrap();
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
async fn empty_api_prefix_does_not_classify_all_paths_as_api() {
    let root = std::env::temp_dir().join(format!("api-prefix-empty-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(".env"),
        "API_PREFIX=\nAPI_RESPONSE_ENVELOPE=true\n",
    )
    .unwrap();
    let application = Application::configure(root.clone())
        .with_config(configuration)
        .with_exceptions(|exceptions| {
            exceptions.should_render_json_when(|request, _| {
                request.is_api_request() || request.expects_json()
            });
        })
        .with_routing(Routing::default().api(|| {
            Route::get("/child", unauthenticated)?;
            Route::get("/invalid", invalid_with_session)?.middleware("web")?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for path in ["/", "/api", "/api/child"] {
        let (headers, _) = send(address, path, "text/html").await;
        assert!(headers.contains("content-type: text/html"));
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
        let mut builder = Application::configure(root.path().to_owned())
            .with_config(configuration)
            .prefers_json_responses(true)
            .with_routing(Routing::default().api(|| {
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
        let mut kernel = Kernel::new(builder.create().unwrap());
        kernel.bootstrap().await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

        for (path, status) in [("/api/child", 401), ("/api/missing", 404)] {
            for accept in ["application/json", "text/html"] {
                let (headers, body) = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    send(address, path, accept),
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
