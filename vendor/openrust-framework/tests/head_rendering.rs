use openrust::{
    config::Environment,
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    head::{self, Head, Robots, schema::Thing},
    http::{HeaderMap, HttpError, Response, StatusCode},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
    view::view,
};
use serde_json::json;

fn fixture(debug: bool) -> TestApp {
    let app = TestApp::create(move |builder| {
        builder
            .with_env("HEAD_TEST_DEBUG", if debug { "true" } else { "false" })
            .with_config(|_, environment: &Environment| {
                Ok([(
                    "app".into(),
                    json!({
                        "debug":environment.get_utf8("HEAD_TEST_DEBUG")? == Some("true"),
                        "name":"Example",
                        "key":"a".repeat(32),
                        "locale":"en",
                        "url":"https://example.test",
                    }),
                )]
                .into())
            })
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
            .with_routing(Routing::default().routes(|router: &mut Router| {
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
