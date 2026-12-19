use std::time::Duration;

use openrust::{
    auth::{
        AuthFuture, AuthIdentifier, AuthResult, Credentials, UserProvider,
        notifications::ResetPassword,
        page,
        passwords::{
            CacheTokenRepository, DatabaseTokenRepository, Password, PasswordResetStatus,
            TokenRepository,
        },
    },
    cache::CacheManager,
    contracts::{
        auth::{Authenticatable, CanResetPassword, ResetCallback, ResetLinkCallback},
        config::Repository,
        container::Container as _,
        foundation::Application as _,
    },
    database::{DatabaseManager, Value},
    foundation::{Application, configuration::Routing},
    hashing::HashManager,
    http::{HttpError, Json},
    routing::{Params, Router},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

#[derive(Clone)]
struct ResetUser(String);

impl Authenticatable for ResetUser {
    fn get_auth_identifier_name(&self) -> &str {
        "email"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        AuthIdentifier::String(self.0.clone())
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
    fn as_password_reset(&self) -> Option<&dyn CanResetPassword> {
        Some(self)
    }
    fn as_password_reset_mut(&mut self) -> Option<&mut dyn CanResetPassword> {
        Some(self)
    }
}

impl CanResetPassword for ResetUser {
    fn get_email_for_password_reset(&self) -> &str {
        &self.0
    }
    fn send_password_reset_notification<'a>(
        &'a self,
        _: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async { Ok(()) })
    }
}

impl openrust::auth::Authenticatable for ResetUser {
    fn __session_user(self) -> AuthResult<Box<dyn Authenticatable>> {
        Ok(Box::new(self))
    }

    type Id = String;
    const LOGIN_FIELD: &'static str = "handle";

    fn auth_id(&self) -> String {
        self.0.clone()
    }
    fn auth_password(&self) -> Option<&openrust::hash::PasswordHash> {
        None
    }
    fn remember_token(&self) -> Option<&str> {
        None
    }
}

struct ResetMembers;

impl UserProvider for ResetMembers {
    type User = ResetUser;

    async fn find(&self, _: &String) -> openrust::Result<Option<ResetUser>> {
        Ok(None)
    }

    async fn find_for_login(&self, _: &str) -> openrust::Result<Option<ResetUser>> {
        panic!("密码重置不应使用登录查找");
    }

    async fn find_by_email(&self, email: &str) -> openrust::Result<Option<ResetUser>> {
        Ok((email == "member@example.test").then(|| ResetUser(email.to_owned())))
    }

    async fn update_password(
        &self,
        _: &ResetUser,
        _: &openrust::hash::PasswordHash,
    ) -> openrust::Result<()> {
        Ok(())
    }

    async fn update_remember_token(&self, _: &ResetUser, _: &str) -> openrust::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn username_provider_sends_and_consumes_reset_links_by_email() {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"}}})),
                ("auth".into(), json!({
                    "defaults":{"passwords":"users"},
                    "passwords":{"users":{"driver":"cache","store":"array","provider":"users","throttle":0}}
                })),
            ].into()))
            .with_services(|services| { services.instance(ResetMembers); })
            .with_auth(|auth, _| { auth.session::<ResetMembers>(); })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.post("/send/{email}", async |Params(email): Params<String>| -> Result<Json<Option<String>>, HttpError> {
                    let credentials = Credentials::new([("email", email.into())], "");
                    let issued = std::sync::Mutex::new(None);
                    let send: &ResetLinkCallback<'_> = &|_, token| {
                        *issued.lock().unwrap() = Some(token.to_owned());
                        Box::pin(async { Ok(None) })
                    };
                    let result = Password::send_reset_link(&credentials, Some(send)).await?;
                    let token = issued.into_inner().unwrap();
                    assert_eq!(token.is_some(), result == PasswordResetStatus::ResetLinkSent);
                    Ok(Json(token))
                });
                router.post("/reset/{token}", async |Params(token): Params<String>| -> Result<Json<bool>, HttpError> {
                    let credentials = Credentials::new([("email", "member@example.test".into())], "");
                    let reset: &ResetCallback<'_> = &|user, password| {
                        assert_eq!(user.get_email_for_password_reset(), "member@example.test");
                        assert_eq!(password, b"new fixture password");
                        Box::pin(async { Ok(()) })
                    };
                    let status = Password::reset(&credentials, &token, b"new fixture password", reset).await?;
                    Ok(Json(status == PasswordResetStatus::PasswordReset))
                });
                Ok(())
            }))
    }).unwrap();
    let sent = app.app().post("/api/send/member@example.test").await;
    sent.assert_ok();
    let token = sent.json().as_str().unwrap().to_owned();
    app.app()
        .post("/api/send/missing@example.test")
        .await
        .assert_ok()
        .assert_exact_json(json!(null));
    let route = format!("/api/reset/{token}");
    app.app()
        .post(&route)
        .await
        .assert_ok()
        .assert_exact_json(json!(true));
    app.app()
        .post(&route)
        .await
        .assert_ok()
        .assert_exact_json(json!(false));
}

