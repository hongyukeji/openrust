#[tokio::test]
async fn formal_listener_example() {
    use openrust::{
        foundation::Application,
        support::facades::{App, Facade},
    };
    let temporary = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(temporary.path().into()).create();
    app.boot().await.unwrap();
    App::set_facade_application(Some(&app), async {
        register_log_listener().unwrap();
        Log::info("formal-listener", &openrust::log::LogContext::new()).unwrap();
    })
    .await;
    assert!(
        std::fs::read_to_string(temporary.path().join("storage/logs/app.log"))
            .unwrap()
            .contains("formal-listener")
    );
}
