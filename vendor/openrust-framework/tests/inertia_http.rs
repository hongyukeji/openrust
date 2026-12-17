#![cfg(feature = "inertia")]

use openrust::{
    contracts::{
        foundation::Application as _, http::Middleware as HttpMiddleware, session::Session as _,
        support::Responsable as _,
    },
    foundation::configuration::Routing,
    head::{self, Head, Link, OgImage},
    http::{AxumParts, HttpError, HttpFuture, Request, Response, StatusCode},
    inertia::{self, Inertia, Middleware, Page, Props, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;
use std::sync::{Arc, Mutex};

struct Pages;

#[tokio::test]
async fn application_middleware_observes_rendered_pages() {
    #[derive(Clone)]
    struct ObservedPages(Arc<Mutex<Vec<serde_json::Value>>>);

    impl Middleware for ObservedPages {
        fn root_view(
            &self,
            page: &inertia::RootPage<'_>,
        ) -> Result<openrust::http::Html, HttpError> {
            Ok(page.body())
        }

        fn configure(&self, config: inertia::Config) -> inertia::Config {
            let pages = Arc::clone(&self.0);
            config.observe_page(move |page| {
                pages
                    .lock()
                    .unwrap()
                    .push(serde_json::to_value(page).unwrap());
            })
        }
    }

    let pages = Arc::new(Mutex::new(Vec::new()));
    let observed = ObservedPages(Arc::clone(&pages));
    let mut app = TestApp::create(move |builder| {
        builder.with_route_files(Routing::default().web(move |router: &mut Router| {
            router
                .get("/observed", || {
                    inertia::render(
                        "Observed",
                        props! {
                            value => "rendered",
                            deferred => inertia::defer(|| async { "loaded" }),
                        },
                    )
                })
                .middleware(inertia::middleware(observed.clone()));
            router
                .get("/plain", || "plain")
                .middleware(inertia::middleware(observed.clone()));
            Ok(())
        }))
    })
    .unwrap();

    app.get("/observed")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("data-page");
    MakesHttpRequests::get(app.app(), "/observed")
        .header("x-inertia", "true")
        .header("x-inertia-partial-component", "Observed")
        .header("x-inertia-partial-data", "deferred")
        .await
        .assert_ok()
        .assert_header("x-inertia", "true")
        .assert_inertia()
        .equals("deferred", "loaded")
        .missing("value");
    app.get("/plain")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("plain");

    let pages = pages.lock().unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0]["component"], "Observed");
    assert_eq!(pages[0]["props"]["value"], "rendered");
    assert!(pages[0]["props"].get("deferred").is_none());
    assert_eq!(pages[1]["component"], "Observed");
    assert_eq!(pages[1]["props"]["deferred"], "loaded");
    assert!(pages[1]["props"].get("value").is_none());
}

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("assets-1".into())
    }

    async fn share(&self, _: &openrust::http::Request) -> Result<Props, HttpError> {
        Ok(props! { shared => "site" })
    }
}

fn visits(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let supplied = request
            .headers()
            .get("x-test-source")
            .and_then(|header| header.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let session = request.session_mut().unwrap();
        let count = session
            .get("visits")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
            + 1;
        session.put("visits", json!(count)).unwrap();
        inertia::render(
            "Pages/Visits",
            props! {
                count,
                supplied,
                deferred => inertia::defer(|| async { "done" }),
            },
        )
        .with_view_data("heading", "Example layout")
        .to_response(request)
        .await
    })
}

async fn visit() -> Page {
    head::merge(
        Head::new()
            .title("Visits & pages")
            .description("Page metadata")
            .og_image(OgImage::new("/one.png").alt("One"))
            .og_image(OgImage::new("/two.png").alt("Two"))
            .link(Link::new("search", "/search").attr("DATA-INERTIA", "custom")),
    );
    inertia::render(
        "Pages/Index",
        props! {
            user => "Ada",
            details => inertia::optional(|| async { "optional detail" }),
        },
    )
    .with_view_data("heading", "Example layout")
}

fn borrowed_page(request: &mut Request) -> HttpFuture<'_, Result<Page, HttpError>> {
    Box::pin(async move {
        let inertia = request.inertia().ok_or(HttpError::InvalidRequest)?;
        Ok(inertia
            .render("Pages/Borrowed", props! { mode => "borrowed" })
            .with_view_data("heading", "Borrowed layout"))
    })
}