#[page(reset_password)]
async fn reset_form(Params(token): Params<String>) -> String {
    format!("reset {token}")
}

async fn send_reset_fixture() -> Result<Json<String>, HttpError> {
    let user = ResetUser("person+alias@example.test".into());
    let reset = ResetPassword::new("fixture+token");
    reset.send_to(&user).await?;
    Ok(Json(reset.url(&user.0)?))
}

async fn reset_mail_opens_the_link(marked: bool, expected_path: &str, expected_page: &str) {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","url":"http://example.test","name":"Example"})),
                    ("mail".into(), json!({"default":"array","mailers":{"array":{"transport":"array"}},"from":{"address":"sender@example.test"}})),
                ]
                .into())
            })
            .with_route_files(Routing::default().routes(move |router: &mut Router| {
                router.get("/mail-reset", send_reset_fixture);
                router
                    .get("/legacy-reset/{token}", || "legacy")
                    .name("password.reset");
                if marked {
                    router.get("/recover/{token}", reset_form);
                }
                Ok(())
            }))
    })
    .unwrap();
    let response = app.get("/mail-reset").await.unwrap();
    response.assert_ok();
    let link: String = response.try_json().unwrap();
    let url = url::Url::parse(&link).unwrap();
    assert_eq!(url.path(), expected_path);
    assert_eq!(
        url.query_pairs().into_owned().collect::<Vec<_>>(),
        vec![("email".into(), "person+alias@example.test".into())]
    );
    let mail = app
        .app()
        .container()
        .make::<openrust::mail::MailManager>()
        .unwrap();
    let mailer = mail.mailer(None).unwrap();
    let messages = mailer.sent().unwrap();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].message.get_text_body().unwrap().contains(&link));
    app.get(&link)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html(expected_page);
}

#[tokio::test]
async fn password_reset_mail_prefers_the_marked_handler_and_opens_the_link() {
    reset_mail_opens_the_link(true, "/recover/fixture%2Btoken", "reset fixture+token").await;
}

#[tokio::test]
async fn password_reset_mail_uses_the_named_route_without_a_marked_handler() {
    reset_mail_opens_the_link(false, "/legacy-reset/fixture+token", "legacy").await;
}

#[tokio::test]
async fn marked_reset_page_requires_a_token_route_parameter() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/recover", reset_form);
            Ok(())
        }))
    })
    .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(
        format!("{error:?}").contains("缺少参数 {token}"),
        "{error:?}"
    );
}

