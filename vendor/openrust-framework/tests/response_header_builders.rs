use openrust::{
    foundation::configuration::Routing,
    http::{Created, HeaderMap, Json, Response, ResponseOutput, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use serde::{Serialize, Serializer};
use serde_json::json;

struct CannotSerialize;

impl Serialize for CannotSerialize {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("fixture serialization failed"))
    }
}

async fn create() -> Response {
    Created(json!({"id": 42})).with_header("location", "/api/records/42")
}

#[tokio::test]
async fn response_output_headers_use_the_native_builder_and_application_error_path() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_exceptions(|exceptions| {
                exceptions.respond(|response, _, request| {
                    if request.is("api/render-failed") {
                        return response.with_header("invalid response name", "x");
                    }
                    response.with_header("x-error-rendered", "application")
                });
            })
            .with_routing(Routing::default().api(|| {
                Route::post("/records", create)?;
                Route::get("/headers", || async {
                    Json(json!({"ok":true})).with_headers([
                        ("cache-control", "max-age=3600"),
                        ("content-type", "application/vnd.example+json"),
                        ("cache-control", "no-store"),
                    ])
                })?;
                Route::get("/invalid-header", || async {
                    Response::from("not sent")
                        .with_header("invalid response name", "x")
                        .with_header("x-after", "ignored")
                })?;
                Route::get("/invalid-value", || async {
                    Response::from("not sent").with_headers([("x-test", "\r\n")])
                })?;
                Route::get("/status", || async { "Queued".with_status(202) })?;
                Route::get("/invalid-body", || async {
                    Created(CannotSerialize).with_header("x-after", "ignored")
                })?;
                Route::get("/render-failed", || async {
                    Response::from("not sent").with_header("invalid response name", "x")
                })?;
                Ok(())
            }))
    })
    .unwrap();

    let fake = app.fake_exceptions(&[]).await.unwrap();
    use openrust::testing::MakesHttpRequests as _;
    app.app()
        .post("/api/records")
        .await
        .assert_status(StatusCode::CREATED)
        .assert_header("location", "/api/records/42")
        .assert_json_path("id", &json!(42));

    app.get("/api/headers")
        .await
        .unwrap()
        .assert_header("cache-control", "no-store")
        .assert_header("content-type", "application/vnd.example+json")
        .assert_json_exact(json!({"ok":true}));

    app.get("/api/status")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_see("Queued", false);

    for path in [
        "/api/invalid-header",
        "/api/invalid-value",
        "/api/invalid-body",
    ] {
        app.get(path)
            .await
            .unwrap()
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
            .assert_header("content-type", "application/json")
            .assert_header("x-error-rendered", "application")
            .assert_header_missing("x-after");
    }
    app.get("/api/render-failed")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_header_missing("x-error-rendered");
    fake.assert_reported_count(4);
}

#[test]
fn prebuilt_header_map_keeps_repeated_values_when_replacing_old_headers() {
    let mut headers = HeaderMap::new();
    headers.append("set-cookie", http::HeaderValue::from_static("a=1"));
    headers.append("set-cookie", http::HeaderValue::from_static("b=2"));
    let response = Response::from("ready")
        .with_header("set-cookie", "old=value")
        .with_headers(headers);
    let cookies: Vec<_> = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|value| value.to_str().unwrap())
        .collect();
    assert_eq!(cookies, ["a=1", "b=2"]);
}