fn plans(request: &mut Request) -> HttpFuture<'_, Result<Page, HttpError>> {
    Box::pin(async move {
        if request.headers().contains_key("x-clear-conditions") {
            request.headers_mut().remove(http::header::IF_NONE_MATCH);
        }
        let plan = request
            .query(Some("plan"))?
            .and_then(|value| value.as_str().map(str::to_owned));
        Ok(inertia::render("Pages/Plans", props! { plan }).with_view_data("heading", "Plans"))
    })
}

fn fixture() -> TestApp {
    fixture_with_head("head")
}

fn fixture_with_head(name: &'static str) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"name":"Example","locale":"en","fallback_locale":"en","key":"a".repeat(32),"url":"https://example.test"}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_head(move |config, _| { config.inertia_prop(name); })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                let middleware: Arc<dyn HttpMiddleware> = inertia::middleware(Pages);
                router.get("/pages", visit).middleware(middleware.clone());
                router.get("/plans", plans).middleware(middleware.clone()).middleware(openrust::http::middleware::CacheHeaders::new().private().etag());
                router.get("/without", visit);
                router.get("/handles", handles).middleware(middleware.clone());
                router.get("/required", handles);
                router.get("/optional", |AxumParts(current): AxumParts<Option<Inertia>>| async move {
                    if current.is_none() { "absent" } else { "present" }
                });
                router.get("/composed", || {
                    Response::new((
                        StatusCode::ACCEPTED,
                        inertia::render("Pages/Composed", props! {
                            value => inertia::lazy(|| async { "ready" }),
                        }).with_view_data("heading", "Composed layout"),
                    )).with_header("x-composed", "yes")
                }).middleware(middleware.clone());
                router.get("/composed-without", || {
                    Response::new((StatusCode::ACCEPTED, inertia::render("Pages/Composed", ())))
                });
                router.get("/borrowed", borrowed_page).middleware(middleware.clone());
                router.get("/visits", visits).middleware(middleware.clone());
                router.get("/conflict", || async {
                    inertia::render("Pages/Conflict", props! { "head.value" => "shadow" })
                }).middleware(middleware.clone());
                router
                    .put("/save", || async {
                        inertia::flash("status", "saved")?;
                        Ok::<_, HttpError>(
                            Response::empty(StatusCode::FOUND)
                                .header(http::header::LOCATION, "/pages".parse().unwrap()),
                        )
                    })
                    .middleware(middleware);
                Ok(())
            }))
    })
    .unwrap();
    let root = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("app.blade.html"),
        "<!doctype html><html><head>{!! $inertia_head !!}<script type=\"application/json\">{\"unrelated\":true}</script></head><body><main data-heading=\"{{ $heading }}\">{!! $inertia !!}</main></body></html>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn cache_headers_tag_rendered_inertia_pages_and_revalidate_their_contents() {
    let mut fixture = fixture();
    let app = fixture.app();
    let first = MakesHttpRequests::get(app, "/plans?plan=pro")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .await;
    first
        .assert_ok()
        .assert_header("cache-control", "no-store, private")
        .assert_inertia()
        .equals("plan", "pro");
    let tag = first.header("etag").expect("已渲染页面的 ETag").to_owned();
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, first.text().as_bytes());
    let expected = format!(
        "\"{}\"",
        digest.as_ref()[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    assert_eq!(tag, expected);
    let request = http::Request::get("/plans?plan=pro")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .header("x-clear-conditions", "yes")
        .header("if-none-match", "\"other\"")
        .header("if-none-match", format!("W/{tag}"))
        .body(openrust::http::Body::empty())
        .unwrap();
    fixture
        .call(request)
        .await
        .unwrap()
        .assert_status(304)
        .assert_header("etag", &tag)
        .assert_content("");
    let app = fixture.app();
    MakesHttpRequests::get(app, "/plans?plan=pro")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .header("if-none-match", &tag)
        .await
        .assert_status(304)
        .assert_header("etag", &tag)
        .assert_content("");
    let changed = MakesHttpRequests::get(app, "/plans?plan=team")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .header("if-none-match", &tag)
        .await;
    changed.assert_ok().assert_inertia().equals("plan", "team");
    assert_ne!(changed.header("etag"), Some(tag.as_str()));
    MakesHttpRequests::get(app, "/plans?plan=pro")
        .header("x-inertia", "true")
        .header("x-inertia-version", "outdated")
        .header("if-none-match", &tag)
        .await
        .assert_status(409)
        .assert_header_missing("etag");
    let html = MakesHttpRequests::get(app, "/plans?plan=pro").await;
    html.assert_ok()
        .assert_header("cache-control", "no-store, private")
        .assert_see_with_escape("Plans", true)
        .assert_header_present("etag");
    assert_ne!(html.header("etag"), Some(tag.as_str()));
}

#[tokio::test]
async fn first_visit_partial_reload_and_version_mismatch_use_public_inertia_protocol() {
    let fixture = fixture();
    let app = fixture.app();
    let response = MakesHttpRequests::get(app, "/pages").await;
    response
        .assert_ok()
        .assert_head()
        .title("Visits & pages · Example");
    response.assert_see_with_escape("Example layout", true);
    response
        .assert_inertia()
        .component("Pages/Index")
        .url("/pages")
        .version("assets-1")
        .equals("user", "Ada")
        .equals("shared", "site")
        .missing("details");
    let reload = MakesHttpRequests::get(app, "/pages")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .header("x-inertia-partial-component", "Pages/Index")
        .header("x-inertia-partial-data", "details")
        .await;
    reload
        .assert_ok()
        .assert_header("x-inertia", "true")
        .assert_header_contains("vary", "X-Inertia")
        .assert_inertia()
        .component("Pages/Index")
        .equals("details", "optional detail")
        .missing("user")
        .missing("head");
    MakesHttpRequests::get(app, "/pages")
        .header("x-inertia", "true")
        .header("x-inertia-version", "outdated")
        .header("x-forwarded-proto", "http")
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", "https://example.test/pages");
    MakesHttpRequests::get(app, "/without")
        .await
        .assert_status(500);
}

#[tokio::test]
async fn mutation_redirect_uses_one_time_flash_in_the_application_session() {
    let fixture = fixture();
    let app = fixture.app();
    let response = app.put("/save").header("x-inertia", "true").await;
    response
        .assert_status(303)
        .assert_header("location", "/pages");
    let after = MakesHttpRequests::get(app, "/pages")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .with_cookies_from(&response)
        .await;
    after.assert_ok().assert_inertia().flash("status", "saved");
    MakesHttpRequests::get(app, "/pages")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .with_cookies_from(&after)
        .await
        .assert_ok()
        .assert_inertia()
        .missing_flash("status");
}

#[tokio::test]
async fn first_visit_and_partial_head_share_the_same_stable_tags() {
    let fixture = fixture_with_head("_metadata");
    let app = fixture.app();
    let response = MakesHttpRequests::get(app, "/pages").await;
    response
        .assert_ok()
        .assert_head()
        .title("Visits & pages · Example");
    let title = "<title data-inertia=\"title\">Visits &amp; pages · Example</title>";
    let markup = response.text();
    assert!(markup.contains(title));
    assert!(!markup.contains("DATA-INERTIA=\"custom\""));
    response
        .assert_inertia()
        .contains("_metadata", title)
        .missing("head");

    let partial = MakesHttpRequests::get(app, "/pages")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .header("x-inertia-partial-component", "Pages/Index")
        .header("x-inertia-partial-data", "_metadata")
        .await;
    partial
        .assert_ok()
        .assert_head()
        .title("Visits & pages · Example")
        .meta("description", "Page metadata");
    partial
        .assert_inertia()
        .contains("_metadata", title)
        .missing("user");
    let page: serde_json::Value = serde_json::from_str(&partial.text()).unwrap();
    let tags = page["props"]["_metadata"].as_array().unwrap();
    let media: Vec<_> = tags
        .iter()
        .filter_map(|tag| {
            let tag = tag.as_str()?;
            if !tag.contains("og:image:alt") {
                return None;
            }
            Some(tag.split_once("data-inertia=\"")?.1.split_once('"')?.0)
        })
        .collect();
    assert_eq!(media.len(), 2);
    assert_ne!(media[0], media[1]);
}

#[tokio::test]
async fn reserved_nested_head_prop_fails_the_render() {
    let fixture = fixture();
    MakesHttpRequests::get(fixture.app(), "/conflict")
        .await
        .assert_status(500);
}

#[tokio::test]
async fn native_inertia_reloads_share_app_headers_and_persisted_session() {
    let fixture = fixture();
    let app = fixture.app();
    let pages = app.base_path().join("resources/js/pages/Pages");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("Visits.tsx"), "").unwrap();
    let visit = MakesHttpRequests::get(app, "/visits?filter=recent")
        .header("x-test-source", "browser")
        .await;
    let page = visit.assert_ok().assert_inertia();
    page.component("Pages/Visits")
        .url("/visits?filter=recent")
        .equals("count", 1)
        .equals("supplied", "browser")
        .missing("deferred");
    let next = page.reload_only(&["count", "supplied"]).await;
    next.equals("count", 2)
        .equals("supplied", "browser")
        .missing("head");
    let next = next.reload_except(&["head", "supplied"]).await;
    next.equals("count", 3).missing("supplied").missing("head");
    let deferred = page.load_deferred_props().await;
    deferred.equals("deferred", "done").missing("count");

    std::fs::remove_file(pages.join("Visits.tsx")).unwrap();
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        page.component("Pages/Visits");
    }));
    assert!(checked.is_err(), "组件断言应检查实际页面文件");
}

