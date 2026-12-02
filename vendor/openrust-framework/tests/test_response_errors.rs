use std::error::Error;

use openrust::{
    contracts::debug::{SharedException, ShouldntReport},
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    routing::Router,
    support::facades::Exceptions,
    testing::{TestApp, TestResponse},
};

#[derive(Debug)]
struct PaymentFailed(u32);

impl std::fmt::Display for PaymentFailed {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(output, "付款失败 {}", self.0)
    }
}
impl Error for PaymentFailed {}

#[derive(Debug)]
struct Wrapped(PaymentFailed);
impl std::fmt::Display for Wrapped {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output.write_str("处理付款时出错")
    }
}
impl Error for Wrapped {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

#[derive(Debug)]
struct Silent;
impl std::fmt::Display for Silent {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output.write_str("无需报告")
    }
}
impl Error for Silent {}
impl ShouldntReport for Silent {}

async fn wrapped() -> Result<Response, HttpError> {
    Err(SharedException::new(Wrapped(PaymentFailed(17))).into())
}

async fn silent() -> Result<Response, HttpError> {
    Err(SharedException::unreported(Silent).into())
}

async fn report_and_continue() -> Result<Response, HttpError> {
    Exceptions::report(PaymentFailed(26)).await?;
    Ok(Response::from("continued"))
}

#[tokio::test]
async fn rendered_exceptions_and_reports_are_independent_for_each_response() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|router: &mut Router| {
            router.get("/wrapped", wrapped)?;
            router.get("/silent", silent)?;
            router.get("/report", report_and_continue)?;
            router.get("/status-only", || {
                Response::empty(StatusCode::INTERNAL_SERVER_ERROR)
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let response = app.get("/api/wrapped").await.unwrap();
    response
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_error::<Wrapped>()
        .assert_error_where(|error: &PaymentFailed| error.0 == 17)
        .assert_reported::<PaymentFailed>()
        .assert_not_reported::<Silent>();
    assert!(matches!(response.error(), Some(HttpError::Internal { .. })));
    let fails = |response: &TestResponse, assertion: fn(&TestResponse)| {
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| assertion(response))).is_err()
        );
    };
    fails(&response, |response| {
        response.assert_error_where(|error: &PaymentFailed| error.0 == 18);
    });
    fails(&response, |response| {
        response.assert_nothing_reported();
    });

    let response = app.get("/api/silent").await.unwrap();
    response
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_error::<Silent>()
        .assert_not_reported::<Silent>()
        .assert_nothing_reported();
    fails(&response, |response| {
        response.assert_reported::<Silent>();
    });

    let response = app.get("/api/report").await.unwrap();
    response.assert_ok().assert_reported::<PaymentFailed>();
    assert!(response.error().is_none());
    fails(&response, |response| {
        response.assert_error::<PaymentFailed>();
    });

    let response = app.get("/api/status-only").await.unwrap();
    response
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_nothing_reported();
    assert!(response.error().is_none());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
