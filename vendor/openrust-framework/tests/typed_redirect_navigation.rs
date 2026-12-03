use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, NoContent, Redirect, Request},
    routing::Params,
    support::facades::{Route, Session},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

async fn back(_: Request) -> Redirect {
    Redirect::back()
        .status(303)
        .with_query([("saved", "yes")])
        .with_fragment("receipt")
        .with("notice", "saved")
}

async fn fallback(Params(id): Params<u64>) -> String {
    id.to_string()
}

async fn intended(_: Request) -> Redirect {
    Redirect::intended(fallback, 42u64)
}

async fn unregistered() -> &'static str {
    "unregistered"
}

async fn intended_with_invalid_fallback() -> Redirect {
    Redirect::intended(unregistered, ())
}

async fn seed_intended() -> Result<NoContent, HttpError> {
    Session::put("url.intended", json!("/orders/7?sort=desc"))?;
    Ok(NoContent)
}

fn fixture() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"env":"testing","locale":"en","key":"a".repeat(32),"url":"http://localhost"})),
                    ("session".into(), json!({"driver":"array","cookie":"redirect_session"})),
                ].into())
            })
            .with_routing(Routing::default().web(|| {
                Route::get("/back", back)?;
                Route::get("/intended", intended)?;
                Route::get("/invalid-fallback", intended_with_invalid_fallback)?;
                Route::get("/seed-intended", seed_intended)?;
                Route::get("/fallback/{id}", fallback)?;
                Route::get("/previous", || "previous")?;
                Ok(())
            }).api(|| {
                Route::get("/intended", intended)?;
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn back_uses_a_same_origin_referer_then_the_session_then_the_root() {
    let fixture = fixture();
    let app = fixture.app();

    MakesHttpRequests::get(app, "/back")
        .header("referer", "http://localhost/reports?tab=team#old")
        .await
        .assert_status(303)
        .assert_header(
            "location",
            "http://localhost/reports?tab=team&saved=yes#receipt",
        );

    let previous = MakesHttpRequests::get(app, "/previous").await;
    MakesHttpRequests::get(app, "/back")
        .header("referer", "https://other.example/unrelated")
        .with_cookies_from(&previous)
        .await
        .assert_status(303)
        .assert_header("location", "http://localhost/previous?saved=yes#receipt")
        .assert_session_has("notice", Some(&json!("saved")));

    MakesHttpRequests::get(app, "/back")
        .await
        .assert_status(303)
        .assert_header("location", "http://localhost/?saved=yes#receipt");
}

#[tokio::test]
async fn intended_consumes_the_record_once_then_resolves_the_handler_fallback() {
    let fixture = fixture();
    let app = fixture.app();
    let seeded = MakesHttpRequests::get(app, "/seed-intended").await;

    let redirected = MakesHttpRequests::get(app, "/intended")
        .with_cookies_from(&seeded)
        .await;
    redirected
        .assert_status(302)
        .assert_header("location", "http://localhost/orders/7?sort=desc");
    MakesHttpRequests::get(app, "/intended")
        .with_cookies_from(&redirected)
        .await
        .assert_status(302)
        .assert_header("location", "http://localhost/fallback/42");
    MakesHttpRequests::get(app, "/api/intended")
        .await
        .assert_status(302)
        .assert_header("location", "http://localhost/fallback/42");
    let seeded = MakesHttpRequests::get(app, "/seed-intended").await;
    MakesHttpRequests::get(app, "/invalid-fallback")
        .with_cookies_from(&seeded)
        .await
        .assert_status(302)
        .assert_header("location", "http://localhost/orders/7?sort=desc");
}
