use super::*;

#[test]
fn retry_after_only_affects_enabled_retryable_responses() {
    let mut headers = HeaderMap::new();
    assert_eq!(
        retry_after(&headers, true, true),
        Some(RetryAfter::Seconds(0))
    );
    for malformed in ["-1", "1, 2", "9223372036854775808", "tomorrow"] {
        headers.insert(RETRY_AFTER, HeaderValue::from_static(malformed));
        assert_eq!(
            retry_after(&headers, true, true),
            Some(RetryAfter::Seconds(0))
        );
    }
    headers.insert(RETRY_AFTER, HeaderValue::from_static("30"));
    assert_eq!(
        retry_after(&headers, true, true),
        Some(RetryAfter::Seconds(30))
    );
    headers.append(RETRY_AFTER, HeaderValue::from_static("60"));
    assert_eq!(
        retry_after(&headers, true, true),
        Some(RetryAfter::Seconds(0))
    );
    assert_eq!(
        retry_after(&headers, true, false),
        Some(RetryAfter::Seconds(0))
    );
    assert_eq!(retry_after(&headers, false, true), None);
    headers.insert(
        RETRY_AFTER,
        HeaderValue::from_static("Sun, 06 Nov 1994 08:49:37 GMT"),
    );
    assert_eq!(
        retry_after(&headers, true, true),
        Some(RetryAfter::Timestamp(784_111_777))
    );
}
