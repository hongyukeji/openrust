use openrust::{
    config::{ConfigError, Environment},
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    support::facades::Route,
    testing::TestApp,
};
use serde_json::{Value, json};

#[openrust::config::section(key = "api")]
fn api(environment: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({ "prefix": environment.get_utf8("SECTION_REPLACEMENT_PREFIX")?.unwrap_or("v2") }))
}

#[tokio::test]
async fn section_replacement_updates_http_routing_and_artisan_configuration() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    ("api".into(), json!({"prefix":"original","unused":true})),
                ]
                .into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_routing(Routing::default().api(|| {
                Route::get("/probe", || async { "replacement" })?;
                Ok(())
            }))
    })
    .unwrap();
    std::fs::write(app.root().join(".env"), "SECTION_REPLACEMENT_PREFIX=v2\n").unwrap();
    app.get("/v2/probe")
        .await
        .unwrap()
        .assert_see("replacement", false);
    app.get("/original/probe")
        .await
        .unwrap()
        .assert_status(http::StatusCode::NOT_FOUND);
    assert_eq!(
        app.app().config().unwrap().get("api"),
        Some(json!({"prefix":"v2"}))
    );
    let output = app.artisan(["config:show", "api"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("v2"), "{}", output.stdout);
}
