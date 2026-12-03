use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{Html, HttpError, StatusCode},
    support::facades::Route,
    testing::TestApp,
    view::view,
};

async fn render_fragment() -> Result<Html, HttpError> {
    let receipt = view("invoice")
        .with("title", "Income & expenses")
        .fragment("total");
    let markup = receipt.render()?;
    assert_eq!(receipt.clone().render()?, markup);
    assert!(format!("{receipt:?}").contains("invoice"));
    Ok(markup)
}

#[tokio::test]
async fn borrowed_view_renders_html_multiple_times_and_preserves_errors() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|| {
            Route::get("/render", render_fragment)?;
            Route::get("/missing", || async {
                view("missing").render().map_err(HttpError::from)
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let directory = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("invoice.blade.html"),
        "<p>Before</p>@fragment('total')<strong>{{ $title }}</strong>@endfragment After",
    )
    .unwrap();

    app.get("/api/render")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_content("<strong>Income &amp; expenses</strong>");
    app.get("/api/missing")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
#[should_panic(expected = "渲染视图需要应用作用域")]
fn direct_view_render_requires_an_application_scope() {
    let _ = view("invoice").render();
}
