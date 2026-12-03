use std::sync::atomic::{AtomicUsize, Ordering};

use openrust::{
    auth::{
        AuthError, AuthResult, Authenticatable, Provider, RememberToken, UserProvider, guard::Auth,
    },
    container::{Inject, singleton},
    contracts::container::BindingResolutionError,
    contracts::{container::Container as _, foundation::Application as _},
    database::{Connection, DatabaseManager, Value},
    foundation::configuration::Routing,
    hash::{HashOptions, Password, PasswordHash},
    http::{Body, HttpError, Json},
    routing::Router,
    testing::{TestApp, TestResponse},
    validation::Valid,
};
use serde_json::json;

#[derive(Clone, Authenticatable)]
struct Member {
    id: String,
    #[auth(username)]
    handle: String,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[derive(Default)]
struct ConstructionCount(AtomicUsize);

struct Members {
    connection: Connection,
}

#[singleton]
async fn members(
    manager: Inject<DatabaseManager>,
    count: Inject<ConstructionCount>,
) -> Result<Members, BindingResolutionError> {
    let connection =
        manager
            .connection(None)
            .map_err(|source| BindingResolutionError::FactoryFailed {
                service: std::any::type_name::<Members>(),
                source: source.into(),
            })?;
    count.0.fetch_add(1, Ordering::SeqCst);
    Ok(Members { connection })
}

impl Members {
    async fn active_member(&self, column: &str, value: &str) -> AuthResult<Option<Member>> {
        let row = self
            .connection
            .table("native_members")
            .r#where("enabled", "=", true)
            .r#where(column, "=", value)
            .first()
            .await?;
        let Some(row) = row else { return Ok(None) };
        let text = |key| match row.get(key) {
            Some(Value::Text(value)) => Ok(value.clone()),
            _ => Err(AuthError::InvalidIdentity),
        };
        let password = match row.get("password") {
            Some(Value::Null) => None,
            Some(value) => Some(PasswordHash::try_from(value)?),
            _ => return Err(AuthError::InvalidIdentity),
        };
        let remember_token = match row.get("remember_token") {
            Some(Value::Null) => None,
            Some(value) => Some(RememberToken::try_from(value)?),
            _ => return Err(AuthError::InvalidIdentity),
        };
        Ok(Some(Member {
            id: text("id")?,
            handle: text("handle")?,
            password,
            remember_token,
        }))
    }
}

impl UserProvider for Members {
    type User = Member;

    async fn find(&self, id: &String) -> AuthResult<Option<Member>> {
        self.active_member("id", id).await
    }

    async fn find_for_login(&self, login: &str) -> AuthResult<Option<Member>> {
        self.active_member("handle", login).await
    }

    async fn update_password(&self, user: &Member, password: &PasswordHash) -> AuthResult<()> {
        let query = self
            .connection
            .table("native_members")
            .r#where("id", "=", user.id.as_str())
            .r#where("enabled", "=", true);
        let query = match user.auth_password() {
            Some(old) => query.r#where("password", "=", old.as_str()),
            None => query.where_null("password"),
        };
        let affected = query
            .update([("password".into(), password.into())].into())
            .await?;
        if affected != 1 {
            return Err(HttpError::Unauthenticated.into());
        }
        Ok(())
    }

    async fn update_remember_token(&self, user: &Member, token: &str) -> AuthResult<()> {
        self.connection
            .table("native_members")
            .r#where("id", "=", user.id.as_str())
            .update([("remember_token".into(), Value::from(token))].into())
            .await?;
        Ok(())
    }
}

#[openrust::input]
#[validate(anyone)]
struct SignIn {
    handle: String,
    password: Password,
}

async fn login(auth: Auth<Member>, Valid(form): Valid<SignIn>) -> Result<Json<String>, HttpError> {
    let user = auth
        .attempt(&form.handle, &form.password)
        .remember(true)
        .await?;
    Ok(Json(user.auth_id()))
}

async fn identity(auth: Auth<Member>) -> Result<Json<serde_json::Value>, HttpError> {
    let user = auth.user().await?.ok_or(HttpError::Unauthenticated)?;
    Ok(Json(json!({"id":user.auth_id(),"handle":user.handle})))
}

#[openrust::input]
#[validate(authenticated)]
struct UpdatePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, confirmed)]
    password: Password,
}

async fn update(
    auth: Auth<Member>,
    Valid(form): Valid<UpdatePassword>,
) -> Result<Json<bool>, HttpError> {
    auth.update_password(&form.password).await?;
    Ok(Json(auth.check_password(&form.password).await?))
}

fn cookie<'a>(response: &'a TestResponse, name: &str) -> &'a str {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|line| line.to_str().ok())
        .filter_map(|line| line.split(';').next())
        .find(|line| line.split_once('=').is_some_and(|(key, _)| key == name))
        .unwrap()
}

