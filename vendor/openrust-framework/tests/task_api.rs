use std::{cell::Cell, future::pending, rc::Rc, time::Duration};

use openrust::{
    foundation::configuration::Routing, support::facades::Route, task, testing::TestApp,
    time::ToSpan,
};

#[tokio::test]
async fn task_map_bounds_concurrency_preserves_order_and_cancels_on_error() {
    let active = Cell::new(0);
    let maximum = Cell::new(0);
    let values = task::map([30, 10, 20], 2, |value| {
        let active = &active;
        let maximum = &maximum;
        async move {
            active.set(active.get() + 1);
            maximum.set(maximum.get().max(active.get()));
            task::sleep(Duration::from_millis(value)).await;
            active.set(active.get() - 1);
            Ok::<_, ()>(value)
        }
    })
    .await
    .unwrap();
    assert_eq!(values, [30, 10, 20]);
    assert_eq!(maximum.get(), 2);
    let started = Rc::new(Cell::new(0));
    let dropped = Rc::new(Cell::new(0));
    struct Probe(Rc<Cell<u32>>);
    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let result = task::map(0..5, 2, |value| {
        started.set(started.get() + 1);
        let probe = Probe(dropped.clone());
        async move {
            let _probe = probe;
            if value == 1 {
                return Err("failure");
            }
            pending::<Result<(), &str>>().await
        }
    })
    .await;
    assert_eq!(result, Err("failure"));
    assert_eq!(started.get(), 2);
    assert_eq!(dropped.get(), 2);
}

#[tokio::test]
async fn task_apis_run_through_http_and_timeout_maps_to_gateway_timeout() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/tasks", || async {
                let (left, right) = task::join!(async { 1 }, async { 2 });
                let (a, b) = task::try_join!(async { Ok::<_, openrust::Error>(left) }, async {
                    Ok::<_, openrust::Error>(right)
                })?;
                let values = task::map([a, b], 2, |value| async move {
                    Ok::<_, openrust::Error>(value * 2)
                })
                .await?;
                let result =
                    task::select! { value = async { values.iter().sum::<i32>() } => value };
                Ok::<_, openrust::Error>(result.to_string())
            })?;
            Route::get("/task-timeout", || async {
                task::timeout(5.milliseconds(), pending::<()>()).await?;
                Ok::<_, openrust::Error>("unexpected")
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let response = app.get("/tasks").await.unwrap();
    response.assert_ok();
    assert_eq!(response.text(), "6");
    app.get("/task-timeout").await.unwrap().assert_status(504);
    let error = task::timeout(1.milliseconds(), pending::<()>())
        .await
        .unwrap_err();
    assert_eq!(error.status().as_u16(), 504);
    assert_eq!(
        error.downcast_ref::<task::TimedOut>().unwrap().limit(),
        Duration::from_millis(1)
    );
}

#[tokio::test]
async fn background_tasks_start_in_http_scope_report_failures_and_wait_at_shutdown() {
    use std::sync::Arc;
    use tokio::sync::Notify;

    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let finished = Arc::new(Notify::new());
    let probe = BackgroundProbe {
        started: started.clone(),
        release: release.clone(),
        finished: finished.clone(),
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_services(move |services| {
                services.instance(probe.clone());
            })
            .with_routing(Routing::default().web(|| {
                Route::get(
                    "/task-background",
                    |probe: openrust::container::Inject<BackgroundProbe>| async move {
                        task::background(async move {
                            probe.started.notify_one();
                            probe.release.notified().await;
                            probe.finished.notify_one();
                            Ok(())
                        })?;
                        Ok::<_, openrust::Error>("accepted")
                    },
                )?;
                Ok(())
            }))
    })
    .unwrap();
    let fake = app.fake_exceptions(&[]).await.unwrap();
    let response = app.get("/task-background").await.unwrap();
    response.assert_ok();
    assert_eq!(response.text(), "accepted");
    task::timeout(5.seconds(), started.notified())
        .await
        .unwrap();
    app.app()
        .scope(async {
            task::background(async { Err(openrust::fail("background task failure")) }).unwrap();
            task::background(async {
                panic!("background task panic");
            })
            .unwrap();
            app.app().begin_shutdown();
            let error = task::background(async { Ok(()) }).unwrap_err();
            assert_eq!(error.status().as_u16(), 503);
        })
        .await;
    release.notify_one();
    app.app().finish_background().await;
    task::timeout(5.seconds(), finished.notified())
        .await
        .unwrap();
    fake.assert_reported_count(2);
}

#[derive(Clone)]
struct BackgroundProbe {
    started: std::sync::Arc<tokio::sync::Notify>,
    release: std::sync::Arc<tokio::sync::Notify>,
    finished: std::sync::Arc<tokio::sync::Notify>,
}

#[tokio::test]
async fn named_ticks_use_services_from_the_application_and_preserve_failures() {
    use openrust::container::Inject;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Count(AtomicUsize);
    let mut app = TestApp::create(|builder| {
        builder
            .with_services(|services| {
                services.instance(Count(AtomicUsize::new(0)));
                services
                    .ticks()
                    .every(1.minutes(), |count: Inject<Count>| async move {
                        count.0.fetch_add(1, Ordering::SeqCst);
                    })
                    .name("provider-count");
            })
            .with_ticks(|ticks, _| {
                ticks
                    .every(1.minutes(), |count: Inject<Count>| async move {
                        count.0.fetch_add(1, Ordering::SeqCst);
                    })
                    .name("count")
                    .when(|_| false);
                ticks
                    .every(1.minutes(), || async { Err(openrust::fail("tick failed")) })
                    .name("failed");
                ticks
                    .every(1.minutes(), || async { panic!("tick panic") as () })
                    .name("panic");
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app().tick("provider-count").await.unwrap();
    app.app().tick("count").await.unwrap();
    let count = app.app().make::<Count>().await.unwrap();
    assert_eq!(count.0.load(Ordering::SeqCst), 2);
    assert!(
        app.app()
            .tick("failed")
            .await
            .unwrap_err()
            .to_string()
            .contains("tick failed")
    );
    assert!(
        app.app()
            .tick("panic")
            .await
            .unwrap_err()
            .to_string()
            .contains("tick panic")
    );
}

#[tokio::test]
async fn invalid_ticks_fail_application_boot() {
    struct Missing;
    let mut app = TestApp::create(|builder| {
        builder.with_ticks(|ticks, _| {
            ticks.every(0.seconds(), || async {}).name("invalid");
        })
    })
    .unwrap();
    assert!(matches!(
        app.boot().await,
        Err(openrust::foundation::BootstrapError::Ticks(_))
    ));
    let mut app = TestApp::create(|builder| {
        builder.with_ticks(|ticks, _| {
            ticks
                .every(
                    1.seconds(),
                    |_: openrust::container::Inject<Missing>| async {},
                )
                .name("missing");
        })
    })
    .unwrap();
    assert!(matches!(
        app.boot().await,
        Err(openrust::foundation::BootstrapError::Ticks(_))
    ));
}
