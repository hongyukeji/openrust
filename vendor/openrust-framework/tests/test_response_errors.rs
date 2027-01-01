use std::error::Error;

use openrust::{
    contracts::debug::{Exception, SharedException, ShouldntReport},
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    routing::Router,
    support::facades::Exceptions,
    testing::{MakesHttpRequests, TestApp, TestResponse},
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
async fn redirect_chain_preserves_report_order_and_isolates_concurrent_responses() {
    async fn redirect(code: u32, location: &'static str) -> Result<Response, HttpError> {
        Exceptions::report(PaymentFailed(code)).await?;
        tokio::task::yield_now().await;
        Ok(Response::empty(StatusCode::SEE_OTHER).header(
            http::header::LOCATION,
            http::HeaderValue::from_static(location),
        ))
    }

    let mut fixture = TestApp::create(|builder| {
        builder.with_routing(|routing, _| {
            routing.api(|router| {
                router.post("/first", || redirect(1, "/api/second"));
                router.get("/second", || redirect(2, "/api/wrapped"));
                router.get("/wrapped", wrapped);
                router.get("/silent", silent);
            });
        })
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    let request = app.post("/api/first");
    let (chain, first, other) = tokio::join!(
        request.clone().follow_redirects().send(),
        request.send(),
        app.get("/api/silent").send(),
    );
    let chain = chain.unwrap();
    chain
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR)
        .assert_error_where(|error: &PaymentFailed| error.0 == 17)
        .assert_reported::<Wrapped>()
        .assert_not_reported::<Silent>();
    let codes: Vec<_> = chain
        .exceptions()
        .iter()
        .map(|error| {
            Exception::Error(error)
                .downcast_chain_ref::<PaymentFailed>()
                .unwrap()
                .0
        })
        .collect();
    assert_eq!(codes, [1, 2, 17]);
    let first = first.unwrap();
    first
        .assert_status(StatusCode::SEE_OTHER)
        .assert_reported::<PaymentFailed>()
        .assert_not_reported::<Wrapped>();
    assert_eq!(first.exceptions().len(), 1);
    assert!(first.error().is_none());
    other
        .unwrap()
        .assert_error::<Silent>()
        .assert_nothing_reported();
    app.get("/api/silent").await.assert_nothing_reported();
}

#[tokio::test]
async fn rendered_exceptions_and_reports_are_independent_for_each_response() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/wrapped", wrapped);
            router.get("/silent", silent);
            router.get("/report", report_and_continue);
            router.get("/status-only", || {
                Response::empty(StatusCode::INTERNAL_SERVER_ERROR)
            });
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
