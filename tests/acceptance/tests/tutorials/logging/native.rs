#[tokio::test]
async fn formal_native_handle_example() {
    use openrust::{
        foundation::Application,
        log::LogContext,
        support::facades::{App, Facade, Log},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let temporary = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(temporary.path().into()).create();
    app.boot().await.unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    App::set_facade_application(Some(&app), async move {
        Log::listen(move |_| {
            observed.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .unwrap();
        // DOC snippet
        assert!(Arc::ptr_eq(&native, &default_native));
        Ok::<(), openrust::log::LogError>(())
    })
    .await
    .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(
        std::fs::read_to_string(temporary.path().join("storage/logs/app.log"))
            .unwrap()
            .contains("Worker started")
    );
}
