mod user {
    include!("../../app/models/user.rs");
}
type User = user::User;

use openrust::{
    auth::{AuthManager, guard::Auth},
    contracts::{
        auth::{MustVerifyEmail, StatefulGuard as _},
        container::Container as _,
        foundation::Application as _,
        hashing::Hasher,
    },
    database::{
        Connection, DatabaseFuture, DatabaseManager, DatabaseResult, Value,
        eloquent::{
            Model,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
    },
    hash::{HashOptions, Password},
    http::{Body, HttpError, HttpFuture, Json, Request, Response},
    model::{Changes, Hooks, Users, model},
    routing::Router,
    testing::{TestApp, TestResponse},
    validation::Valid,
};
use serde_json::json;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct UserUpdates(Arc<Mutex<Vec<ModelEvent>>>);

struct AdvanceVersion;

impl ModelEventListener<User> for AdvanceVersion {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        _: &'a mut User,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            // 在读取用户之后、发送改密 SQL 之前模拟另一请求撤销凭据。
            connection
                .statement(
                    "UPDATE users SET credential_version = 2 WHERE id = 7 AND credential_version = 1",
                    &[],
                )
                .await?;
            Ok(ModelEventResponse::Continue)
        })
    }
}

impl ModelEventListener<User> for UserUpdates {
    fn handle<'a>(
        &'a self,
        event: ModelEvent,
        _: &'a mut User,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        self.0.lock().unwrap().push(event);
        Box::pin(async { Ok(ModelEventResponse::Continue) })
    }
}

#[openrust::input]
#[validate(anyone)]
struct Credentials {
    email: String,
    password: Password,
    #[serde(default)]
    remember: bool,
}

async fn login(auth: Auth<User>, Valid(form): Valid<Credentials>) -> Result<Json<bool>, HttpError> {
    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;
    Ok(Json(auth.check().await?))
}

#[openrust::input]
#[validate(authenticated)]
struct PasswordChange {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
}

async fn update_password(
    auth: Auth<User>,
    Valid(form): Valid<PasswordChange>,
) -> Result<Json<bool>, HttpError> {
    auth.update_password(&form.password).await?;
    Ok(Json(auth.check_password(&form.password).await?))
}

async fn identity(auth: Auth<User>) -> Result<Json<serde_json::Value>, HttpError> {
    let id: Option<u64> = auth.id().await?;
    Ok(Json(json!({"id":id})))
}

fn legacy_login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        openrust::auth::Auth::session_guard(request, Some("legacy"))?
            .login_using_id(&7_u64.into(), false)
            .await?
            .ok_or(HttpError::Unauthenticated)?;
        Ok(Response::no_content())
    })
}

fn session_cookie(response: &TestResponse) -> &str {
    cookie(response, "auth_session")
}

fn cookie<'a>(response: &'a TestResponse, name: &str) -> &'a str {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|line| line.to_str().ok())
        .find(|line| line.split_once('=').is_some_and(|(key, _)| key == name))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    base(builder).with_auth(|auth, config| {
        assert_eq!(config.get("auth.guards.api.driver"), Some(json!("token")));
        auth.session::<Users<User>>();
    })
}

fn base(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            let connection = std::env::var("TEST_TYPED_AUTH_DATABASE_URL")
                .map(|url| json!({"url":url}))
                .unwrap_or_else(|_| json!({"driver":"sqlite","database":":memory:"}));
            Ok([
                (
                    "app".into(),
                    json!({"locale":"en","key":"a".repeat(32),"url":"http://example.test"}),
                ),
                (
                    "session".into(),
                    json!({"driver":"array","cookie":"auth_session","lottery":[0,100]}),
                ),
                (
                    "cache".into(),
                    json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                ),
                (
                    "database".into(),
                    json!({"default":"fixture","connections":{"fixture":connection}}),
                ),
                (
                    "hashing".into(),
                    json!({"driver":"bcrypt","bcrypt":{"rounds":4}}),
                ),
                (
                    "auth".into(),
                    json!({
                        "guards":{
                            "web":{"remember_duration":39},
                            "api":{"driver":"token","provider":"users"},
                            "legacy":{"driver":"session","provider":"users"}
                        },
                        "providers":{"users":{"connection":"fixture"}}
                    }),
                ),
            ]
            .into())
        })
        .with_route_files(Routing::default().web(|router: &mut Router| {
            router.post("/login", login);
            router.post("/logout", |auth: Auth<User>| async move {
                auth.logout().await?;
                Ok::<_, HttpError>(Json(true))
            });
            router.post("/password", update_password);
            router.get("/account", identity).middleware_name("auth");
            router.post("/legacy/login", legacy_login);
            router
                .get("/legacy/account", identity)
                .middleware_name("auth:legacy");
            Ok(())
        }))
}

