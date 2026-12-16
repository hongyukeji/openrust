use openrust::{
    contracts::foundation::Application as _, foundation::configuration::Routing, http::Html,
    support::facades::Route, testing::TestApp, view::view,
};

#[tokio::test]
async fn html_responses_and_blade_only_emit_explicitly_trusted_markup() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/markup", || Html::raw("<strong>Sent</strong>"))?;
            Route::get("/view", || {
                view("report", ())
                    .with_html("safe", Html::raw("<strong>Ready</strong>"))
                    .with("plain", Html::raw("<em>Plain</em>"))
            })?;
            Ok(())
        }))
    })
    .unwrap();

    let directory = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("report.blade.html"),
        "<main>{{ $safe }} {{ $plain }}</main>",
    )
    .unwrap();

    app.get("/api/markup")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_see_html("<strong>Sent</strong>");
    app.get("/api/view")
        .await
        .unwrap()
        .assert_ok()
        .assert_view_is("report")
        .assert_see_html("<main><strong>Ready</strong> &lt;em&gt;Plain&lt;/em&gt;</main>")
        .assert_dont_see_html("<em>Plain</em>");
}

#[test]
fn html_serializes_as_string_and_never_marks_deserialized_values_safe() {
    let html = Html::raw("<i>Ready</i>");
    assert_eq!(html.as_str(), html.to_string());
    let view = view("report", ()).with_html("content", html.clone());
    let wire = serde_json::to_value(view.data()).unwrap();
    assert_eq!(wire["content"], serde_json::to_value(html).unwrap());
    let restored: openrust::view::ViewData = serde_json::from_value(wire).unwrap();
    assert_eq!(restored["content"].as_str(), Some("<i>Ready</i>"));
}