#[tokio::test]
async fn registered_service_owns_the_typed_web_guard_lifecycle() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                let connection = std::env::var("TEST_MYSQL_URL")
                    .or_else(|_| std::env::var("TEST_POSTGRES_URL"))
                    .map(|url| json!({"url":url}))
                    .unwrap_or_else(|_| json!({"driver":"sqlite","database":":memory:"}));
                Ok([
                    (
                        "app".into(),
                        json!({"locale":"en","key":"a".repeat(32),"url":"http://example.test"}),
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
                        "session".into(),
                        json!({"driver":"array","cookie":"native_provider","lottery":[0,100]}),
                    ),
                ]
                .into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_services(|services| {
                services.instance(ConstructionCount::default());
            })
            .with_auth(|auth, _| {
                auth.session::<Members>();
            })
            .with_routing(Routing::default().web(|router: &mut Router| {
                router.post("/login", login)?;
                router.get("/account", identity)?.middleware_name("auth");
                router.post("/password", update)?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let container = app.app().container();
    let count = container.make::<ConstructionCount>().unwrap();
    let connection = container
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let hasher = container
        .make::<dyn openrust::contracts::hashing::Hasher>()
        .unwrap();
    assert_eq!(count.0.load(Ordering::SeqCst), 0);
    connection.statement(
        "CREATE TABLE native_members (id VARCHAR(64) PRIMARY KEY, handle VARCHAR(64), enabled BOOLEAN NOT NULL, password TEXT, remember_token VARCHAR(128))",
        &[],
    ).await.unwrap();
    let old = hasher
        .make(
            b"original-secret",
            &HashOptions::from_iter([("rounds".into(), 5.into())]),
        )
        .await
        .unwrap();
    connection.statement(
        "INSERT INTO native_members (id, handle, enabled, password) VALUES ('0007', 'member', ?, ?)",
        &[Value::Bool(true), Value::from(old)],
    ).await.unwrap();

    let post = |path, cookies: &str, data: serde_json::Value| {
        http::Request::post(path)
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", cookies)
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let attempt = |password| post("/login", "", json!({"handle":"member","password":password}));
    app.call(attempt("wrong"))
        .await
        .unwrap()
        .assert_status(422)
        .assert_json_validation_errors(&["handle"]);
    let signed_in = app.call(attempt("original-secret")).await.unwrap();
    signed_in.assert_ok().assert_exact_json(&json!("0007"));
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    let persisted = connection
        .table("native_members")
        .first()
        .await
        .unwrap()
        .unwrap();
    let refreshed = PasswordHash::try_from(persisted.get("password").unwrap()).unwrap();
    assert!(refreshed.as_str().starts_with("$2y$04$"));
    assert!(RememberToken::try_from(persisted.get("remember_token").unwrap()).is_ok());
    let account = |cookie: &str| {
        http::Request::get("/account")
            .header("accept", "application/json")
            .header("cookie", cookie)
            .body(Body::empty())
            .unwrap()
    };
    let session = cookie(&signed_in, "native_provider");
    let remember = cookie(&signed_in, "remember_web");
    let provider: std::sync::Arc<dyn Provider<Member>> =
        app.app().container().make_async::<Members>().await.unwrap();
    let before = provider.find_for_login("member").await.unwrap().unwrap();
    assert!(matches!(
        provider.mark_email_as_verified(&before).await,
        Err(AuthError::Configuration(_))
    ));
    app.call(account(session))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(&json!({"id":"0007","handle":"member"}));
    app.call(account(remember)).await.unwrap().assert_ok();
    let updated = app.call(post("/password", &format!("{session}; {remember}"), json!({
        "current_password":"original-secret", "password":"new-secret","password_confirmation":"new-secret"
    }))).await.unwrap();
    updated.assert_ok().assert_exact_json(&json!(true));
    let stale_update = provider
        .update_password(&before, before.auth_password().unwrap())
        .await;
    assert!(matches!(
        stale_update.map_err(HttpError::from),
        Err(HttpError::Unauthenticated)
    ));
    app.call(account(session)).await.unwrap().assert_status(401);
    app.call(account(remember))
        .await
        .unwrap()
        .assert_status(401);
    let new_session = cookie(&updated, "native_provider");
    app.call(account(new_session)).await.unwrap().assert_ok();
    app.call(attempt("original-secret"))
        .await
        .unwrap()
        .assert_status(422);
    app.call(attempt("new-secret")).await.unwrap().assert_ok();

    assert!(provider.find(&"0007".into()).await.unwrap().is_some());
    assert!(provider.find(&"7".into()).await.unwrap().is_none());
    connection
        .statement(
            "UPDATE native_members SET enabled = ?",
            &[Value::Bool(false)],
        )
        .await
        .unwrap();
    app.call(account(new_session))
        .await
        .unwrap()
        .assert_status(401);
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
}