#[model(table = "mapped_accounts")]
#[derive(openrust::auth::Authenticatable, openrust::auth::MustVerifyEmail)]
struct MappedAccount {
    id: u64,
    #[column("login_name")]
    #[auth(username)]
    handle: String,
    #[column("contact")]
    email: String,
    #[column("confirmed_at")]
    email_verified_at: Option<openrust::time::Timestamp>,
    #[column("password_hash")]
    #[serde(skip)]
    password: openrust::hash::PasswordHash,
    #[column("persistent_token")]
    #[serde(skip)]
    remember_token: Option<openrust::auth::RememberToken>,
}

#[openrust::auth::page(verify_email)]
async fn mapped_verification(
    verification: openrust::auth::EmailVerification<MappedAccount>,
) -> Result<Json<u64>, HttpError> {
    Ok(Json(verification.verify().await?.id))
}

#[openrust::input]
#[validate(anyone)]
struct MappedLogin {
    handle: String,
    password: Password,
}

async fn mapped_login(
    auth: Auth<MappedAccount>,
    Valid(form): Valid<MappedLogin>,
) -> Result<Json<u64>, HttpError> {
    let user = auth
        .attempt(&form.handle, &form.password)
        .remember(true)
        .await?;
    Ok(Json(user.id))
}

async fn mapped_reset(
    passwords: openrust::auth::Passwords<MappedAccount>,
    Json(token): Json<Option<String>>,
) -> openrust::Result<Json<Option<String>>> {
    let email = "next@example.test";
    if let Some(token) = token {
        let account = passwords
            .reset(email, &token, &Password::from("reset-password"))
            .await?;
        assert_eq!(account.id, 7);
        return Ok(Json(None));
    }
    passwords
        .send_reset_link_with("first@example.test", |_, _| async {
            panic!("旧邮箱不应收到重置链接")
        })
        .await?;
    let mut issued = None;
    passwords
        .send_reset_link_with(email, |account, token| {
            assert_eq!(account.id, 7);
            issued = Some(token);
            async { Ok(()) }
        })
        .await?;
    Ok(Json(issued))
}

#[tokio::test]
async fn mapped_provider_checks_identity_and_updates_only_the_selected_columns() {
    use openrust::auth::{AuthConfig, Registry};
    use openrust::support::facades::App;
    let mut config = AuthConfig::default();
    config.session::<Users<MappedAccount>>();
    let (registry, problems) = config.finish().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("verify_email"))
    );
    registry.definition::<MappedAccount>().unwrap();
    assert!(registry.definition::<User>().is_err());
    let mut duplicate = AuthConfig::default();
    duplicate
        .session::<Users<MappedAccount>>()
        .session::<Users<User>>();
    assert!(duplicate.finish().is_err());

    let mut app = TestApp::create(|builder| {
        base(builder)
            .registered(|app| {
                app.config()?.set(
                    "database.connections.empty",
                    json!({"driver":"sqlite","database":":memory:"}),
                )?;
                app.config()?.set("database.default", json!("empty"))?;
                Ok(())
            })
            .with_auth(|auth, _| {
                auth.session::<Users<MappedAccount>>()
                    .discover(env!("CARGO_CRATE_NAME"));
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/mapped/verify/{id}/{hash}", mapped_verification);
                router.post("/mapped/login", mapped_login);
                router.post("/mapped/reset", mapped_reset);
                router.get("/mapped/me", |auth: Auth<MappedAccount>| async move {
                    Ok::<_, HttpError>(Json(
                        auth.user().await?.ok_or(HttpError::Unauthenticated)?.id,
                    ))
                });
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app().scope(async {
        let container = App::get_container().unwrap();
        let db = container.make::<DatabaseManager>().unwrap().connection(Some("fixture")).unwrap();
        db.statement("CREATE TABLE mapped_accounts (id BIGINT PRIMARY KEY, login_name VARCHAR(64), contact VARCHAR(191), confirmed_at TIMESTAMP NULL, password_hash VARCHAR(128), persistent_token VARCHAR(128))", &[]).await.unwrap();
        let hash = container.make::<dyn Hasher>().unwrap().make(b"secret", &HashOptions::default()).await.unwrap();
        db.statement("INSERT INTO mapped_accounts (id, login_name, contact, password_hash) VALUES (7,'alice','first@example.test',?)", &[hash.clone().into()]).await.unwrap();
        let registry = container.make::<Registry>().unwrap();
        assert!(registry.definition::<User>().is_err());
        let definition = registry.definition::<MappedAccount>().unwrap();
        let users = (definition.provider)(container).await.unwrap();
        let first = users.find_for_login("alice").await.unwrap().unwrap();
        assert_eq!(first.id, 7);
        assert_eq!(first.password.as_str(), hash);
        assert!(users.find_for_login("first@example.test").await.unwrap().is_none());
        assert_eq!(users.find_by_email("first@example.test").await.unwrap().unwrap().id, 7);
        db.statement("UPDATE mapped_accounts SET contact = 'next@example.test' WHERE id = 7", &[]).await.unwrap();
        assert!(users.mark_email_as_verified(&first).await.is_err());
        users.update_remember_token(&first, "token-7").await.unwrap();
        let current = users.find(&7).await.unwrap().unwrap();
        assert_eq!(current.email, "next@example.test");
        assert_eq!(current.password.as_str(), hash);
        assert_eq!(current.remember_token.as_ref().unwrap().as_str(), "token-7");
        assert!(current.email_verified_at.is_none());
        users.mark_email_as_verified(&current).await.unwrap();
        assert!(users.find(&7).await.unwrap().unwrap().email_verified_at.is_some());
    }).await;
    let login = |password: &str| {
        axum::http::Request::post("/mapped/login")
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"handle":"alice", "password":password}).to_string(),
            ))
            .unwrap()
    };
    app.call(login("incorrect"))
        .await
        .unwrap()
        .assert_status(422)
        .assert_json_validation_errors(&["handle"]);
    let signed_in = app.call(login("secret")).await.unwrap();
    signed_in.assert_ok().assert_exact_json(json!(7));
    for value in [
        session_cookie(&signed_in),
        cookie(&signed_in, "remember_web"),
    ] {
        app.call(
            axum::http::Request::get("/mapped/me")
                .header("cookie", value)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!(7));
    }
    let reset = |token: Option<&str>| {
        axum::http::Request::post("/mapped/reset")
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(Body::from(json!(token).to_string()))
            .unwrap()
    };
    let issued = app.call(reset(None)).await.unwrap();
    let token = issued.assert_ok().json().as_str().unwrap().to_owned();
    app.call(reset(Some(&token))).await.unwrap().assert_ok();
    app.call(reset(Some(&token)))
        .await
        .unwrap()
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    app.call(login("secret")).await.unwrap().assert_status(422);
    app.call(login("reset-password")).await.unwrap().assert_ok();
}

