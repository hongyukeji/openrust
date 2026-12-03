#[path = "../app/models/user.rs"]
mod user;

use openrust::{
    auth::{AuthManager, guard::Auth},
    contracts::{
        auth::StatefulGuard as _, container::Container as _, foundation::Application as _,
        hashing::Hasher,
    },
    database::{DatabaseManager, Value},
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
    },
    hash::{HashOptions, Password},
    http::{Body, HttpError, HttpFuture, Json, Request, Response},
    model::Users,
    routing::Router,
    testing::{TestApp, TestResponse},
    validation::Valid,
};
use serde_json::json;
use user::User;

#[openrust::input]
#[validate(anyone)]
struct Credentials {
    email: String,
    password: Password,
}

async fn login(auth: Auth<User>, Valid(form): Valid<Credentials>) -> Result<Json<bool>, HttpError> {
    auth.attempt(&form.email, &form.password).await?;
    Ok(Json(auth.check().await?))
}

async fn identity(auth: Auth<User>) -> Result<Json<serde_json::Value>, HttpError> {
    Ok(Json(json!({"id":auth.id().await?})))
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
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|line| line.to_str().ok())
        .find(|line| line.starts_with("auth_session="))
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
        .with_routing(Routing::default().web(|router: &mut Router| {
            router.post("/login", login)?;
            router.get("/account", identity)?.middleware_name("auth");
            router.post("/legacy/login", legacy_login)?;
            router
                .get("/legacy/account", identity)?
                .middleware_name("auth:legacy");
            Ok(())
        }))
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
        "CREATE TABLE users (id INTEGER PRIMARY KEY, email VARCHAR(191), password VARCHAR(128), remember_token VARCHAR(128))",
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
        .assert_json_path("id", &json!(7));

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
        .assert_json_path("id", &json!(7));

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
        .assert_json_path("id", &json!(7));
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
    let mut app = configure(Application::configure(test.root().to_path_buf()))
        .with_config(|_, _| panic!("应通过已有缓存读取应用配置"))
        .create()
        .unwrap();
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