#[tokio::test]
async fn wrapped_pages_use_the_existing_protocol_layer() {
    let fixture = fixture();
    let app = fixture.app();
    let first = MakesHttpRequests::get(app, "/composed").await;
    first
        .assert_status(202)
        .assert_header("x-composed", "yes")
        .assert_see_html("Composed layout")
        .assert_inertia()
        .component("Pages/Composed")
        .equals("value", "ready");
    let json = MakesHttpRequests::get(app, "/composed")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .await;
    json.assert_status(202)
        .assert_header("x-inertia", "true")
        .assert_header("x-composed", "yes")
        .assert_inertia()
        .component("Pages/Composed")
        .equals("value", "ready");
    MakesHttpRequests::get(app, "/composed")
        .header("x-inertia", "true")
        .header("x-inertia-version", "obsolete")
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", "https://example.test/composed");
    MakesHttpRequests::get(app, "/composed-without")
        .await
        .assert_status(500);
    MakesHttpRequests::get(app, "/borrowed")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Pages/Borrowed")
        .equals("mode", "borrowed");
}

async fn handles(
    AxumParts(required): AxumParts<Inertia>,
    AxumParts(optional): AxumParts<Option<Inertia>>,
) -> Page {
    optional.unwrap().share("source", "optional");
    required.render("Pages/Handles", props! {})
}