#[model(hooks, table = "hook_users")]
#[derive(openrust::auth::Authenticatable)]
struct HookUser {
    id: u64,
    email: String,
    #[serde(skip)]
    password: openrust::hash::PasswordHash,
    #[serde(skip)]
    remember_token: Option<openrust::auth::RememberToken>,
    marker: String,
    email_verified_at: Option<openrust::time::Timestamp>,
    updated_at: Option<openrust::time::Timestamp>,
}

impl MustVerifyEmail for HookUser {
    fn has_verified_email(&self) -> bool {
        self.email_verified_at.is_some()
    }

    fn mark_email_as_verified(
        &mut self,
    ) -> openrust::auth::AuthFuture<'_, openrust::auth::AuthResult<bool>> {
        Box::pin(openrust::auth::email_verification::set_verification(
            self,
            true,
            "email",
            "email_verified_at",
            "updated_at",
        ))
    }

    fn mark_email_as_unverified(
        &mut self,
    ) -> openrust::auth::AuthFuture<'_, openrust::auth::AuthResult<bool>> {
        unreachable!()
    }

    fn send_email_verification_notification(
        &self,
    ) -> openrust::auth::AuthFuture<'_, openrust::auth::AuthResult<()>> {
        unreachable!()
    }

    fn get_email_for_verification(&self) -> &str {
        &self.email
    }
}

impl Hooks for HookUser {
    async fn updating(&mut self, changes: &Changes<Self>) -> DatabaseResult<()> {
        if changes.has(Self::email_verified_at) {
            match self.marker.as_str() {
                "blocked" => {
                    return Err(openrust::database::DatabaseError::InvalidQuery("拒绝验证"));
                }
                "redirect" => self.email = "other@example.test".into(),
                "cancel" => self.email_verified_at = None,
                _ => {}
            }
            self.marker = "verified".into();
            return Ok(());
        }
        assert!(changes.has(Self::password));
        if self.marker == "cancel" {
            self.password = changes.old(Self::password).clone();
        }
        if self.marker == "blocked" {
            return Err(openrust::database::DatabaseError::InvalidQuery("禁止改密"));
        }
        self.marker = "changed".into();
        Ok(())
    }
}

