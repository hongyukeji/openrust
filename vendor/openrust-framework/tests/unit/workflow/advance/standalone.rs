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

fn memory_app() -> crate::testing::TestApp {
    use serde_json::json;

    crate::testing::TestApp::create(|builder| {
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
    .unwrap()
}

#[tokio::test]
async fn paused_advance_checks_the_lease_before_polling_ready_work() {
    use crate::workflow::store::NewRun;
    let app = memory_app();
    app.app()
        .scope(async {
            let store = crate::workflow::store().await.unwrap();
            let id = RunId::generate();
            store
                .create(NewRun::__starting(
                    id,
                    "test".into(),
                    "{}".into(),
                    "{}".into(),
                    ("database".into(), "default".into()),
                    now(),
                ))
                .await
                .unwrap();
            let Claim::Claimed { lease, .. } = store.claim(id, LEASE).await.unwrap() else {
                panic!("无法取得工作流租约");
            };
            let run = Run::new(
                id,
                lease.clone(),
                "test",
                now(),
                store.clone(),
                vec![],
                Default::default(),
                HashMap::new(),
            );
            let mut last = tokio::time::Instant::now() - LEASE;
            let work = || async { panic!("丧失租约后仍执行了业务代码") };
            assert!(
                renewing(&*store, &run, &lease, &mut last, work())
                    .await
                    .is_err()
            );
            assert!(store.renew(id, &lease, Duration::ZERO).await.unwrap());
            assert!(matches!(
                store.claim(id, LEASE).await.unwrap(),
                Claim::Claimed { .. }
            ));
            last = tokio::time::Instant::now() - LEASE / 2;
            assert!(
                renewing(&*store, &run, &lease, &mut last, work())
                    .await
                    .unwrap()
                    .is_none()
            );
        })
        .await;
}

#[tokio::test]
async fn held_wakeup_rechecks_the_schedule_before_dispatch() {
    use crate::queue::QueueError;
    use crate::workflow::store::NewRun;

    let app = memory_app();
    app.app().scope(async {
        let store = crate::workflow::store().await.unwrap();
        let id = RunId::generate();
        let deadline = now();
        let run = NewRun::__starting(id, "test".into(), "{}".into(), "{}".into(),
            ("missing-queue".into(), "default".into()), deadline);
        store.create(run).await.unwrap();
        let Claim::Claimed { lease, .. } = store.claim(id, LEASE).await.unwrap() else {
            panic!("无法取得工作流租约");
        };
        let held = advance_run(id, Some(deadline), HashMap::new()).await.unwrap();
        assert!(matches!(held, Advanced::Held));
        // 有效通知应尝试入队，缺失连接使这一步可观测。
        let expect_dispatch = async |at| {
            let error = advance_job(id, at, Advanced::Held).await.unwrap_err();
            assert!(matches!(error.downcast_ref::<QueueError>(), Some(QueueError::UnknownConnection { name }) if name == "missing-queue"));
        };
        expect_dispatch(Some(deadline)).await;
        let later = deadline.checked_add(Duration::from_nanos(1)).unwrap();
        assert!(store.release(id, &lease, Outcome::Waiting { wake_at: Some(later) }, now()).await.unwrap());
        advance_job(id, Some(deadline), held).await.unwrap();
        expect_dispatch(Some(later)).await;
        expect_dispatch(None).await;
        assert!(store.cancel(id, None, now()).await.unwrap());
        advance_job(id, Some(later), Advanced::Held).await.unwrap();
        advance_job(id, None, Advanced::Held).await.unwrap();
        assert!(store.entries(id).await.unwrap().is_empty());
    }).await;
}

#[tokio::test]
async fn early_wakeup_preserves_retryable_scheduling_error() {
    use crate::contracts::queue::JobHandler as _;
    use crate::queue::{JobContext, Payload, QueueError};
    use crate::workflow::store::NewRun;

    let app = memory_app();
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
