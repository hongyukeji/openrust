use openrust::{http::StatusCode, testing::TestApp};
use openrust_chat::ChatServiceProvider;
use openrust_reverb::ReverbServiceProvider;
use serde_json::json;

#[tokio::test]
async fn chat_routes_are_registered_only_when_enabled() {
    for enabled in [false, true] {
        let mut app = TestApp::create(|builder| {
            let mut providers: Vec<Box<dyn openrust::support::ServiceProvider>> =
                vec![Box::new(ReverbServiceProvider)];
            if enabled {
                providers.push(Box::new(ChatServiceProvider));
            }
            builder
                .with_config(move |_, _| {
                    Ok([
                        (
                            "app".into(),
                            json!({"env":"testing","key":"12345678901234567890123456789012"}),
                        ),
                        ("session".into(), json!({"driver":"array"})),
                    ]
                    .into())
                })
                .with_providers(providers)
        })
        .unwrap();
        app.boot().await.unwrap();

        let asset = app.get("http://example.test/chat/client.js").await.unwrap();
        let page = app.get("http://example.test/chat").await.unwrap();
        if enabled {
            assert_eq!(asset.status(), StatusCode::OK);
            assert_eq!(
                asset.headers()["content-type"],
                "text/javascript; charset=utf-8"
            );
            assert!(page.status().is_redirection());
            assert!(
                page.headers()["location"]
                    .to_str()
                    .unwrap()
                    .ends_with("/login")
            );
        } else {
            assert_eq!(asset.status(), StatusCode::NOT_FOUND);
            assert_eq!(page.status(), StatusCode::NOT_FOUND);
        }
    }
}
