use openrust::{
    foundation::configuration::Routing,
    http::{IntoResponse, Json, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};

struct ReportAccepted(u64);

impl IntoResponse for ReportAccepted {
    fn into_response(self) -> Response {
        Json(serde_json::json!({"report": self.0}))
            .with_status(StatusCode::ACCEPTED)
            .with_header("cache-control", "no-store")
    }
}

struct ReportUnavailable;

impl IntoResponse for ReportUnavailable {
    fn into_response(self) -> Response {
        "not available".with_status(StatusCode::SERVICE_UNAVAILABLE)
    }
}

#[tokio::test]
async fn custom_and_native_response_values_are_accepted_by_the_http_router() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|| {
            Route::get("/accepted", || async { ReportAccepted(42) })?;
            Route::get("/unavailable", || {
                Err::<ReportAccepted, _>(ReportUnavailable)
            })?;
            Route::get("/bytes", || axum::body::Bytes::from_static(&[0xff, 0x00]))?;
            Route::get("/gone", || StatusCode::GONE)?;
            Ok(())
        }))
    })
    .unwrap();

    app.get("/api/accepted")
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_header("cache-control", "no-store")
        .assert_content(r#"{"report":42}"#);
    app.get("/api/unavailable")
        .await
        .unwrap()
        .assert_status(StatusCode::SERVICE_UNAVAILABLE)
        .assert_content("not available");
    let response = app.get("/api/bytes").await.unwrap();
    assert_eq!(response.body(), &[0xff, 0x00]);
    app.get("/api/gone")
        .await
        .unwrap()
        .assert_status(StatusCode::GONE)
        .assert_content("");
}

#[test]
fn response_constructor_accepts_an_application_type_and_a_status_tuple() {
    let custom = Response::new(ReportAccepted(42));
    assert_eq!(custom.status(), StatusCode::ACCEPTED);
    assert_eq!(custom.headers()["cache-control"], "no-store");
    let overridden = Response::new((StatusCode::CREATED, ReportAccepted(42)));
    assert_eq!(overridden.status(), StatusCode::CREATED);
    assert_eq!(overridden.headers()["cache-control"], "no-store");
    assert_eq!(
        overridden.get_content().unwrap().as_ref(),
        br#"{"report":42}"#
    );

    let invalid = Json(["queued"]).with_header("invalid name", "value");
    let error = Response::new((StatusCode::OK, invalid));
    assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
