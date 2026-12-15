#![cfg(feature = "inertia")]

use openrust::{
    contracts::{foundation::Application as _, support::Responsable as _},
    foundation::configuration::Routing,
    head::Head,
    http::{HttpError, HttpFuture, Request, Response},
    inertia::{self, Inertia, Middleware, Page, Props, ValidationErrors, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

struct Pages;

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("current".into())
    }

    fn error_page(&self) -> Option<&str> {
        Some("Pages/Error")
    }

    async fn share(&self, request: &Request) -> Result<Props, HttpError> {
        let mut props = props! { message => "Shared message" };
        if request.trimmed_path() == "broken-prop" {
            props.insert(
                "broken",
                inertia::try_lazy(|| async {
                    Err::<String, _>(std::io::Error::other("private failure"))
                }),
            );
        }
        Ok(props)
    }
}

fn missing() -> Result<&'static str, HttpError> {
    Err(HttpError::NotFound)
}

async fn injected(inertia: Inertia) -> Page {
    assert_eq!(inertia.config().current_version(), "current");
    inertia.share("fromHandle", 42);
    inertia
        .render("Pages/Injected", ())
        .with_status(201)
        .with_header("x-first", "one")
        .with_headers([("x-second", "two")])
        .preserve_big_integers(true)
        .with("number", 9_007_199_254_740_993_u64)
}

async fn back(inertia: Inertia) -> Response {
    inertia.with_errors_in(
        "signup",
        ValidationErrors::new().with("first", "First name required."),
    );
    inertia.back_with_errors(ValidationErrors::new().with("email", "Email required."))
}

fn unavailable(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Err(HttpError::Internal {
            source: std::io::Error::other("private server message").into(),
        })
    })
}

fn fixture<const DEBUG: bool>() -> TestApp {
    let fixture = TestApp::create(|builder| {
        builder.with_config(|_, _| Ok([
            ("app".into(), json!({"name":"Example","debug":DEBUG,"locale":"en","fallback_locale":"en","key":"a".repeat(32),"url":"https://example.test"})),
            ("session".into(), json!({"driver":"array"})),
        ].into()))
        .with_head(|head, _| {
            head.error(404, Head::new().title_template("%s").title("Missing"));
        })
        .with_exceptions(|configuration| {
            configuration.render_async::<HttpError>(|_, request| Box::pin(async move {
                if request.trimmed_path() != "special" {
                    return Ok(None);
                }
                let page = request.inertia().expect("异常渲染器可读取活动句柄")
                    .render("Pages/Special", props! { name => "Ada" }).with_status(403);
                page.to_response(request).await.map(Some)
            }));
        })
        .with_routing(Routing::default().web(|router: &mut Router| {
            let middleware = inertia::middleware(Pages);
            router.get("/injected", injected)?.middleware(middleware.clone());
            router.get("/form", || inertia::render("Pages/Form", ()))?.middleware(middleware.clone());
            router.get("/broken-prop", || inertia::render("Pages/Main", ()))?.middleware(middleware.clone());
            router.get("/archived-prop", || inertia::render("Pages/Main", props! {
                report => inertia::try_lazy(|| async {
                    Err::<String, _>(openrust::Error::new(
                        410,
                        std::io::Error::other("The report is archived."),
                    )
                    .context("private report lookup")
                    .with_header("x-report-state", "archived"))
                }),
            }))?.middleware(middleware.clone());
            router.get("/server", unavailable)?.middleware(middleware.clone());
            router.get("/special", missing)?.middleware(middleware.clone());
            router.get("/plain", missing)?;
            router.post("/form", back)?.middleware(middleware.clone());
            router.put("/empty", || Response::empty(openrust::http::StatusCode::OK))?
                .middleware(middleware.clone());
            router.fallback(missing)?.middleware(middleware);
            Ok(())
        }))
    }).unwrap();
    let root = fixture.app().base_path().join("resources/views");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("app.blade.html"),
        "<html><head>{!! $inertia_head !!}</head><body>{!! $inertia !!}</body></html>",
    )
    .unwrap();
    fixture
}

