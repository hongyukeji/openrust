use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{Body, BorrowedNext, File, Request, Response, StatusCode, middleware},
    support::facades::Route,
    testing::TestApp,
};

#[middleware]
async fn suppress_body(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    next.run(request).await.with_status(StatusCode::NO_CONTENT)
}

#[tokio::test]
async fn disposable_files_remain_for_headers_and_errors_but_are_removed_after_sending() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/export", || {
                File::download("disposable.txt").delete_after_send()
            })?;
            Route::get("/suppressed", || {
                File::download("disposable.txt").delete_after_send()
            })?
            .middleware(suppress_body())?;
            Route::get("/empty", || File::download("empty.txt").delete_after_send())?;
            Ok(())
        }))
    })
    .unwrap();
    let root = app.app().base_path();
    let file = root.join("disposable.txt");
    let empty = root.join("empty.txt");
    std::fs::write(&file, "file contents").unwrap();
    std::fs::write(&empty, "").unwrap();

    let headers = app
        .call(
            http::Request::head("/api/export")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    headers.assert_ok().assert_content("");
    assert!(file.exists());

    let modified = headers.headers()["last-modified"].to_str().unwrap();
    app.call(
        http::Request::get("/api/export")
            .header("if-modified-since", modified)
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(StatusCode::NOT_MODIFIED);
    assert!(file.exists());

    app.call(
        http::Request::get("/api/export")
            .header("range", "bytes=9999-")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(StatusCode::RANGE_NOT_SATISFIABLE);
    assert!(file.exists());

    app.get("/api/suppressed")
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT)
        .assert_content("");
    assert!(file.exists());

    app.get("/api/export")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("file contents");
    assert!(!file.exists());
    app.get("/api/export")
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND);

    app.get("/api/empty")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("");
    assert!(!empty.exists());
}
