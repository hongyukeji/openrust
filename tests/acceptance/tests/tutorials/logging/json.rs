use crate::doc_temp as tempfile;
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::{Log, Route},
};
fn routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/", handle)?;
    Ok(())
}
fn handle(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Log::info(
            "formal-config {id}",
            &openrust::log::LogContext::from_iter([("id".into(), 42.into())]),
        )?;
        Ok(Response::from("<p>formal</p>").with_header("Content-Type", "text/html; charset=utf-8"))
    })
}
fn config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<std::collections::BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let channel: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("channel.json")).unwrap()).unwrap();
    Ok(std::collections::BTreeMap::from([
        (
            "app".into(),
            serde_json::json!({"env":"production","key":"a".repeat(32)}),
        ),
        (
            "session".into(),
            serde_json::json!({"driver":"array","lottery":[0,100]}),
        ),
        (
            "logging".into(),
            serde_json::json!({"default":"formal","channels":{"formal":channel}}),
        ),
    ]))
}
#[tokio::test]
async fn formal_json_configuration() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("channel.json"), SETTINGS).unwrap();
    let mut kernel = Kernel::new(
        Application::configure_at(root.path().into())
            .with_config(config)
            .with_route_files(Routing::default().web(routes))
            .create(),
    );
    kernel.bootstrap().await.unwrap();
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
    assert!(
        response.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let text = String::from_utf8(
        axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    if BROWSER {
        assert!(text.contains("<script>") && text.contains("formal-config"));
    } else {
        let html =
            std::fs::read_to_string(root.path().join("storage/logs/formatted.html")).unwrap();
        assert!(html.contains("formal-config 42") && html.contains("memory_usage"));
        assert!(!text.contains("<script>"));
    }
}
