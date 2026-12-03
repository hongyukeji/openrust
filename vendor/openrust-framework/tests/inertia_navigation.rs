#![cfg(feature = "inertia")]

use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, Redirect, Response},
    inertia::{self, Inertia, Page, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde::{Serialize, Serializer, ser::Error as _};
use serde_json::json;

struct Pages;
impl inertia::Middleware for Pages {}

struct BadData;
impl Serialize for BadData {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(S::Error::custom("模拟序列化失败"))
    }
}

const TARGET: &str = "https://checkout.example/pay";

fn complete() -> Result<Redirect, HttpError> {
    inertia::clear_history()?;
    inertia::preserve_fragment()?;
    inertia::flash("notice", "saved")?;
    Ok(Redirect::to("/complete"))
}

async fn page(inertia: Inertia) -> Page {
    inertia.encrypt_history(true);
    inertia
        .render("Pages/Complete", props! { status => "ok" })
        .encrypt_history(false)
}

fn outgoing() -> Result<Response, HttpError> {
    inertia::location(TARGET)
}

fn fixture() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_routing(Routing::default().web(|router: &mut Router| {
                let middleware = inertia::middleware(Pages);
                router
                    .get("/checkout", outgoing)?
                    .middleware(middleware.clone());
                router
                    .put("/checkout", complete)?
                    .middleware(middleware.clone());
                router
                    .get("/complete", page)?
                    .middleware(middleware.clone());
                router
                    .get("/bad-flash", || {
                        inertia::flash("bad", BadData).map(|_| "unexpected")
                    })?
                    .middleware(middleware.clone());
                router
                    .get("/response-flash", || {
                        Response::empty(openrust::http::StatusCode::FOUND)
                            .header(
                                http::header::LOCATION,
                                http::HeaderValue::from_static("/response-notice#top"),
                            )
                            .with("response.notice", "saved")
                    })?
                    .middleware(middleware);
                router.get("/response-notice", || {
                    use openrust::support::facades::Session;
                    Session::get("response.notice")
                        .map(|value| openrust::http::Json(json!({ "notice": value })))
                })?;
                router.get("/no-middleware", outgoing)?;
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn location_distinguishes_browser_and_protocol_navigation() {
    let fixture = fixture();
    let app = fixture.app();
    MakesHttpRequests::get(app, "/checkout")
        .await
        .assert_status(302)
        .assert_header("location", TARGET)
        .assert_header_missing("x-inertia-location");
    MakesHttpRequests::get(app, "/checkout")
        .header("x-inertia", "true")
        .await
        .assert_status(409)
        .assert_header("x-inertia-location", TARGET)
        .assert_header_missing("location");
    MakesHttpRequests::get(app, "/no-middleware")
        .await
        .assert_status(500);
}

#[tokio::test]
async fn put_redirect_hands_off_history_fragment_and_flash_once() {
    let fixture = fixture();
    let app = fixture.app();
    let redirect = app.put("/checkout").header("x-inertia", "true").await;
    redirect
        .assert_status(303)
        .assert_header("location", "/complete");
    let next = MakesHttpRequests::get(app, "/complete")
        .with_cookies_from(&redirect)
        .header("x-inertia", "true")
        .await;
    let data = next.assert_ok().decode_response_json().unwrap();
    assert_eq!(data["clearHistory"], true);
    assert!(data.get("encryptHistory").is_none());
    assert_eq!(data["preserveFragment"], true);
    assert_eq!(data["flash"], json!({"notice": "saved"}));
    let next_again = MakesHttpRequests::get(app, "/complete")
        .with_cookies_from(&next)
        .header("x-inertia", "true")
        .await;
    let data = next_again.assert_ok().decode_response_json().unwrap();
    assert!(data.get("clearHistory").is_none());
    assert!(data.get("preserveFragment").is_none());
    assert!(
        !data["flash"]
            .as_object()
            .is_some_and(|flash| flash.contains_key("notice"))
    );
}

#[tokio::test]
async fn invalid_free_flash_reports_serialization_failure() {
    let fixture = fixture();
    MakesHttpRequests::get(fixture.app(), "/bad-flash")
        .await
        .assert_status(500);
}

#[tokio::test]
async fn session_response_flash_survives_inertia_fragment_response_replacement() {
    let fixture = fixture();
    let app = fixture.app();
    let redirect = MakesHttpRequests::get(app, "/response-flash")
        .header("x-inertia", "true")
        .await;
    redirect
        .assert_status(409)
        .assert_header("x-inertia-redirect", "/response-notice#top");
    let response = MakesHttpRequests::get(app, "/response-notice")
        .with_cookies_from(&redirect)
        .await;
    response
        .assert_ok()
        .assert_json_exact(json!({"notice":"saved"}));
    MakesHttpRequests::get(app, "/response-notice")
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_json_exact(json!({"notice":null}));
}
