use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, StatusCode},
    routing::RoutingError,
    support::facades::{Route, View},
    testing::TestApp,
};
use openrust_chat::ChatServiceProvider;
use openrust_reverb::ReverbServiceProvider;
use serde_json::json;

fn register_login(path: &str) -> Result<(), RoutingError> {
    Route::get(path, || async { "登录" })?.name("login")?;
    Route::get("/chat-template", || async {
        Ok::<_, HttpError>(View::render_inline(
            include_str!("../resources/views/chat.blade.html"),
            &[
                "user_id",
                "csrf_token",
                "reverb_key",
                "reverb_host",
                "reverb_port",
                "reverb_path",
            ]
            .into_iter()
            .map(|name| (name.into(), "".into()))
            .collect(),
        )?)
    })?;
    Ok(())
}

#[tokio::test]
async fn chat_routes_are_registered_only_when_enabled() {
    for (enabled, login_path) in [
        (false, None),
        (true, None),
        (true, Some("/login")),
        (true, Some("/auth/login")),
        (true, Some("/accounts/sign-in")),
    ] {
        let mut app = TestApp::create(move |builder| {
            let mut providers: Vec<Box<dyn openrust::support::ServiceProvider>> =
                vec![Box::new(ReverbServiceProvider)];
            if enabled {
                providers.push(Box::new(ChatServiceProvider));
            }
            builder
                .with_config(|_, _| {
                    Ok([
                        (
                            "app".into(),
                            json!({"env":"testing","debug":true,"locale":"en","fallback_locale":"en","key":"12345678901234567890123456789012"}),
                        ),
                        ("session".into(), json!({"driver":"array"})),
                        (
                            "auth".into(),
                            json!({
                                "defaults":{"guard":"web"},
                                "guards":{"web":{"driver":"session","provider":"users"}},
                                "providers":{"users":{"driver":"database","table":"users"}}
                            }),
                        ),
                    ]
                    .into())
                })
                .with_providers(providers)
                .with_routing(Routing::default().web(match login_path {
                    Some("/login") => || register_login("/login"),
                    Some("/auth/login") => || register_login("/auth/login"),
                    Some(_) => || register_login("/accounts/sign-in"),
                    None => || Ok(()),
                }))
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
            if let Some(path) = login_path {
                assert_eq!(page.status(), StatusCode::FOUND);
                assert_eq!(
                    page.headers()["location"],
                    format!("http://example.test{path}")
                );
                assert_eq!(
                    app.get(&format!("http://example.test{path}"))
                        .await
                        .unwrap()
                        .status(),
                    StatusCode::OK
                );
                app.get("http://example.test/chat-template")
                    .await
                    .unwrap()
                    .assert_ok()
                    .assert_see_html([
                        "src=\"http://example.test/chat/client.js\"",
                        "data-directory=\"http://example.test/chat/directory\"",
                        "data-message-history=\"http://example.test/chat/messages/__chat_kind__/__chat_id__\"",
                        "data-message-send=\"http://example.test/chat/messages/__chat_kind__/__chat_id__\"",
                        "data-broadcast-auth=\"http://example.test/chat/broadcasting/auth\"",
                        "data-create-room=\"http://example.test/chat/rooms\"",
                    ].as_slice());
            } else {
                assert_eq!(
                    page.status(),
                    StatusCode::UNAUTHORIZED,
                    "{}",
                    String::from_utf8_lossy(page.body())
                );
                assert!(!page.headers().contains_key("location"));
            }
        } else {
            assert_eq!(
                asset.status(),
                StatusCode::NOT_FOUND,
                "{}",
                String::from_utf8_lossy(asset.body())
            );
            assert_eq!(
                page.status(),
                StatusCode::NOT_FOUND,
                "{}",
                String::from_utf8_lossy(page.body())
            );
        }
    }
}
