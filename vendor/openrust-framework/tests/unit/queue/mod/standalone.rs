use super::*;

#[test]
fn retry_deadline_includes_delay_and_clock_rollback() {
    let start = std::time::UNIX_EPOCH + Duration::from_secs(100);
    let mut payload = Payload::new("retry.clock", serde_json::json!({}))
        .unwrap()
        .with_options(JobOptions::default().retry_for(Duration::from_secs(1)));
    payload.dispatched_at = Some(start);
    assert!(!payload.retry_window_expires_within(start, Duration::from_millis(999)));
    assert!(payload.retry_window_expires_within(start, Duration::from_secs(1)));
    let earlier = start - Duration::from_millis(500);
    assert!(!payload.retry_window_expires_within(earlier, Duration::from_secs(1)));
    assert!(payload.retry_window_expires_within(earlier, Duration::from_millis(1500)));
}
