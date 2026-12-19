use super::*;

#[tokio::test]
async fn strict_failed_replacements_never_supersede_the_committed_owner() {
    let mut app = crate::testing::TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([
                ("app".into(), serde_json::json!({"locale":"en"})),
                (
                    "cache".into(),
                    serde_json::json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                ),
                (
                    "queue".into(),
                    serde_json::json!({"debounce_fail_closed":true}),
                ),
            ]
            .into())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let candidate = || {
                let mut job = Payload::new("race", ())
                    .unwrap()
                    .with_options(JobOptions::default().debounce_for(Duration::from_secs(1)));
                job.debounce_id = Some("record".into());
                job
            };
            let claim = async |payload: &mut Payload| {
                debounce::claim(payload, &mut DispatchOptions::default())
                    .await
                    .unwrap()
                    .unwrap()
            };
            let mut original = candidate();
            claim(&mut original).await.finish(true).await;
            let pending = claim(&mut candidate()).await;
            let ((), (), superseded) = tokio::join!(
                async {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    pending.finish(false).await;
                },
                async {
                    claim(&mut candidate()).await.finish(false).await;
                },
                debounce::superseded(&original),
            );
            assert!(!superseded.unwrap());
            assert!(!debounce::superseded(&original).await.unwrap());
        })
        .await;
}

#[tokio::test]
async fn failed_dispatch_cannot_forget_the_replacement_written_during_cleanup() {
    use crate::{
        cache::{Cache, Value, events::ForgettingKey},
        events::Delivery,
        support::facades::Event,
        testing::TestApp,
    };
    struct Replace(String, String);
    impl crate::contracts::events::Listener for Replace {
        fn handle<'a>(
            &'a self,
            _: &'a dyn crate::contracts::events::Event,
            _: &'a mut crate::events::EventContext<'_>,
        ) -> crate::events::EventFuture<
            'a,
            crate::events::EventResult<Option<crate::events::ListenerResponse>>,
        > {
            Box::pin(async move {
                // 精确插入比较和清理之间，模拟另一派发者已写入新 UUID。
                Cache::put(
                    &self.0,
                    &Value::from(self.1.as_str()),
                    Duration::from_secs(60),
                )
                .await
                .unwrap();
                Ok(None)
            })
        }
    }
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([
                ("app".into(), serde_json::json!({"locale":"en"})),
                (
                    "cache".into(),
                    serde_json::json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                ),
            ]
            .into())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let mut old = Payload::new("race", ())
                .unwrap()
                .with_options(JobOptions::default().debounce_for(Duration::from_secs(1)));
            old.debounce_id = Some("record".into());
            let claim = debounce::claim(&mut old, &mut DispatchOptions::default())
                .await
                .unwrap()
                .unwrap();
            let replacement = Payload::new("race", ()).unwrap();
            let key = "queue:debounce:4:race:record";
            Event::listen(
                ForgettingKey::NAME,
                std::sync::Arc::new(Replace(key.into(), replacement.uuid().into())),
                Delivery::Sync,
            )
            .unwrap();
            claim.finish(false).await;
            assert_eq!(
                Cache::get(key).await.unwrap(),
                Some(Value::from(replacement.uuid()))
            );
            assert!(debounce::superseded(&old).await.unwrap());
        })
        .await;
}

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
