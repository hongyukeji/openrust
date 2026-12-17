use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{Body, Download, File, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};

fn request(method: &str, path: &str, header: &str, value: &str) -> http::Request<Body> {
    http::Request::builder()
        .method(method)
        .uri(path)
        .header(header, value)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn typed_file_serves_application_relative_files_conditions_ranges_and_missing_paths() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/file", || File::new("private/notes.txt"))?;
            Route::get("/attachment", || {
                File::download("private/notes.txt")
                    .name("Résumé.txt")
                    .content_type("application/octet-stream")
                    .with_headers([("cache-control", "private, no-store")])
            })?;
            Route::get("/missing-file", || File::new("private/missing.txt"))?;
            Route::get("/not-a-file", || File::new("private"))?;
            Ok(())
        }))
    })
    .unwrap();
    let dir = app.app().base_path().join("private");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), b"0123456789").unwrap();

    let full = app.get("/api/file").await.unwrap();
    full.assert_ok()
        .assert_content("0123456789")
        .assert_header("content-type", "text/plain")
        .assert_header("accept-ranges", "bytes")
        .assert_header_missing("content-disposition");
    let modified = full.headers()["last-modified"].to_str().unwrap();

    for (name, date, status) in [
        ("if-modified-since", modified, StatusCode::NOT_MODIFIED),
        (
            "if-unmodified-since",
            "Thu, 01 Jan 1970 00:00:00 GMT",
            StatusCode::PRECONDITION_FAILED,
        ),
    ] {
        app.call(request("GET", "/api/file", name, date))
            .await
            .unwrap()
            .assert_status(status)
            .assert_content("");
    }

    let selection = ("range", "bytes=2-4");
    app.call(request("GET", "/api/file", selection.0, selection.1))
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 2-4/10")
        .assert_content("234");

    app.call(request("HEAD", "/api/file", selection.0, selection.1))
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 2-4/10")
        .assert_content("");

    app.call(request("GET", "/api/file", "range", "bytes=0-1,3-4"))
        .await
        .unwrap()
        .assert_status(StatusCode::RANGE_NOT_SATISFIABLE)
        .assert_header("content-range", "bytes */10")
        .assert_content("");

    app.get("/api/attachment")
        .await
        .unwrap()
        .assert_ok()
        .assert_download("Résumé.txt")
        .assert_header("content-type", "application/octet-stream")
        .assert_header("cache-control", "private, no-store");
    for path in ["/api/missing-file", "/api/not-a-file"] {
        app.get(path)
            .await
            .unwrap()
            .assert_status(StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn attachment_headers_match_across_generated_local_and_storage_files() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let config = serde_json::json!({
                    "default":"local",
                    "disks":{"local":{"driver":"local","root":"private"}}
                });
                Ok([("filesystems".into(), config)].into())
            })
            .with_route_files(Routing::default().api(|| {
                for (kind, name) in [
                    ("ascii", "report.txt"),
                    ("special", "Résumé.txt"),
                    ("control", "report\r\nX-Test: 1.txt"),
                    ("custom", "ignored.txt"),
                ] {
                    for source in ["generated", "local", "storage"] {
                        Route::get(&format!("/{source}/{kind}"), move || async move {
                            let mut response = match source {
                                "generated" => Response::new(Download::new(name, "ready")),
                                "local" => {
                                    Response::new(File::download("private/report.txt").name(name))
                                }
                                _ => Response::new(
                                    openrust::storage::download("report.txt")?.name(name),
                                ),
                            };
                            if kind == "custom" {
                                response = response.header(
                                    http::header::CONTENT_DISPOSITION,
                                    http::HeaderValue::from_static("inline; filename=chosen.txt"),
                                );
                            }
                            Ok::<_, openrust::Error>(response)
                        })?;
                    }
                }
                Ok(())
            }))
    })
    .unwrap();
    let root = app.app().base_path().join("private");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("report.txt"), "ready").unwrap();
    for source in ["generated", "local", "storage"] {
        for (kind, expected) in [
            ("ascii", r#"attachment; filename="report.txt""#),
            (
                "special",
                r#"attachment; filename="Resume.txt"; filename*=UTF-8''R%C3%A9sum%C3%A9.txt"#,
            ),
            (
                "control",
                r#"attachment; filename="report__X-Test: 1.txt"; filename*=UTF-8''report%0D%0AX-Test%3A%201.txt"#,
            ),
            ("custom", "inline; filename=chosen.txt"),
        ] {
            let response = app.get(&format!("/api/{source}/{kind}")).await.unwrap();
            response
                .assert_ok()
                .assert_content("ready")
                .assert_header("content-disposition", expected)
                .assert_header_missing("x-test");
            assert_eq!(
                response
                    .headers()
                    .get_all("content-disposition")
                    .iter()
                    .count(),
                1
            );
        }
    }
}

