use std::sync::Arc;

use openrust::{
    auth::{Auth, AuthIdentifier},
    contracts::auth::Authenticatable,
    foundation::configuration::Routing,
    http::{HttpError, StatusCode, UserResolver},
    routing::RoutingError,
    support::facades::{App, Db, Lang, Route, View},
    testing::{MakesHttpRequests, TestApp},
};
use openrust_chat::ChatServiceProvider;
use openrust_reverb::ReverbServiceProvider;
use serde_json::json;

struct AnnouncementReader(u64);

impl Authenticatable for AnnouncementReader {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.0.into()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}

fn register_login(path: &str) -> Result<(), RoutingError> {
    Route::get(path, || async { "登录" })?.name("login")?;
    Route::get("/chat-template", || async {
        let locale = App::current_locale()?;
        let direction = if locale == "ar" { "rtl" } else { "ltr" };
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
            .chain([("direction".into(), direction.into())])
            .collect(),
        )?)
    })?;
    Ok(())
}

async fn migrated_chat_app() -> TestApp {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({
                            "env":"testing","locale":"en","fallback_locale":"en",
                            "key":"12345678901234567890123456789012"
                        }),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                    (
                        "database".into(),
                        json!({"default":"sqlite","connections":{"sqlite":{
                            "driver":"sqlite","database":":memory:","max_connections":1
                        }}}),
                    ),
                ]
                .into())
            })
            .with_providers(vec![Box::new(ChatServiceProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app
}

#[tokio::test]
async fn send_all_persists_one_announcement_when_reverb_is_unavailable() {
    let mut app = migrated_chat_app().await;
    app.app().set_locale("ja").await.unwrap();
    let help = app.artisan(["chat:send", "--help"]).await;
    help.assert_successful();
    assert!(
        help.stdout
            .contains("指定したユーザーにプラットフォームメッセージを送信"),
        "{}",
        help.stdout
    );
    app.artisan(["chat:send-all", "今晚维护"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let rows = Db::table("chat_messages")
                .unwrap()
                .get_rows()
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].get("conversation"), Some(&"announcement".into()));
            assert_eq!(
                rows[0].get("sender_id"),
                Some(&openrust::database::Value::Null)
            );
            assert_eq!(rows[0].get("body"), Some(&"今晚维护".into()));
            Auth::resolve_users_using(UserResolver(Arc::new(|request, _| {
                let reader = request.uri().query().and_then(|query| match query {
                    "reader=1" => Some(1),
                    "reader=2" => Some(2),
                    _ => None,
                });
                Box::pin(async move {
                    Ok(reader
                        .map(|id| Arc::new(AnnouncementReader(id)) as Arc<dyn Authenticatable>))
                })
            })))
            .unwrap();
        })
        .await;

    let history = "http://example.test/chat/messages/announcement/all";
    app.get(history)
        .await
        .unwrap()
        .assert_status(StatusCode::UNAUTHORIZED);
    for reader in [1, 2] {
        app.get(&format!("{history}?reader={reader}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("messages.0.body", json!("今晚维护"))
            .assert_json_count_at("messages", 1);
    }
}

#[tokio::test]
async fn room_and_message_http_writes_return_the_persisted_string_ids() {
    let app = migrated_chat_app().await;
    app.app()
        .scope(async {
            Auth::resolve_users_using(UserResolver(Arc::new(|_, _| {
                Box::pin(async {
                    Ok(Some(
                        Arc::new(AnnouncementReader(42)) as Arc<dyn Authenticatable>
                    ))
                })
            })))
            .unwrap();
        })
        .await;
    let created = app
        .app()
        .post("http://example.test/chat/rooms")
        .json(json!({"name":"Project chat"}))
        .await;
    created.assert_status(StatusCode::CREATED);
    let room = created.json();
    let room_id = room["id"].as_str().unwrap();
    assert_eq!(room["name"], "Project chat");

    let url = format!("http://example.test/chat/messages/room/{room_id}");
    let sent = app
        .app()
        .post(&url)
        .json(json!({"body":"Ready to proceed"}))
        .await;
    sent.assert_status(StatusCode::CREATED);
    let message = sent.json();
    let message_id = message["id"].as_str().unwrap();
    assert_eq!(message["sender_id"], "42");
    assert_eq!(message["realtime"], false);

    app.app()
        .get(&url)
        .await
        .assert_ok()
        .assert_json_count_at("messages", 1)
        .assert_json_path("messages.0.id", json!(message_id))
        .assert_json_path("messages.0.body", json!("Ready to proceed"));
    app.app()
        .scope(async {
            for (table, id) in [("chat_rooms", room_id), ("chat_messages", message_id)] {
                let id = id.parse::<i64>().unwrap();
                assert!(id > 0);
                assert!(
                    Db::table(table)
                        .unwrap()
                        .filter(openrust::database::col("id").eq(id))
                        .exists()
                        .await
                        .unwrap()
                );
            }
        })
        .await;
}

#[tokio::test]
async fn chat_page_renders_every_bundled_locale() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_providers(vec![Box::new(ChatServiceProvider)])
            .with_route_files(Routing::default().web(|| register_login("/login")))
    })
    .unwrap();
    app.boot().await.unwrap();
    for locale in [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant",
    ] {
        app.app().set_locale(locale).await.unwrap();
        let expected: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("lang/{locale}/messages.json")),
            )
            .unwrap(),
        )
        .unwrap();
        let direction = if locale == "ar" { "rtl" } else { "ltr" };
        let response = app.get("http://example.test/chat-template").await.unwrap();
        response
            .assert_ok()
            .assert_see_html(&format!("<html lang=\"{locale}\" dir=\"{direction}\">"))
            .assert_see_with_escape(expected["title"].as_str().unwrap(), true)
            .assert_see_with_escape(expected["expired"].as_str().unwrap(), true)
            .assert_dont_see_html("chat::messages.");
    }
    app.app()
        .scope(async {
            assert_eq!(
                Lang::get("chat::messages.title", &Default::default(), Some("sv")).unwrap(),
                "Chat room"
            );
        })
        .await;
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
                .with_route_files(Routing::default().web(match login_path {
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
                    .assert_see_with_escape([
                        "src=\"http://example.test/chat/client.js\"",
                        "data-directory=\"http://example.test/chat/directory\"",
                        "data-message-history=\"http://example.test/chat/messages/__chat_kind__/__chat_id__\"",
                        "data-message-send=\"http://example.test/chat/messages/__chat_kind__/__chat_id__\"",
                        "data-broadcast-auth=\"http://example.test/chat/broadcasting/auth\"",
                        "data-create-room=\"http://example.test/chat/rooms\"",
                    ], false);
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
