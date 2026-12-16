use super::*;
use http::{HeaderMap, HeaderValue, StatusCode};
use std::sync::atomic::{AtomicUsize, Ordering};

#[tokio::test]
async fn flex_capacity_honors_short_retry_only_for_groq() {
    for (protocol, retry_after, disposition, expected_calls) in [
        (OpenAiProtocol::Groq, "0", None, 2),
        (OpenAiProtocol::Groq, "0", Some("false"), 1),
        (OpenAiProtocol::Groq, "11", None, 1),
        (OpenAiProtocol::ChatCompletions, "0", None, 1),
    ] {
        let calls = AtomicUsize::new(0);
        let error =
            send_with_retry_after(TextEndpoint::ChatCompletions, Some(protocol), || async {
                calls.fetch_add(1, Ordering::Relaxed);
                let mut headers = HeaderMap::new();
                headers.insert(
                    http::header::RETRY_AFTER,
                    HeaderValue::from_static(retry_after),
                );
                if let Some(disposition) = disposition {
                    headers.insert("x-should-retry", HeaderValue::from_static(disposition));
                }
                Ok(Response::new(
                    StatusCode::from_u16(498).unwrap(),
                    headers,
                    "{}",
                ))
            })
            .await
            .expect_err("夹具始终返回容量错误");
        assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
        assert_eq!(
            protocol.classify_capacity(error).allows_provider_failover(),
            matches!(protocol, OpenAiProtocol::Groq)
        );
    }
}

#[tokio::test]
async fn mistral_capacity_codes_distinguish_overload_from_rate_limit() {
    for (protocol, code, expected) in [
        (
            OpenAiProtocol::Mistral,
            "3505",
            AiError::ProviderOverloaded(429),
        ),
        (
            OpenAiProtocol::Mistral,
            "3801",
            AiError::ProviderOverloaded(429),
        ),
        (
            OpenAiProtocol::Mistral,
            "1300",
            AiError::ProviderRateLimited,
        ),
        (
            OpenAiProtocol::ChatCompletions,
            "3505",
            AiError::ProviderRateLimited,
        ),
    ] {
        let calls = AtomicUsize::new(0);
        let error =
            send_with_retry_after(TextEndpoint::ChatCompletions, Some(protocol), || async {
                calls.fetch_add(1, Ordering::Relaxed);
                let mut headers = HeaderMap::new();
                headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
                Ok(Response::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    headers,
                    serde_json::json!({"code":code,"message":"private detail"}).to_string(),
                ))
            })
            .await
            .expect_err("夹具始终返回 HTTP 429");
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert_eq!(error, expected);
        assert!(error.allows_provider_failover());
        assert!(!error.to_string().contains("private detail"));
    }
}

#[test]
fn rate_limit_retry_prefers_milliseconds_within_existing_bound() {
    for (status, millis, seconds, body, expected) in [
        (429, "120", "9", "{}", Some(Duration::from_millis(120))),
        (429, "10000", "0", "{}", Some(Duration::from_secs(10))),
        (429, "10001", "0", "{}", None),
        (429, "18446744073709551616", "0", "{}", None),
        (429, "invalid", "2", "{}", Some(Duration::from_secs(2))),
        (
            429,
            "0",
            "0",
            r#"{"error":{"code":"insufficient_quota"}}"#,
            None,
        ),
        (503, "120", "2", "{}", Some(Duration::from_secs(2))),
    ] {
        let mut headers = HeaderMap::new();
        headers.insert("retry-after-ms", HeaderValue::from_static(millis));
        headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static(seconds));
        let response = Response::new(StatusCode::from_u16(status).unwrap(), headers, body);
        assert_eq!(
            retry_after_delay(TextEndpoint::Responses, None, &response),
            expected
        );
    }
}

#[tokio::test]
async fn explicit_no_retry_overrides_retry_after() {
    for (disposition, expected_calls) in [(Some("false"), 1), (None, 2)] {
        let calls = AtomicUsize::new(0);
        let result = send_with_retry_after(TextEndpoint::ChatCompletions, None, || async {
            let index = calls.fetch_add(1, Ordering::Relaxed);
            let mut headers = HeaderMap::new();
            headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
            if let Some(disposition) = disposition {
                headers.insert("x-should-retry", HeaderValue::from_static(disposition));
            }
            let status = if index == 0 {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            Ok(Response::new(status, headers, "{}"))
        })
        .await;
        assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
        assert_eq!(result.is_ok(), expected_calls == 2);
        if expected_calls == 1 {
            assert_eq!(result.err(), Some(AiError::ProviderOverloaded(503)));
        }
    }
}

#[tokio::test]
async fn hard_quota_skips_retry_after_but_allows_failover() {
    for (body, expected_calls) in [
        (json!({"error":{"code":"credit_balance_exhausted"}}), 1),
        (json!({"error":{"type":"insufficient_quota"}}), 1),
        (json!({"error":{"code":"slow_down"}}), 2),
    ] {
        let calls = AtomicUsize::new(0);
        let error = send_with_retry_after(TextEndpoint::Responses, None, || async {
            calls.fetch_add(1, Ordering::Relaxed);
            let mut headers = HeaderMap::new();
            headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
            Ok(Response::new(
                StatusCode::TOO_MANY_REQUESTS,
                headers,
                body.to_string(),
            ))
        })
        .await
        .expect_err("fixture returns an error");
        let expected = if expected_calls == 1 {
            AiError::ProviderInsufficientCredits(429)
        } else {
            AiError::ProviderRateLimited
        };
        assert_eq!(error, expected);
        assert!(error.allows_provider_failover());
        assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
    }
}
