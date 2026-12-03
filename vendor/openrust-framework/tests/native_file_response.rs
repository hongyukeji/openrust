use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{Body, File, StatusCode},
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
        builder.with_routing(Routing::default().api(|| {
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
async fn cloned_file_builders_keep_settings_and_header_errors() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|| {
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
