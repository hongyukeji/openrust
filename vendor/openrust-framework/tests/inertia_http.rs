#![cfg(feature = "inertia")]

use openrust::{
    contracts::{foundation::Application as _, http::Middleware as HttpMiddleware},
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    inertia::{self, Middleware, Page, Props, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;
use std::sync::Arc;

struct Pages;

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("assets-1".into())
    }

    async fn share(&self, _: &mut openrust::http::Request) -> Result<Props, HttpError> {
        Ok(props! { shared => "site" })
    }
}

async fn visit() -> Page {
    inertia::render(
        "Pages/Index",
        props! {
            user => "Ada",
            details => inertia::optional(|| async { "optional detail" }),
        },
    )
    .with_view_data("heading", "Example layout")
}

fn fixture() -> TestApp {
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
            .with_routing(Routing::default().web(|router: &mut Router| {
                let middleware: Arc<dyn HttpMiddleware> = inertia::middleware(Pages);
                router.get("/pages", visit)?.middleware(middleware.clone());
                router.get("/without", visit)?;
                router
                    .put("/save", || async {
                        inertia::flash("status", "saved")?;
                        Ok::<_, HttpError>(
                            Response::empty(StatusCode::FOUND)
                                .header(http::header::LOCATION, "/pages".parse().unwrap()),
                        )
                    })?
                    .middleware(middleware);
                Ok(())
            }))
    })
    .unwrap();
    let root = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("app.blade.html"),
        "<!doctype html><title>{{ $heading }}</title><main>{!! $inertia !!}</main>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn first_visit_partial_reload_and_version_mismatch_use_public_inertia_protocol() {
    let fixture = fixture();
    let app = fixture.app();
    let response = MakesHttpRequests::get(app, "/pages").await;
    response.assert_ok().assert_head().title("Example layout");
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
        .missing("user");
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