#[tokio::test]
async fn required_and_optional_handles_share_only_the_current_layer() {
    use ::inertia::{Config, axum::InertiaLayer};
    use axum::extract::FromRequestParts;
    use std::convert::Infallible;

    let fixture = fixture();
    let app = fixture.app();
    MakesHttpRequests::get(app, "/handles")
        .header("x-inertia", "true")
        .header("x-inertia-version", "assets-1")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Pages/Handles")
        .equals("source", "optional");
    MakesHttpRequests::get(app, "/optional")
        .await
        .assert_ok()
        .assert_content("absent");
    MakesHttpRequests::get(app, "/required")
        .await
        .assert_status(500)
        .assert_content("Internal Server Error");

    let request = http::Request::get("/standalone")
        .header("x-inertia", "true")
        .body(openrust::http::Body::empty())
        .unwrap();
    let response = InertiaLayer::new(Config::new())
        .handle(request, |request| async move {
            let (mut parts, _) = request.into_parts();
            let required = Inertia::from_request_parts(&mut parts, &()).await.unwrap();
            let optional = Option::<Inertia>::from_request_parts(&mut parts, &())
                .await
                .unwrap();
            let page = handles(AxumParts(required), AxumParts(optional)).await;
            Ok::<_, Infallible>(Response::new(page).into_http())
        })
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["component"], "Pages/Handles");
    assert_eq!(page["props"]["source"], "optional");
}

#[tokio::test]
async fn wrapped_protocol_crate_response_is_resolved_by_its_axum_layer() {
    use ::inertia::{Config, Inertia as ProtocolInertia, axum::InertiaLayer};
    use openrust::http::Body;
    use std::convert::Infallible;

    let response = InertiaLayer::new(Config::new())
        .handle(
            http::Request::get("/protocol")
                .header("x-inertia", "true")
                .body(Body::empty())
                .unwrap(),
            |request| async move {
                let inertia = request.extensions().get::<ProtocolInertia>().unwrap();
                let page = inertia.render("Pages/Protocol", props! { value => "native" });
                Ok::<_, Infallible>(
                    Response::new((StatusCode::ACCEPTED, [("x-composed", "yes")], page))
                        .into_http(),
                )
            },
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    assert_eq!(response.headers()["x-composed"], "yes");
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["component"], "Pages/Protocol");
    assert_eq!(page["props"]["value"], "native");
}
