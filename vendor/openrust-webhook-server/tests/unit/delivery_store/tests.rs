use super::*;

#[test]
fn retry_delay_uses_the_later_time_and_respects_the_deadline() {
    let mut attempt = AttemptResult::transient("http_failure");
    assert_eq!(attempt.next_retry_at(Some(5), 100, 120), Some(105));
    attempt.retry_after = Some(RetryAfter::Timestamp(99));
    assert_eq!(attempt.next_retry_at(Some(5), 100, 120), Some(105));
    attempt.retry_after = Some(RetryAfter::Seconds(15));
    assert_eq!(attempt.next_retry_at(Some(5), 100, 120), Some(115));
    assert_eq!(attempt.next_retry_at(Some(5), 100, 115), None);
    assert_eq!(attempt.next_retry_at(Some(20), 100, 120), None);
    assert_eq!(attempt.next_retry_at(Some(u64::MAX), 100, 120), None);
    assert_eq!(attempt.next_retry_at(None, 100, 120), None);
    attempt.retry_after = None;
    assert_eq!(attempt.next_retry_at(Some(5), 100, 120), None);
}
