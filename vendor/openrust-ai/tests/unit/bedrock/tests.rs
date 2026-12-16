use super::*;
use aws_sdk_bedrockruntime::types::error::ThrottlingException;

#[test]
fn stream_throttling_keeps_its_class_and_relay_status() {
    let error = SdkError::service_error(
        ConverseStreamOutputError::ThrottlingException(
            ThrottlingException::builder()
                .message("private AWS detail")
                .build(),
        ),
        (),
    );
    let error = stream_error(error);
    assert_eq!(error, AiError::ProviderRateLimited);
    assert!(error.allows_provider_failover());
    assert!(!error.to_string().contains("private AWS detail"));
    let response = relay::error_response(invoke::InvokeFailure {
        error,
        request_id: Some("fixture-request".into()),
    })
    .unwrap();
    assert_eq!(response.status(), http::StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()["x-request-id"], "fixture-request");
}
