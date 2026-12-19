use openrust::{
    foundation::{
        configuration::Routing, http::middleware::PreventRequestsDuringMaintenance as Access,
    },
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

fn prepare(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Access::prepare_bypass(Response::no_content(), "first-window") })
}
fn check(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::json(
            StatusCode::OK,
            json!({
                "accepted":Access::has_bypass(request,"first-window"),
                "another":Access::has_bypass(request,"next-window"),
            }),
        )
    })
}

#[tokio::test]
async fn web_preparation_matches_the_global_cookie_check_for_only_one_window() {
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let config = json!({
                    "locale":"en", "key":"a".repeat(32), "maintenance":{"driver":"array"}
                });
                Ok([
                    ("app".into(), config),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/prepare", prepare);
                router.get("/check", check);
                Ok(())
            }))
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    let prepared = MakesHttpRequests::get(app, "/prepare").await;
    prepared.assert_status(204);
    MakesHttpRequests::get(app, "/check")
        .with_cookies_from(&prepared)
        .await
        .assert_ok()
        .assert_json_path("accepted", json!(true))
        .assert_json_path("another", json!(false));
    let mode = app.maintenance_mode().unwrap();
    for (secret, status) in [("first-window", 200), ("next-window", 503)] {
        mode.activate(&json!({"secret":secret}).as_object().unwrap().clone())
            .await
            .unwrap();
        MakesHttpRequests::get(app, "/check")
            .await
            .assert_status(503);
        MakesHttpRequests::get(app, "/check")
            .with_cookies_from(&prepared)
            .await
            .assert_status(status);
    }
}