#[tokio::test]
async fn cloned_file_builders_keep_settings_and_header_errors() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            let report = File::download("report.txt").with_header("cache-control", "no-store");
            let named = report.clone().name("duplicate.txt");
            let invalid = report.clone().with_header("not a header", "discarded");
            assert!(format!("{invalid:?}").contains("File"));
            Route::get("/report", move || report.clone())?;
            Route::get("/duplicate", move || named.clone())?;
            Route::get("/invalid", move || invalid.clone())?;
            Ok(())
        }))
    })
    .unwrap();
    std::fs::write(app.app().base_path().join("report.txt"), "ready").unwrap();

    for (path, filename) in [
        ("/api/report", "report.txt"),
        ("/api/duplicate", "duplicate.txt"),
    ] {
        app.get(path)
            .await
            .unwrap()
            .assert_ok()
            .assert_content("ready")
            .assert_download(filename)
            .assert_header("cache-control", "no-store");
    }
    app.get("/api/invalid")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn native_response_can_compose_a_file_before_the_http_boundary_opens_it() {
    use openrust::{
        contracts::http::Middleware,
        http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
        support::facades::App,
    };
    use std::sync::Arc;

    struct FileMiddleware;

    impl Middleware for FileMiddleware {
        fn handle<'a>(
            &'a self,
            request: &'a mut Request,
            next: BorrowedNext<'a>,
        ) -> HttpFuture<'a, Result<Response, HttpError>> {
            Box::pin(async move {
                let mut response = next.run(request).await;
                if request.uri().path() == "/api/replaced-file" {
                    response.set_content("replacement");
                }
                Ok(response.with_header("x-file-middleware", "seen"))
            })
        }
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_middleware(|middleware, _| {
                middleware.append(Arc::new(FileMiddleware));
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/late-file", || async {
                    let response = Response::new((StatusCode::ACCEPTED, File::new("late.txt")))
                        .with_header("cache-control", "no-store")
                        .with_header("content-encoding", "gzip")
                        .with_header("content-length", "999");
                    let path = App::base_path("late.txt").unwrap();
                    tokio::fs::write(path, b"late content").await.unwrap();
                    response
                })?;
                Route::get("/file-error-page", || {
                    Response::new((StatusCode::NOT_FOUND, File::new("late.txt")))
                })?;
                Route::get("/replaced-file", || Response::new(File::new("absent.txt")))?;
                Route::get("/moved-file", || Response::new(File::new("absent.txt")))?;
                Ok(())
            }))
    })
    .unwrap();

    app.get("/api/late-file")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_header("cache-control", "no-store")
        .assert_header_missing("content-encoding")
        .assert_header("content-length", "12")
        .assert_content("late content");
    app.call(request("GET", "/api/late-file", "range", "bytes=0-3"))
        .await
        .unwrap()
        .assert_status(StatusCode::PARTIAL_CONTENT)
        .assert_header("content-range", "bytes 0-3/12")
        .assert_content("late");
    app.get("/api/file-error-page")
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND)
        .assert_content("late content");
    app.get("/api/replaced-file")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("replacement");
    app.get("/api/moved-file")
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND)
        .assert_header("x-file-middleware", "seen");
}

#[tokio::test]
async fn tower_layers_receive_prepared_files_and_rendered_file_errors() {
    use openrust::http::{Response, layer};

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            let stamp = axum::middleware::from_fn(
                |request: axum::extract::Request, next: axum::middleware::Next| async move {
                    let mut response = next.run(request).await;
                    let status = http::HeaderValue::from(response.status().as_u16());
                    response.headers_mut().insert("x-layer-status", status);
                    response
                },
            );
            Route::get("/report", || File::download("report.txt"))?
                .middleware(layer(stamp.clone()))?;
            Route::get("/missing", || {
                Response::new(File::new("missing.txt")).with_header("x-file", "kept")
            })?
            .middleware(layer(stamp.clone()))?;
            Route::get("/disposable", || {
                File::download("disposable.txt").delete_after_send()
            })?
            .middleware(layer(stamp))?;
            Ok(())
        }))
    })
    .unwrap();
    let base = app.app().base_path().to_owned();
    std::fs::write(base.join("report.txt"), "0123456789").unwrap();
    let disposable = base.join("disposable.txt");
    std::fs::write(&disposable, "disposable").unwrap();

    app.get("/api/report")
        .await
        .unwrap()
        .assert_ok()
        .assert_download("report.txt")
        .assert_header("x-layer-status", "200")
        .assert_content("0123456789");
    for (method, content) in [("GET", "234"), ("HEAD", "")] {
        app.call(request(method, "/api/report", "range", "bytes=2-4"))
            .await
            .unwrap()
            .assert_status(StatusCode::PARTIAL_CONTENT)
            .assert_header("x-layer-status", "206")
            .assert_header("content-range", "bytes 2-4/10")
            .assert_header("content-length", "3")
            .assert_content(content);
    }
    app.get("/api/missing")
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND)
        .assert_header("x-layer-status", "404")
        .assert_header("x-file", "kept");
    app.get("/api/disposable")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("disposable");
    assert!(!disposable.exists());
}
