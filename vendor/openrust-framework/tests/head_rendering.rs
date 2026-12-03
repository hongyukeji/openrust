use openrust::{
    Application,
    config::Environment,
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    head::{self, Head, Robots, schema::Thing},
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{ResourceAction, ResourceController, Router, RoutingError},
    support::{ProviderResult, ServiceProvider, facades::Route},
    testing::{MakesHttpRequests, TestApp},
    view::view,
};
use serde_json::json;

struct Catalog;

impl Catalog {
    fn page<'a>(&'a self, request: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Response::view(StatusCode::OK, view("page"), HeaderMap::new(), request)
    }
}

struct CatalogProvider;

impl ServiceProvider for CatalogProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|services| {
            services.instance(Catalog);
            services
                .head()
                .defaults(
                    Head::new()
                        .description("Package")
                        .meta("catalog", "Catalog package"),
                )
                .error(404, Head::new().description("Package error"));
        }))
    }
}

fn catalog_routes() -> Result<(), RoutingError> {
    Route::with_head(Head::new().meta("section", "Library"))
        .prefix("catalog")
        .group(|| {
            let controller = ResourceController::new()
                .action(ResourceAction::Index, Catalog::page)
                .action(ResourceAction::Show, Catalog::page)
                .only(&[ResourceAction::Index, ResourceAction::Show])
                .with_head(Head::new().title("Cards"))
                .configure(|action, route| {
                    if action == ResourceAction::Show {
                        route.with_head(Head::new().title("Card"));
                    }
                    Ok(())
                });
            Route::api_resource("cards", controller)?
                .with_head(Head::new().description("Catalog resource"))
                .register()?;
            Route::get("/overview", || view("page"))?.with_head(Head::new().title("Overview"))?;
            Ok(())
        })
}

fn fixture(debug: bool) -> TestApp {
    let routing = Routing::default().web(catalog_routes);
    let app = TestApp::create(move |builder| {
        builder
            .with_env("HEAD_TEST_DEBUG", if debug { "true" } else { "false" })
            .with_config(|_, environment: &Environment| {
                Ok([
                    (
                        "app".into(),
                        json!({
                            "debug":environment.get_utf8("HEAD_TEST_DEBUG")? == Some("true"),
                            "name":"Example",
                            "key":"a".repeat(32),
                            "locale":"en",
                            "url":"https://example.test",
                        }),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_providers(vec![Box::new(CatalogProvider)])
            .with_head(|settings, _| {
                settings
                    .defaults(
                        Head::new()
                            .title_template("%s | Example")
                            .description("Default"),
                    )
                    .errors(Head::new().robots([Robots::NoIndex]))
                    .error(404, Head::new().exact_title("Missing"));
            })
            .with_head(|settings, _| {
                settings.defaults(Head::new().meta("publisher", "Example").canonical());
            })
            .with_routing(routing.routes(|router: &mut Router| {
                router.get("/default", || view("page"))?;
                router.get("/invalid", || {
                    head::merge(Head::new().schema(Thing::new("").set("name", "invalid")));
                    view("page")
                })?;
                router
                    .with_head(Head::new().description("Outer group"))
                    .prefix("articles")
                    .group(|router| {
                        router
                            .with_head(Head::new().meta("inner", "Nested"))
                            .group(|router| {
                                router
                                    .get("/{post}", || {
                                        head::merge(
                                            Head::new()
                                                .title("Story <&>")
                                                .canonical_with_query(["page"])
                                                .schema(
                                                    Thing::new("Article").set("name", "</script>"),
                                                ),
                                        );
                                        view("page")
                                    })?
                                    .with_head(Head::new().title("Route").description("Article"));
                                Ok(())
                            })
                    })?;
                Ok(())
            }))
            .with_exceptions(|exceptions| {
                exceptions.render_async::<HttpError>(|error, request| {
                    Box::pin(async move {
                        if !matches!(error, HttpError::NotFound) {
                            return Ok(None);
                        }
                        Ok(Some(
                            Response::view(
                                StatusCode::NOT_FOUND,
                                view("page"),
                                HeaderMap::new(),
                                request,
                            )
                            .await?,
                        ))
                    })
                });
            })
    })
    .unwrap();
    let views = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(
        views.join("page.blade.html"),
        "<!doctype html><html><head>{!! head() !!}</head><body>Actual Blade</body></html>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn package_layers_and_facade_resource_actions_use_real_page_metadata() {
    let mut fixture = fixture(false);
    let app = fixture.app();
    let _ = MakesHttpRequests::get(app, "/default")
        .await
        .assert_ok()
        .assert_head()
        .meta("description", "Default")
        .meta("catalog", "Catalog package");
    let _ = MakesHttpRequests::get(app, "/missing")
        .await
        .assert_not_found()
        .assert_head()
        .title("Missing")
        .meta("description", "Package error");
    for (path, title) in [("/catalog/cards", "Cards"), ("/catalog/cards/1", "Card")] {
        let _ = MakesHttpRequests::get(app, path)
            .await
            .assert_ok()
            .assert_head()
            .title(&format!("{title} | Example"))
            .meta("description", "Catalog resource")
            .meta("section", "Library");
    }
    let _ = MakesHttpRequests::get(app, "/catalog/overview")
        .await
        .assert_ok()
        .assert_head()
        .title("Overview | Example")
        .meta("description", "Default")
        .meta("section", "Library");
    fixture
        .artisan(["route:list", "--json"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn head_merges_application_groups_route_and_current_request() {
    let app = fixture(false);
    let app = app.app();
    let (page, default) = tokio::join!(
        MakesHttpRequests::get(app, "/articles/one?page=2&tracking=unpublished").send(),
        MakesHttpRequests::get(app, "/default").send()
    );
    let page = page.unwrap();
    let html = page.text();
    assert!(
        html.contains("<title>Story &lt;&amp;&gt; | Example</title>"),
        "{html}"
    );
    assert!(html.contains(r"\u003c/script\u003e"));
    let _ = page
        .assert_ok()
        .assert_head()
        .title("Story <&> | Example")
        .meta("publisher", "Example")
        .meta("description", "Article")
        .meta("inner", "Nested")
        .link("canonical", "https://example.test/articles/one?page=2")
        .schema("Article");
    let _ = default
        .unwrap()
        .assert_ok()
        .assert_head()
        .title("Example")
        .meta("description", "Default")
        .link("canonical", "https://example.test/default")
        .missing("inner");
    let _ = MakesHttpRequests::get(app, "/missing")
        .await
        .assert_not_found()
        .assert_head()
        .title("Missing")
        .meta("robots", "noindex")
        .missing("canonical");
    let html = app
        .scope(async { head::render().unwrap().to_string() })
        .await;
    assert!(html.contains("<title>Example</title>"));
    assert!(!html.contains("canonical"));
}

#[tokio::test]
async fn invalid_schema_is_skipped_in_production_and_fails_in_debug() {
    let production = fixture(false);
    let response = MakesHttpRequests::get(production.app(), "/invalid").await;
    response.assert_ok();
    assert!(!response.text().contains("application/ld+json"));
    let debug = fixture(true);
    MakesHttpRequests::get(debug.app(), "/invalid")
        .await
        .assert_status(500);
}