async fn database_reset_tokens(configured: serde_json::Value) {
    let mut app = Application::configure_at(std::env::temp_dir()).create();
    app.boot().await.unwrap();
    let config = app.container().get::<dyn Repository>("config").unwrap();
    config.set("database.default", json!("reset")).unwrap();
    config
        .set("database.connections.reset", configured)
        .unwrap();
    config.set("hashing.driver", json!("bcrypt")).unwrap();
    config.set("hashing.bcrypt.rounds", json!(4)).unwrap();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .drop_if_exists("password_reset_tokens")
        .await
        .unwrap();
    db.get_schema_builder()
        .create("password_reset_tokens", |table| {
            table.string("email", 255).primary();
            table.string("token", 255);
            table.timestamp("created_at", 0);
        })
        .await
        .unwrap();
    let hasher = app
        .container()
        .make::<HashManager>()
        .unwrap()
        .driver(None)
        .unwrap();
    let store = DatabaseTokenRepository::new(
        db.clone(),
        "password_reset_tokens",
        "base64:c2VjcmV0",
        hasher,
        Duration::from_secs(3600),
        Duration::from_secs(60),
    )
    .unwrap();
    let user = ResetUser("one@example.test".into());
    let other = ResetUser("two@example.test".into());
    assert!(!store.recently_created_token(&user).await.unwrap());
    let (first, competing) = tokio::join!(store.issue(&user), store.issue(&user));
    let first = match (first.unwrap(), competing.unwrap()) {
        (Some(token), None) | (None, Some(token)) => token,
        _ => panic!("exactly one concurrent issue must succeed"),
    };
    assert!(store.recently_created_token(&user).await.unwrap());
    let Value::Text(hash) = db
        .table("password_reset_tokens")
        .value_untyped("token")
        .await
        .unwrap()
    else {
        panic!("hash missing");
    };
    assert_ne!(hash, first);
    assert!(hash.starts_with("$2"));
    assert!(store.exists(&user, &first).await.unwrap());
    assert!(!store.exists(&other, &first).await.unwrap());
    let variant = ResetUser("One@example.test".into());
    assert!(!store.exists(&variant, &first).await.unwrap());
    assert!(store.claim(&variant, &first).await.unwrap().is_none());
    assert!(!store.recently_created_token(&variant).await.unwrap());
    match store.create(&variant).await {
        Ok(token) => assert!(store.exists(&variant, &token).await.unwrap()),
        Err(openrust::auth::AuthError::InvalidIdentity) => {}
        Err(error) => panic!("{error:?}"),
    }
    store.delete(&variant).await.unwrap();
    assert!(store.exists(&user, &first).await.unwrap());
    let second = store.create(&user).await.unwrap();
    assert!(!store.exists(&user, &first).await.unwrap());
    assert!(store.exists(&user, &second).await.unwrap());
    let (claim, competing) = tokio::join!(store.claim(&user, &second), store.claim(&user, &second));
    let claim = match (claim.unwrap(), competing.unwrap()) {
        (Some(claim), None) | (None, Some(claim)) => claim,
        _ => panic!("exactly one callback may claim the token"),
    };
    assert!(!store.exists(&user, &second).await.unwrap());
    let mut tx = db.begin_transaction().await.unwrap();
    assert!(
        !DatabaseTokenRepository::revoke_pending(
            &mut tx,
            "password_reset_tokens",
            user.get_email_for_password_reset()
        )
        .await
        .unwrap()
    );
    tx.rollback().await.unwrap();
    store
        .finish(user.get_email_for_password_reset(), claim, false)
        .await
        .unwrap();
    assert!(store.exists(&user, &second).await.unwrap());
    let claim = store.claim(&user, &second).await.unwrap().unwrap();
    let third = store.create(&user).await.unwrap();
    store
        .finish(user.get_email_for_password_reset(), claim, false)
        .await
        .unwrap();
    assert!(!store.exists(&user, &second).await.unwrap());
    assert!(store.exists(&user, &third).await.unwrap());
    let unrelated = store.create(&other).await.unwrap();
    for commit in [false, true] {
        let mut tx = db.begin_transaction().await.unwrap();
        assert!(
            DatabaseTokenRepository::revoke_pending(
                &mut tx,
                "password_reset_tokens",
                other.get_email_for_password_reset()
            )
            .await
            .unwrap()
        );
        if commit {
            tx.commit().await.unwrap()
        } else {
            tx.rollback().await.unwrap()
        }
        assert_eq!(store.exists(&other, &unrelated).await.unwrap(), !commit);
        assert!(store.exists(&user, &third).await.unwrap());
    }
    db.table("password_reset_tokens")
        .update(openrust::database::query::Record::from([(
            "created_at".into(),
            "2000-01-01 00:00:00".into(),
        )]))
        .await
        .unwrap();
    assert!(!store.exists(&user, &third).await.unwrap());
    assert!(!store.recently_created_token(&user).await.unwrap());
    store.delete_expired().await.unwrap();
    assert_eq!(
        db.table("password_reset_tokens")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn sqlite_reset_tokens_are_hashed_replaced_throttled_and_expired() {
    database_reset_tokens(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn postgres_reset_tokens_are_hashed_replaced_throttled_and_expired() {
    if let Ok(url) = std::env::var("TEST_RESET_POSTGRES_URL") {
        database_reset_tokens(json!({"url":url})).await;
    } else {
        assert!(std::env::var_os("REQUIRE_RESET_POSTGRES").is_none());
    }
}

#[tokio::test]
async fn mysql_reset_tokens_are_hashed_replaced_throttled_and_expired() {
    if let Ok(url) = std::env::var("TEST_RESET_MYSQL_URL") {
        database_reset_tokens(json!({"url":url})).await;
    } else {
        assert!(std::env::var_os("REQUIRE_RESET_MYSQL").is_none());
    }
}

#[tokio::test]
async fn cache_reset_tokens_obey_redis_ttl_and_user_scope() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        assert!(
            std::env::var_os("REQUIRE_REDIS").is_none(),
            "Redis fixture is required"
        );
        return;
    };
    let port: u16 = port.parse().unwrap();
    let mut app = Application::configure_at(std::env::temp_dir()).create();
    app.boot().await.unwrap();
    let config = app.container().get::<dyn Repository>("config").unwrap();
    config
        .set("database.redis.default.port", json!(port))
        .unwrap();
    config
        .set(
            "cache.prefix",
            json!(format!("reset-{:016x}:", fastrand::u64(..))),
        )
        .unwrap();
    config
        .set(
            "cache.stores.redis",
            json!({"driver":"redis","connection":"default"}),
        )
        .unwrap();
    config.set("hashing.driver", json!("bcrypt")).unwrap();
    config.set("hashing.bcrypt.rounds", json!(4)).unwrap();
    let cache = app
        .container()
        .make::<CacheManager>()
        .unwrap()
        .store(Some("redis"))
        .unwrap();
    let hasher = app
        .container()
        .make::<HashManager>()
        .unwrap()
        .driver(None)
        .unwrap();
    let store = CacheTokenRepository::new(
        cache,
        "secret",
        hasher,
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .unwrap();
    let user = ResetUser("one@example.test".into());
    let other = ResetUser("two@example.test".into());
    let token = store.create(&user).await.unwrap();
    assert!(store.recently_created_token(&user).await.unwrap());
    assert!(!store.exists(&other, &token).await.unwrap());
    assert!(store.exists(&user, &token).await.unwrap());
    tokio::time::timeout(Duration::from_secs(3), async {
        while store.exists(&user, &token).await.unwrap() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(!store.recently_created_token(&user).await.unwrap());
    let next = store.create(&user).await.unwrap();
    let (claim, competing) = tokio::join!(store.claim(&user, &next), store.claim(&user, &next));
    let claim = match (claim.unwrap(), competing.unwrap()) {
        (Some(claim), None) | (None, Some(claim)) => claim,
        _ => panic!("exactly one callback may claim the Redis token"),
    };
    store
        .finish(user.get_email_for_password_reset(), claim, false)
        .await
        .unwrap();
    let claim = store.claim(&user, &next).await.unwrap().unwrap();
    store
        .finish(user.get_email_for_password_reset(), claim, true)
        .await
        .unwrap();
    assert!(!store.exists(&user, &next).await.unwrap());
}
