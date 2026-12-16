use openrust::{
    contracts::foundation::Application as _,
    foundation::{Application, configuration::Routing},
    http::{Html, HttpError, Response, StatusCode},
    support::facades::{App, Facade as _, Route},
    support::{ProviderResult, ServiceProvider},
    testing::TestApp,
    view::view,
};

struct ViewDefaults;

impl ServiceProvider for ViewDefaults {
    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|registrar| {
            let views = registrar.views();
            views
                .share("app_label", "套件默认名称")
                .share("package_label", "套件数据")
                .namespace("reports", "package/views");
            #[cfg(feature = "minijinja")]
            views.minijinja(|environment| {
                environment.add_filter("package_label", |value: String| format!("套件 {value}"));
                environment.add_filter("app_label", |value: String| format!("默认 {value}"));
            });
        }))
    }
}

#[tokio::test]
async fn view_configuration_combines_application_and_provider_data_in_http() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(ViewDefaults)])
            .registered(|app| {
                app.config()?.set("app.name", "应用配置".into())?;
                Ok(())
            })
            .with_views(|views, config| {
                views
                    .share("app_label", config.get("app.name"))
                    .namespace("reports", "app/views");
                #[cfg(feature = "minijinja")]
                views.minijinja(|environment| {
                    environment.add_filter("app_label", |value: String| format!("应用 {value}"));
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/configured-view", || async {
                    view("reports::summary", ())
                        .render()
                        .map_err(HttpError::from)
                })?;
                Route::get("/view-local-data", || async {
                    view("reports::summary", ())
                        .with("app_label", "页面数据")
                        .render()
                        .map_err(HttpError::from)
                })?;
                Route::get("/configured-jinja", || async {
                    view("reports::jinja", ()).render().map_err(HttpError::from)
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let root = app.app().base_path();
    for directory in ["app/views", "package/views"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(root.join("package/views/summary.blade.html"), "套件文件").unwrap();
    std::fs::write(
        root.join("app/views/summary.blade.html"),
        "{{ $app_label }} / {{ $package_label }}",
    )
    .unwrap();
    std::fs::write(
        root.join("app/views/jinja.html"),
        "{{ app_label | app_label }} / {{ package_label | package_label }}",
    )
    .unwrap();
    for (path, text) in [
        ("/api/configured-view", "应用配置 / 套件数据"),
        ("/api/view-local-data", "页面数据 / 套件数据"),
        (
            "/api/configured-jinja",
            if cfg!(feature = "minijinja") {
                "应用 应用配置 / 套件 套件数据"
            } else {
                "{{ app_label | app_label }} / {{ package_label | package_label }}"
            },
        ),
    ] {
        app.get(path)
            .await
            .unwrap()
            .assert_ok()
            .assert_content(text);
    }
}

async fn render_fragment() -> Result<Html, HttpError> {
    let receipt = view("invoice", ())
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
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/render", render_fragment)?;
            Route::get("/native-view", || {
                Response::new((
                    StatusCode::ACCEPTED,
                    view("invoice", ())
                        .with("title", "Team <finance>")
                        .fragment("total")
                        .with_header("x-view-header", "before")
                        .with_cookie(("theme", "dark")),
                ))
                .with_header("x-view-header", "after")
            })?;
            Route::get("/native-missing", || Response::new(view("missing", ())))?;
            Route::get("/missing", || async {
                view("missing", ()).render().map_err(HttpError::from)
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

    app.get("/api/native-view")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_header("x-view-header", "after")
        .assert_cookie("theme", "dark")
        .assert_content("<strong>Team &lt;finance&gt;</strong>");
    app.get("/api/native-missing")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);

    App::set_facade_application(Some(app.app()), async {
        let response = Response::new(
            view("invoice", ())
                .with("title", "Summary")
                .fragment("total")
                .with_status(StatusCode::CREATED),
        );
        assert_eq!(response.status(), StatusCode::CREATED);
        let body = axum::body::to_bytes(response.into_parts().1, 1024)
            .await
            .unwrap();
        assert_eq!(body.as_ref(), b"<strong>Summary</strong>");
    })
    .await;
}

#[test]
#[should_panic(expected = "渲染视图需要应用作用域")]
fn direct_view_render_requires_an_application_scope() {
    let _ = view("invoice", ()).render();
}