#[tokio::test]
async fn fallback_and_explicit_error_renderer_keep_status_shared_props_and_page_metadata() {
    let fixture = fixture::<false>();
    let app = fixture.app();
    let missing = MakesHttpRequests::get(app, "/missing").await;
    missing.assert_not_found().assert_head().title("Missing");
    missing
        .assert_inertia()
        .component("Pages/Error")
        .equals("message", "Shared message")
        .equals("error.status", 404)
        .equals("error.message", "Not Found");
    let visit = MakesHttpRequests::get(app, "/missing")
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .await;
    visit.assert_not_found().assert_head().title("Missing");

    MakesHttpRequests::get(app, "/special")
        .await
        .assert_forbidden()
        .assert_inertia()
        .component("Pages/Special")
        .equals("name", "Ada");
    MakesHttpRequests::get(app, "/plain")
        .await
        .assert_not_found()
        .assert_header_missing("x-inertia");
    MakesHttpRequests::get(app, "/missing")
        .header("accept", "application/json")
        .await
        .assert_not_found()
        .assert_header_missing("x-inertia")
        .assert_json_path("message", json!("Not Found"));
}

#[tokio::test]
async fn prop_failure_uses_the_error_boundary_and_debug_keeps_the_original_page() {
    let fixture_app = fixture::<false>();
    let failed = MakesHttpRequests::get(fixture_app.app(), "/broken-prop").await;
    failed
        .assert_status(500)
        .assert_inertia()
        .component("Pages/Error")
        .equals("error.status", 500)
        .equals("message", "Shared message")
        .missing("broken");
    assert!(!failed.text().contains("private failure"));

    let debug = fixture::<true>();
    let failed = MakesHttpRequests::get(debug.app(), "/server").await;
    failed
        .assert_status(500)
        .assert_see_html("private server message");
    assert!(!failed.text().contains("Pages/Error"));
}

#[tokio::test]
async fn typed_handle_preserves_response_options_and_redirected_error_bags() {
    let fixture = fixture::<false>();
    let app = fixture.app();
    let created = MakesHttpRequests::get(app, "/injected").await;
    created
        .assert_created()
        .assert_header("x-first", "one")
        .assert_header("x-second", "two");
    created
        .assert_inertia()
        .component("Pages/Injected")
        .equals("fromHandle", 42)
        .equals("number", 9_007_199_254_740_993_u64);

    let redirect = app
        .post("/form")
        .from("/form")
        .header("x-inertia", "true")
        .await;
    redirect.assert_redirect_to("/form");
    MakesHttpRequests::get(app, "/form")
        .with_cookies_from(&redirect)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("errors.email", "Email required.");
}

#[tokio::test]
async fn inertia_back_and_empty_responses_follow_the_request_origin_and_session_history() {
    let fixture = fixture::<false>();
    let app = fixture.app();
    let host = "app.example.test:8080";
    let external = "http://docs.test/guide";

    app.post("/form")
        .header("host", host)
        .header("referer", external)
        .header("x-inertia", "true")
        .await
        .assert_header("location", "/");

    let visited = MakesHttpRequests::get(app, "/form?step=1")
        .header("host", host)
        .await;
    for referer in [
        external,
        "http://app.example.test:8080/form",
        "https://app.example.test/form",
    ] {
        app.post("/form")
            .with_cookies_from(&visited)
            .header("host", host)
            .header("referer", referer)
            .header("x-inertia", "true")
            .await
            .assert_header("location", "https://app.example.test:8080/form?step=1");
    }

    app.post("/form")
        .with_cookies_from(&visited)
        .header("host", host)
        .header("referer", "https://app.example.test:8080/specific")
        .header("x-inertia", "true")
        .await
        .assert_header("location", "https://app.example.test:8080/specific");

    app.put("/empty")
        .with_cookies_from(&visited)
        .header("host", host)
        .header("referer", external)
        .header("x-inertia", "true")
        .await
        .assert_status(303)
        .assert_header("location", "https://app.example.test:8080/form?step=1");
}

#[tokio::test]
async fn boxed_application_errors_keep_status_source_and_headers() {
    let fixture = fixture::<false>();
    let response = MakesHttpRequests::get(fixture.app(), "/archived-prop")
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .await;
    response
        .assert_status(410)
        .assert_header("x-report-state", "archived")
        .assert_not_reported::<std::io::Error>();
    response
        .assert_inertia()
        .component("Pages/Error")
        .equals("error.status", 410)
        .equals("error.message", "Gone");
    response.assert_dont_see_html("private report lookup");

    MakesHttpRequests::get(fixture.app(), "/archived-prop")
        .header("accept", "application/json")
        .await
        .assert_status(410)
        .assert_header("x-report-state", "archived")
        .assert_json_path("message", json!("The report is archived."))
        .assert_error::<std::io::Error>()
        .assert_dont_see_html("private report lookup");
}
