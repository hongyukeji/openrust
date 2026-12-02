use openrust::{
    contracts::http::Kernel as _, foundation::configuration::Routing, support::facades::Route,
    testing::TestApp,
};
use serde_json::{Value, json};

#[tokio::test]
async fn booted_http_keeps_routes_available_to_artisan_and_another_kernel() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_routing(Routing::default().web(|| {
                Route::get("/catalog-probe", || "ready")?.name("catalog-probe")?;
                Ok(())
            }))
    })
    .unwrap();
    let before = app.artisan(["route:list", "--json", "-vv"]).await;
    before.assert_successful();
    let expected: Value = serde_json::from_str(&before.stdout).unwrap();
    assert!(
        expected
            .as_array()
            .unwrap()
            .iter()
            .any(|route| route["name"] == "catalog-probe")
    );

    app.get("/catalog-probe")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("ready");
    let mut second = app.http_kernel();
    second.bootstrap().await.unwrap();

    let after = app.artisan(["route:list", "--json", "-vv"]).await;
    after.assert_successful();
    assert_eq!(
        serde_json::from_str::<Value>(&after.stdout).unwrap(),
        expected
    );
    app.artisan(["route:cache"]).await.assert_successful();
    let path = app.app().get_cached_routes_path().unwrap().to_owned();
    assert!(path.is_file());
    app.artisan(["route:clear"]).await.assert_successful();
    assert!(!path.exists());
}
