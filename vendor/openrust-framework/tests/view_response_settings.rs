use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::StatusCode,
    support::facades::Route,
    testing::TestApp,
    view::{View, view},
};

async fn feed() -> View {
    view("feed", ())
        .with("label", "Q3 Sales")
        .with_status(202)
        .with_header("content-type", "text/xml")
        .with_headers([
            ("content-type", "application/rss+xml"),
            ("cache-control", "no-store"),
        ])
}

#[tokio::test]
async fn view_preserves_bindings_and_overrides_wire_status_and_headers() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/feed", feed)?;
            Route::get("/bad-header-name", || {
                view("feed", ())
                    .with("label", "Fallback")
                    .with_header("invalid name", "value")
                    .with_header("content-type", "application/rss+xml")
            })?;
            Route::get("/bad-header-value", || {
                view("feed", ())
                    .with("label", "Fallback")
                    .with_header("x-example", "bad\r\nvalue")
            })?;
            Ok(())
        }))
    })
    .unwrap();

    let views = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(views.join("feed.blade.html"), "<feed>{{ $label }}</feed>").unwrap();

    app.get("/api/feed")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_header("content-type", "application/rss+xml")
        .assert_header("cache-control", "no-store")
        .assert_view_is("feed")
        .assert_see_html("<feed>Q3 Sales</feed>");

    for path in ["/api/bad-header-name", "/api/bad-header-value"] {
        app.get(path)
            .await
            .unwrap()
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_header_missing("x-example");
    }
}
