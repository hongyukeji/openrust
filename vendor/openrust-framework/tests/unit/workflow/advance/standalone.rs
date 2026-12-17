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

#[tokio::test]
async fn early_wakeup_preserves_retryable_scheduling_error() {
    use crate::contracts::queue::JobHandler as _;
    use crate::queue::{JobContext, Payload, QueueError};
    use crate::workflow::store::NewRun;
    use serde_json::json;

    let app = crate::testing::TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([
                (
                    "workflow".into(),
                    json!({"default":"memory","stores":{"memory":{"driver":"memory"}}}),
                ),
                ("queue".into(), json!({"default":"sync"})),
            ]
            .into())
        })
    })
    .unwrap();
    app.app().scope(async {
        let store = crate::workflow::store().await.unwrap();
        let id = RunId::generate();
        let mut run = NewRun::__starting(id, "test".into(), "{}".into(), "{}".into(),
            ("missing-queue".into(), "default".into()), now());
        let wake_at = now().checked_add(Duration::from_secs(300)).unwrap();
        run.wake_at = wake_at;
        store.create(run).await.unwrap();
        let payload = Payload::new(AdvanceJob::NAME, AdvancePayload::Scheduled { run_id: id, wake_at }).unwrap();
        let mut context = JobContext::default();
        let error = AdvanceJob.handle(&mut context, &payload).await.unwrap_err();
        assert!(!context.fail_without_retry_requested());
        let QueueError::Execution { source } = error else { panic!("{error:?}") };
        let original = crate::Error::from_boxed_ref(source.as_ref()).unwrap();
        assert!(matches!(original.downcast_ref::<QueueError>(), Some(QueueError::UnknownConnection { name }) if name == "missing-queue"));
        assert_eq!(store.find(id).await.unwrap().unwrap().status, Status::Pending);
    }).await;
}
