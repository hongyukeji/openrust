struct TutorialProvider;
impl openrust::support::ServiceProvider for TutorialProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move { register_formatter_tap(app) })
    }
}
fn tutorial_config(
    _: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    Ok(std::collections::BTreeMap::from([
        (
            "app".into(),
            serde_json::json!({"name":"Before","env":"production","key":"a".repeat(32)}),
        ),
        (
            "session".into(),
            serde_json::json!({"driver":"array","lottery":[0,100]}),
        ),
        (
            "logging".into(),
            serde_json::json!({"default":"tap","channels":{"tap":{"driver":"single","path":"tap.log","tap":["customize:orders,prod"]}}}),
        ),
    ]))
}
fn tutorial_routes() -> Result<(), openrust::routing::RoutingError> {
    openrust::support::facades::Route::get("/", tutorial_handler)?;
    Ok(())
}
fn tutorial_handler(
    _: &mut openrust::http::Request,
) -> openrust::http::HttpFuture<'_, Result<openrust::http::Response, openrust::http::HttpError>> {
    Box::pin(async {
        use openrust::support::facades::{Config, Log};
        let context = openrust::log::LogContext::new();
        Config::set("app.name", "After".into())?;
        Log::info("first", &context)?;
        Config::set("app.name", "Late".into())?;
        Log::info("cached", &context)?;
        Log::forget_channel(None)?;
        Log::info("rebuilt", &context)?;
        Ok(openrust::http::Response::from("tap done"))
    })
}
#[tokio::test]
async fn formal_container_tap_example() {
    use openrust::contracts::http::Kernel as _;
    let root = tempfile::tempdir().unwrap();
    let mut kernel = openrust::foundation::http::Kernel::new(
        Application::configure_at(root.path().into())
            .with_config(tutorial_config)
            .with_providers(vec![Box::new(TutorialProvider)])
            .with_route_files(
                openrust::foundation::configuration::Routing::default().web(tutorial_routes),
            )
            .create(),
    );
    kernel.bootstrap().await.unwrap();
    assert!(!root.path().join("tap.log").exists());
    let response = std::sync::Arc::new(kernel)
        .handle_transport(
            axum::http::Request::builder()
                .uri("/")
                .header("host", "localhost")
                .body(openrust::http::Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(response.status(), 200);
    assert_eq!(
        std::fs::read_to_string(root.path().join("tap.log")).unwrap(),
        "After:orders,prod:first\nAfter:orders,prod:cached\nLate:orders,prod:rebuilt\n"
    );
}
