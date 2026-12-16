use super::*;

#[tokio::test]
async fn malformed_advance_is_not_retried() {
    use crate::contracts::queue::JobHandler as _;
    use crate::queue::{JobContext, Payload, QueueError};

    let payload = Payload::new(AdvanceJob::NAME, serde_json::json!({"wake_at": false})).unwrap();
    let mut context = JobContext::default();
    let result = AdvanceJob.handle(&mut context, &payload).await;
    assert!(matches!(result, Err(QueueError::InvalidPayload)));
    assert!(context.fail_without_retry_requested());
}