#[tokio::test]
async fn password_updates_respect_model_hooks() {
    let mut app = TestApp::create(|builder| {
        base(builder).with_auth(|auth, _| {
            auth.session::<Users<HookUser>>();
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let container = app.app().container();
    let connection = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection.statement(
        "CREATE TABLE hook_users (id INTEGER PRIMARY KEY, email VARCHAR(191), password VARCHAR(128), remember_token VARCHAR(128), marker VARCHAR(32), email_verified_at TIMESTAMP NULL, updated_at TIMESTAMP NULL)",
        &[],
    ).await.unwrap();
    let hasher = container.make::<dyn Hasher>().unwrap();
    let old = hasher.make(b"old", &HashOptions::default()).await.unwrap();
    let new = hasher.make(b"new", &HashOptions::default()).await.unwrap();
    connection.statement(
        "INSERT INTO hook_users (id, email, password, marker) VALUES (7, 'a@example.test', ?, 'active'), (8, 'b@example.test', ?, 'blocked'), (9, 'c@example.test', ?, 'cancel'), (10, 'd@example.test', ?, 'redirect')",
        &vec![Value::from(old.clone()); 4],
    ).await.unwrap();
    let provider = container
        .make::<AuthManager>()
        .unwrap()
        .create_user_provider("users")
        .unwrap();
    for id in [7_u64, 8, 9] {
        let user = provider.retrieve_by_id(&id.into()).await.unwrap().unwrap();
        let result = provider.update_password_hash(user.as_ref(), &new).await;
        if id == 7 {
            assert_eq!(
                result.unwrap().unwrap().get_auth_password(),
                Some(new.as_str())
            );
        } else {
            assert!(result.is_err());
        }
    }
    assert_eq!(
        connection
            .scalar(
                "SELECT COUNT(*) FROM hook_users WHERE (id = 7 AND marker = 'changed' AND password = ? AND updated_at IS NOT NULL) OR (((id = 8 AND marker = 'blocked') OR (id = 9 AND marker = 'cancel')) AND password = ? AND updated_at IS NULL)",
                &[new.into(), old.into()],
            )
            .await
            .unwrap(),
        Value::Integer(3)
    );
    for id in 7_u64..=10 {
        let mut user = HookUser::query_on(&connection)
            .find(id)
            .await
            .unwrap()
            .unwrap();
        let result = user.mark_email_as_verified().await;
        if id == 8 {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), id == 7);
        }
        assert_eq!(user.has_verified_email(), id == 7);
        let saved = HookUser::query_on(&connection)
            .find(id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.has_verified_email(), id == 7);
        assert_eq!(saved.updated_at.is_some(), id == 7);
        assert_eq!(saved.email, user.email);
        assert_eq!(
            saved.marker,
            if id == 7 { "verified" } else { &user.marker }
        );
    }
}

#[tokio::test]
async fn encrypted_sessions_and_recallers_cross_only_the_configured_rotation_window() {
    let root = TestApp::create(configure).unwrap();
    let file = root.root().join("rotation.sqlite");
    std::fs::File::create_new(&file).unwrap();
    let node = |key: &str, previous: Vec<String>| {
        let key = key.to_owned();
        let file = file.clone();
        TestApp::create(move |builder| {
            configure(builder).registered(move |app| {
                let config = app.config()?;
                config.set(
                    "database.connections.fixture",
                    json!({"driver":"sqlite","database":file}),
                )?;
                config.set("app.key", json!(key))?;
                config.set("app.previous_keys", json!(previous))?;
                config.set("session.driver", json!("database"))?;
                config.set("session.encrypt", json!(true))?;
                config.set("auth.session_fingerprint_on_login", json!(true))?;
                Ok(())
            })
        })
        .unwrap()
    };
    let old = "a".repeat(32);
    let new = "b".repeat(32);
    let mut original = node(&old, vec![]);
    original.boot().await.unwrap();
    let container = original.app().container();
    let db = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, email TEXT, password TEXT, remember_token TEXT, email_verified_at TIMESTAMP, created_at TIMESTAMP, updated_at TIMESTAMP)", &[]).await.unwrap();
    db.statement("CREATE TABLE sessions (id VARCHAR(40) PRIMARY KEY, user_id INTEGER, ip_address VARCHAR(45), user_agent TEXT, payload TEXT NOT NULL, last_activity BIGINT NOT NULL)", &[]).await.unwrap();
    let hash = container
        .make::<dyn Hasher>()
        .unwrap()
        .make(b"secret", &HashOptions::default())
        .await
        .unwrap();
    db.statement(
        "INSERT INTO users (id,name,email,password) VALUES (7,'Fixture','member@example.test',?)",
        &[hash.into()],
    )
    .await
    .unwrap();
    let login = || {
        axum::http::Request::post("/login")
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"email":"member@example.test","password":"secret","remember":true})
                    .to_string(),
            ))
            .unwrap()
    };
    let initial = original.call(login()).await.unwrap();
    initial.assert_ok().assert_authenticated();
    let fingerprint = |response: &TestResponse| {
        let bytes: Vec<u8> =
            serde_json::from_value(response.session("password_hash_web").unwrap().clone()).unwrap();
        assert_eq!(bytes.len(), 32);
        bytes
    };
    let account = |cookie: &str| {
        axum::http::Request::get("/account")
            .header("accept", "application/json")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap()
    };
    let mut rotating = node(&new, vec![old]);
    let mut retired = node(&new, vec![]);
    for value in [session_cookie(&initial), cookie(&initial, "remember_web")] {
        let migrated = rotating.call(account(value)).await.unwrap();
        migrated.assert_ok().assert_json_path("id", json!(7));
        assert_ne!(fingerprint(&initial), fingerprint(&migrated));
        let continued = retired
            .call(account(session_cookie(&migrated)))
            .await
            .unwrap();
        continued.assert_ok().assert_json_path("id", json!(7));
        assert_eq!(fingerprint(&continued), fingerprint(&migrated));
        retired
            .call(account(value))
            .await
            .unwrap()
            .assert_status(401)
            .assert_guest();
    }
    let untouched = original.call(login()).await.unwrap();
    untouched.assert_ok();
    let current = rotating.call(login()).await.unwrap();
    current.assert_ok();
    let active = async || {
        db.table("sessions")
            .r#where("user_id", "=", 7_i64)
            .count()
            .await
            .unwrap()
    };
    assert!(active().await >= 2);
    let change = axum::http::Request::post("/password")
        .header("sec-fetch-site", "same-origin")
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .header("cookie", session_cookie(&current))
        .body(Body::from(json!({"current_password":"secret","password":"replacement-secret","password_confirmation":"replacement-secret"}).to_string())).unwrap();
    let changed = rotating.call(change).await.unwrap();
    changed.assert_ok();
    assert_eq!(active().await, 1);
    rotating
        .call(account(session_cookie(&untouched)))
        .await
        .unwrap()
        .assert_status(401);
    retired
        .call(account(session_cookie(&changed)))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn password_changes_keep_the_current_device_and_revoke_the_other_device() {
    let sessions = std::env::var("TEST_TYPED_AUTH_SESSIONS").ok();
    let database_sessions = sessions.is_some();
    let mut app = TestApp::create(|builder| {
        let builder = configure(builder);
        match sessions.as_deref() {
            None => builder,
            Some(driver) => {
                assert!(matches!(driver, "plain" | "encrypted"));
                let encrypted = driver == "encrypted";
                builder.registered(move |app| {
                    let config = app.config()?;
                    config.set("session.driver", json!("database"))?;
                    config.set("session.encrypt", json!(encrypted))?;
                    Ok(())
                })
            }
        }
    })
    .unwrap();
    app.boot().await.unwrap();
    let container = app.app().container();
    let connection = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection.statement(
        "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(255) NOT NULL DEFAULT 'Fixture', email VARCHAR(191), password VARCHAR(128), remember_token VARCHAR(128), email_verified_at TIMESTAMP, created_at TIMESTAMP, updated_at TIMESTAMP)",
        &[],
    ).await.unwrap();
    if database_sessions {
        connection.statement(
            "CREATE TABLE sessions (id VARCHAR(40) PRIMARY KEY, user_id INTEGER, ip_address VARCHAR(45), user_agent TEXT, payload TEXT NOT NULL, last_activity BIGINT NOT NULL)",
            &[],
        ).await.unwrap();
    }
    let hasher = container.make::<dyn Hasher>().unwrap();
    let old_hash = hasher
        .make(b"fixture-original", &HashOptions::default())
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO users (id, email, password) VALUES (7, 'member@example.test', ?)",
            &[Value::from(old_hash)],
        )
        .await
        .unwrap();

    let provider = container
        .make::<AuthManager>()
        .unwrap()
        .create_user_provider("users")
        .unwrap();

    let post = |path, cookies: &str, data: serde_json::Value| {
        axum::http::Request::post(path)
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("cookie", cookies)
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let login_request = |password: &str| {
        post(
            "/login",
            "",
            json!({
                "email":"member@example.test", "password":password, "remember":true
            }),
        )
    };
    let updates = UserUpdates::default();
    for event in [ModelEvent::Updating, ModelEvent::Updated] {
        User::register_model_event(app.app(), event, updates.clone()).unwrap();
    }
    let first = app.call(login_request("fixture-original")).await.unwrap();
    first.assert_ok().assert_authenticated();
    let stored_token = async || {
        let token = connection
            .scalar(
                "SELECT remember_token FROM users WHERE id = 7 AND updated_at IS NULL",
                &[],
            )
            .await
            .unwrap();
        let Value::Text(token) = token else {
            panic!("记住登录令牌应已保存且未修改更新时间");
        };
        assert_eq!(token.len(), 60);
        assert!(token.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        token
    };
    let original = stored_token().await;
    let remembered = cookie(&first, "remember_web");
    let cookies = format!("{}; {remembered}", session_cookie(&first));
    app.call(post("/logout", &cookies, json!({})))
        .await
        .unwrap()
        .assert_ok();
    assert!(stored_token().await != original);
    assert!(updates.0.lock().unwrap().is_empty());
    // 普通保存必须触发同一监听器，避免把未注册误判为令牌静默写入。
    let mut user = User::query_on(&connection)
        .find_value(7_i64)
        .await
        .unwrap()
        .unwrap();
    user.set_attribute("name", "Updated fixture");
    assert!(user.save().await.unwrap());
    assert_eq!(
        *updates.0.lock().unwrap(),
        [ModelEvent::Updating, ModelEvent::Updated]
    );
    app.call(
        axum::http::Request::get("/account")
            .header("accept", "application/json")
            .header("cookie", remembered)
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(401);
    let first = app.call(login_request("fixture-original")).await.unwrap();
    first.assert_ok().assert_authenticated();
    let second = app.call(login_request("fixture-original")).await.unwrap();
    second.assert_ok().assert_authenticated();
    let browser = |response: &TestResponse| {
        format!(
            "{}; {}",
            session_cookie(response),
            cookie(response, "remember_web")
        )
    };
    let first_cookies = browser(&first);
    updates.0.lock().unwrap().clear();
    connection
        .statement("UPDATE users SET updated_at = NULL WHERE id = 7", &[])
        .await
        .unwrap();
    let mixed_guard = if database_sessions {
        let mixed = app.call(login_request("fixture-original")).await.unwrap();
        let mixed = app
            .call(post("/legacy/login", &browser(&mixed), json!({})))
            .await
            .unwrap();
        mixed.assert_status(204);
        let count = connection
            .scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 7", &[])
            .await
            .unwrap();
        assert_eq!(count, Value::Integer(3));
        Some(session_cookie(&mixed).to_owned())
    } else {
        None
    };
    let change = |current: &str| {
        post(
            "/password",
            &first_cookies,
            json!({
                "current_password":current, "password":"fixture-replacement",
                "password_confirmation":"fixture-replacement"
            }),
        )
    };
    app.call(change("incorrect"))
        .await
        .unwrap()
        .assert_status(422)
        .assert_json_validation_errors(&["current_password"]);
    assert!(updates.0.lock().unwrap().is_empty());
    let updated = app.call(change("fixture-original")).await.unwrap();
    updated
        .assert_ok()
        .assert_authenticated()
        .assert_exact_json(json!(true));
    assert_ne!(updated.session("_token"), first.session("_token"));
    assert_eq!(
        *updates.0.lock().unwrap(),
        [ModelEvent::Updating, ModelEvent::Updated]
    );
    assert_eq!(
        connection
            .scalar("SELECT COUNT(updated_at) FROM users WHERE id = 7", &[])
            .await
            .unwrap(),
        Value::Integer(1)
    );
    assert_ne!(session_cookie(&updated), session_cookie(&first));
    assert_ne!(
        cookie(&updated, "remember_web"),
        cookie(&first, "remember_web")
    );

    let account = |cookies: &str| {
        axum::http::Request::get("/account")
            .header("accept", "application/json")
            .header("cookie", cookies)
            .body(Body::empty())
            .unwrap()
    };
    if let Some(mixed_guard) = mixed_guard {
        let count = connection
            .scalar("SELECT COUNT(*) FROM sessions WHERE user_id = 7", &[])
            .await
            .unwrap();
        assert_eq!(count, Value::Integer(2), "旧会话应在再次请求前清除");
        app.call(
            axum::http::Request::get("/legacy/account")
                .header("cookie", mixed_guard)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok();
    }
    app.call(account(&browser(&updated)))
        .await
        .unwrap()
        .assert_ok();
    app.call(account(cookie(&updated, "remember_web")))
        .await
        .unwrap()
        .assert_ok();
    app.call(account(&browser(&second)))
        .await
        .unwrap()
        .assert_status(401);
    app.call(account(cookie(&second, "remember_web")))
        .await
        .unwrap()
        .assert_status(401);
    app.call(login_request("fixture-original"))
        .await
        .unwrap()
        .assert_status(422);
    let relogin = app
        .call(login_request("fixture-replacement"))
        .await
        .unwrap();
    relogin.assert_ok();

    // 相同明文也必须生成新哈希并撤销早先的凭据。
    let current_cookies = browser(&relogin);
    app.call(post(
        "/password",
        &current_cookies,
        json!({
            "current_password":"fixture-replacement", "password":"fixture-replacement",
            "password_confirmation":"fixture-replacement"
        }),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(account(cookie(&updated, "remember_web")))
        .await
        .unwrap()
        .assert_status(401);

    let id = 7_u64.into();
    let current = provider.retrieve_by_id(&id).await.unwrap().unwrap();
    let first_hash = hasher
        .make(b"first writer", &HashOptions::default())
        .await
        .unwrap();
    let second_hash = hasher
        .make(b"second writer", &HashOptions::default())
        .await
        .unwrap();
    updates.0.lock().unwrap().clear();
    let (first, second) = tokio::join!(
        provider.update_password_hash(current.as_ref(), &first_hash),
        provider.update_password_hash(current.as_ref(), &second_hash),
    );
    let (fail, expected) = match (first, second) {
        (Ok(Some(_)), Err(error)) => (error, first_hash),
        (Err(error), Ok(Some(_))) => (error, second_hash),
        _ => panic!("旧凭据只允许一次并发更新"),
    };
    assert!(matches!(HttpError::from(fail), HttpError::Unauthenticated));
    assert_eq!(
        updates
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|event| **event == ModelEvent::Updated)
            .count(),
        1
    );
    let updated = provider.retrieve_by_id(&id).await.unwrap().unwrap();
    assert_eq!(updated.get_auth_password(), Some(expected.as_str()));

    connection
        .statement(
            "ALTER TABLE users ADD COLUMN credential_version INTEGER NOT NULL DEFAULT 1",
            &[],
        )
        .await
        .unwrap();
    app.app()
        .config()
        .unwrap()
        .set(
            "auth.session_credential_version_attribute",
            json!("credential_version"),
        )
        .unwrap();
    let stale = provider.retrieve_by_id(&id).await.unwrap().unwrap();
    assert_eq!(
        stale.get_auth_attribute("credential_version").unwrap(),
        Some(Value::Integer(1))
    );
    let replacement = hasher
        .make(b"versioned writer", &HashOptions::default())
        .await
        .unwrap();
    User::register_model_event(app.app(), ModelEvent::Updating, AdvanceVersion).unwrap();
    updates.0.lock().unwrap().clear();
    let Err(error) = provider
        .update_password_hash(stale.as_ref(), &replacement)
        .await
    else {
        panic!("凭据已撤销，旧版本不得改密");
    };
    let error = HttpError::from(error);
    assert!(matches!(error, HttpError::Unauthenticated), "{error}");
    assert_eq!(*updates.0.lock().unwrap(), [ModelEvent::Updating]);
    let fresh = provider.retrieve_by_id(&id).await.unwrap().unwrap();
    assert_eq!(fresh.get_auth_password(), Some(expected.as_str()));
    let saved = provider
        .update_password_hash(fresh.as_ref(), &replacement)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.get_auth_password(), Some(replacement.as_str()));
    assert_eq!(
        *updates.0.lock().unwrap(),
        [
            ModelEvent::Updating,
            ModelEvent::Updating,
            ModelEvent::Updated
        ]
    );
}

#[tokio::test]
async fn typed_guard_ignores_a_stale_password_on_the_read_replica() {
    let mut app = TestApp::create(|builder| {
        configure(builder).registered(|app| {
            let database = app.base_path().join("database");
            std::fs::create_dir_all(&database)?;
            std::fs::File::create_new(database.join("writer.sqlite"))?;
            std::fs::File::create_new(database.join("reader.sqlite"))?;
            app.config()?.set(
                "database.connections",
                json!({
                    "fixture":{
                        "driver":"sqlite","database":"database/writer.sqlite",
                        "read":{"database":"database/reader.sqlite"}, "sticky":false
                    },
                    "reader":{"driver":"sqlite","database":"database/reader.sqlite"}
                }),
            )?;
            Ok(())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let container = app.app().container();
    let connections = container.make::<DatabaseManager>().unwrap();
    let hasher = container.make::<dyn Hasher>().unwrap();
    for (name, password) in [("fixture", "writer-secret"), ("reader", "reader-secret")] {
        let connection = connections.connection(Some(name)).unwrap();
        connection.statement(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(255) NOT NULL DEFAULT 'Fixture', email VARCHAR(191), password VARCHAR(128), remember_token VARCHAR(128), email_verified_at TIMESTAMP, created_at TIMESTAMP, updated_at TIMESTAMP)",
            &[],
        ).await.unwrap();
        let hash = hasher
            .make(password.as_bytes(), &HashOptions::default())
            .await
            .unwrap();
        connection
            .statement(
                "INSERT INTO users (id, email, password) VALUES (7, 'member@example.test', ?)",
                &[Value::from(hash)],
            )
            .await
            .unwrap();
    }
    let login = |password| {
        axum::http::Request::post("/login")
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .body(Body::from(
                json!({"email":"member@example.test","password":password}).to_string(),
            ))
            .unwrap()
    };
    app.call(login("reader-secret"))
        .await
        .unwrap()
        .assert_status(422);
    app.call(login("writer-secret"))
        .await
        .unwrap()
        .assert_ok()
        .assert_authenticated();
}

#[tokio::test]
async fn configures_existing_provider_pipeline_with_the_compiled_model() {
    let mut app = TestApp::create(configure).unwrap();
    app.boot().await.unwrap();
    {
        let config = app.app().config().unwrap();
        assert_eq!(config.get("auth.defaults.guard"), Some(json!("web")));
        assert_eq!(
            config.get("auth.guards.web.remember_duration"),
            Some(json!(39))
        );
        assert_eq!(config.get("auth.guards.api.driver"), Some(json!("token")));
        assert_eq!(
            config.get("auth.providers.users.connection"),
            Some(json!("fixture"))
        );
        assert!(config.get("auth.session_fingerprint_on_login").is_none());
    }
    let container = app.app().container();
    let connection = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    connection.statement(
        "CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(255) NOT NULL DEFAULT 'Fixture', email VARCHAR(191), password VARCHAR(128), remember_token VARCHAR(128), email_verified_at TIMESTAMP, created_at TIMESTAMP, updated_at TIMESTAMP)",
        &[],
    ).await.unwrap();
    let hasher = container.make::<dyn Hasher>().unwrap();
    let password_hash = hasher
        .make(b"fixture-password", &HashOptions::default())
        .await
        .unwrap();
    connection
        .statement(
            "INSERT INTO users (id, email, password) VALUES (7, 'member@example.test', ?)",
            &[Value::from(password_hash)],
        )
        .await
        .unwrap();

    let login = app
        .call(
            axum::http::Request::post("/login")
                .header("sec-fetch-site", "same-origin")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"member@example.test","password":"fixture-password"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    login.assert_ok().assert_authenticated();
    let cookie = session_cookie(&login);
    let account = || {
        axum::http::Request::get("/account")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap()
    };
    app.call(account())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("id", json!(7));

    let legacy = app
        .call(
            axum::http::Request::post("/legacy/login")
                .header("sec-fetch-site", "same-origin")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    legacy.assert_status(204);
    let legacy_account = || {
        axum::http::Request::get("/legacy/account")
            .header("cookie", session_cookie(&legacy))
            .body(Body::empty())
            .unwrap()
    };
    app.call(legacy_account())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("id", json!(7));

    let new_hash = hasher
        .make(b"new-fixture-password", &HashOptions::default())
        .await
        .unwrap();
    connection
        .statement(
            "UPDATE users SET password = ? WHERE id = 7",
            &[Value::from(new_hash)],
        )
        .await
        .unwrap();
    app.call(account())
        .await
        .unwrap()
        .assert_status(401)
        .assert_guest();
    app.call(legacy_account())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("id", json!(7));
}

#[tokio::test]
async fn config_cache_reboot_registers_the_compiled_provider_again() {
    let mut test = TestApp::create(configure).unwrap();
    test.boot().await.unwrap();
    let output = test.artisan(["config:show", "auth"]).await;
    output.assert_successful();
    assert!(output.stdout.contains(std::any::type_name::<User>()));
    let cache = test
        .app()
        .container()
        .get::<std::path::PathBuf>("config.cache.path")
        .unwrap();
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(
        cache.as_ref(),
        serde_json::to_vec(&test.app().config().unwrap().all()).unwrap(),
    )
    .unwrap();
    let mut app = configure(Application::configure_at(test.root().to_path_buf()))
        .with_config(|_, _| panic!("应通过已有缓存读取应用配置"))
        .create();
    app.boot().await.unwrap();
    assert!(app.configuration_is_cached());
    let provider = app
        .container()
        .make::<AuthManager>()
        .unwrap()
        .create_user_provider("users")
        .unwrap();
    assert_eq!(provider.get_model(), Some(std::any::TypeId::of::<User>()));
}

#[tokio::test]
async fn duplicate_typed_session_guards_are_boot_errors() {
    let mut test = TestApp::create(|builder| {
        builder
            .with_auth(|auth, _| {
                auth.session::<Users<User>>();
            })
            .with_auth(|auth, _| {
                auth.session::<Users<User>>();
            })
    })
    .unwrap();
    let error = test.boot().await.unwrap_err();
    assert!(
        format!("{error:?}").contains("类型化会话守卫只能声明一次"),
        "{error:?}"
    );
}

#[tokio::test]
async fn typed_registration_preserves_explicit_guard_and_fingerprint_settings() {
    let mut test = TestApp::create(|builder| {
        base(builder)
            .registered(|app| {
                let config = app.config()?;
                config.set("auth.defaults.guard", json!("api"))?;
                config.set("auth.session_fingerprint_on_login", json!(false))?;
                Ok(())
            })
            .with_auth(|auth, _| {
                auth.session::<Users<User>>();
            })
    })
    .unwrap();
    test.boot().await.unwrap();
    let config = test.app().config().unwrap();
    assert_eq!(config.get("auth.defaults.guard"), Some(json!("api")));
    assert_eq!(config.get("auth.guards.web.driver"), Some(json!("session")));
    assert_eq!(
        config.get("auth.session_fingerprint_on_login"),
        Some(json!(false))
    );
}
