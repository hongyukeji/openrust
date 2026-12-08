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
