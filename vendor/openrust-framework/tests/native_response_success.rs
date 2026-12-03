use openrust::{
    foundation::configuration::Routing,
    http::{Body, Created, HttpError, Json, NoContent, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use serde::{Serialize, Serializer};
use serde_json::json;

#[derive(Serialize)]
struct Receipt {
    number: u32,
}

async fn create() -> Result<Created<Receipt>, HttpError> {
    Ok(Created(Receipt { number: 42 }))
}

struct CannotSerialize;

impl Serialize for CannotSerialize {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("fixture serialization failed"))
    }
}

#[tokio::test]
async fn typed_success_responses_and_status_tuples_use_the_http_pipeline() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|| {
            Route::post("/receipts", create)?;
            Route::delete("/receipts/{id}", || async { NoContent })?;
            Route::get("/queued", || async { (StatusCode::ACCEPTED, "queued") })?;
            Route::get("/queued-json", || async {
                (StatusCode::ACCEPTED, Json(json!({"queued": true})))
            })?;
            Route::get("/unavailable", || async {
                Response::from("retry").with_status(503)
            })?;
            Route::get("/failed", || async {
                (StatusCode::CREATED, Created(CannotSerialize))
            })?;
            Ok(())
        }))
    })
    .unwrap();

    app.call(
        ::http::Request::post("/api/receipts")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(StatusCode::CREATED)
    .assert_json_exact(json!({"number":42}));

    let deleted = app
        .call(
            ::http::Request::delete("/api/receipts/42")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    deleted.assert_status(StatusCode::NO_CONTENT);
    assert!(deleted.body().is_empty());
    assert!(!deleted.headers().contains_key("content-type"));

    app.get("/api/queued")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_see("queued", false);
    app.get("/api/queued-json")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_json_exact(json!({"queued": true}));
    app.get("/api/unavailable")
        .await
        .unwrap()
        .assert_status(StatusCode::SERVICE_UNAVAILABLE)
        .assert_see("retry", false);
    app.get("/api/failed")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[derive(Clone)]
struct RequestMarker;

#[tokio::test]
async fn explicit_response_transport_conversion_preserves_headers_extensions_and_original_body() {
    let mut outgoing = ::http::Response::builder()
        .status(StatusCode::ACCEPTED)
        .version(::http::Version::HTTP_2)
        .header("set-cookie", "first=a")
        .header("set-cookie", "second=b")
        .body(Body::from("native response"))
        .unwrap();
    outgoing.extensions_mut().insert(RequestMarker);

    let roundtrip = Response::from_http(outgoing).with_status(201).into_http();
    assert_eq!(roundtrip.status(), StatusCode::CREATED);
    assert_eq!(roundtrip.version(), ::http::Version::HTTP_2);
    assert_eq!(roundtrip.headers().get_all("set-cookie").iter().count(), 2);
    assert!(roundtrip.extensions().get::<RequestMarker>().is_some());
    let body = axum::body::to_bytes(roundtrip.into_body(), 512)
        .await
        .unwrap();
    assert_eq!(body, "native response");
}
