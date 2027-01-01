use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    auth::{
        AuthError, AuthResult, Authenticatable, Authenticate, EmailVerification,
        InvalidVerificationLink, MustVerifyEmail, Provider, RememberToken, UserProvider,
        guard::{Auth, RequestGuard},
        page,
    },
    container::{Inject, singleton},
    contracts::container::BindingResolutionError,
    contracts::{container::Container as _, foundation::Application as _},
    database::{Connection, DatabaseManager, Value},
    foundation::configuration::Routing,
    hash::{HashOptions, Password, PasswordHash},
    http::{Body, HttpError, Json, Request, Response, StatusCode},
    mail::{Address, MailManager},
    routing::Router,
    support::{Date, DateTimezone},
    testing::{TestApp, TestResponse},
    validation::Valid,
};
use serde_json::json;

#[derive(Clone, Authenticatable, MustVerifyEmail)]
struct Member {
    id: String,
    #[auth(username)]
    handle: String,
    email: String,
    email_verified_at: bool,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

impl From<&Member> for Address {
    fn from(user: &Member) -> Self {
        Self {
            address: user.email.clone(),
            name: Some(user.handle.clone()),
        }
    }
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
            .first_row()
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
            email: text("email")?,
            email_verified_at: matches!(row.get("verification_count"),
                Some(Value::Integer(n)) if *n > 0)
                || matches!(row.get("verification_count"),
                Some(Value::Unsigned(n)) if *n > 0),
            password,
            remember_token,
        }))
    }
}

impl UserProvider for Members {
    type User = Member;

    async fn find(&self, id: &String) -> openrust::Result<Option<Member>> {
        Ok(self.active_member("id", id).await?)
    }

    async fn find_for_login(&self, login: &str) -> openrust::Result<Option<Member>> {
        Ok(self.active_member("handle", login).await?)
    }

    async fn update_password(
        &self,
        user: &Member,
        password: &PasswordHash,
    ) -> openrust::Result<()> {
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
            .update(openrust::database::query::Record::from([(
                "password".into(),
                password.into(),
            )]))
            .await?;
        if affected != 1 {
            return Err(HttpError::Unauthenticated.into());
        }
        if user.handle == "rotate-after-write" {
            UserProvider::update_remember_token(self, user, "replacement-token").await?;
        }
        if user.handle == "disable-after-write" {
            self.connection
                .table("native_members")
                .r#where("id", "=", user.id.as_str())
                .update(openrust::database::query::Record::from([(
                    "enabled".into(),
                    Value::Bool(false),
                )]))
                .await?;
        }
        Ok(())
    }

    async fn mark_email_as_verified(&self, user: &Member) -> openrust::Result<()> {
        self.connection
            .table("native_members")
            .where_exact_text("id", &user.id)
            .where_exact_text("email", &user.email)
            .r#where("verification_count", "=", 0_i64)
            .update(openrust::database::query::Record::from([(
                "verification_count".into(),
                Value::Integer(1),
            )]))
            .await?;
        Ok(())
    }

    async fn update_remember_token(&self, user: &Member, token: &str) -> openrust::Result<()> {
        self.connection
            .table("native_members")
            .r#where("id", "=", user.id.as_str())
            .update(openrust::database::query::Record::from([(
                "remember_token".into(),
                Value::from(token),
            )]))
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

async fn login_and_change(auth: Auth<Member>, Valid(form): Valid<SignIn>) -> Result<(), HttpError> {
    auth.attempt(&form.handle, &form.password)
        .remember(true)
        .await?;
    auth.update_password(&Password::from("after-login")).await?;
    Ok(())
}

async fn forget_and_change(auth: Auth<Member>) -> Result<(), HttpError> {
    openrust::support::facades::Cookie::expire("remember_web", None, None)?;
    auth.update_password(&Password::from("after-forget"))
        .await?;
    Ok(())
}

async fn send_verification(
    auth: Auth<Member>,
    verification: EmailVerification<Member>,
) -> Result<Json<String>, HttpError> {
    let user = auth.user().await?.ok_or(HttpError::Unauthenticated)?;
    let url = verification.url(&user)?;
    verification.send_link(&user).await?;
    Ok(Json(url))
}

#[page(verify_email)]
async fn verify_email(
    verification: EmailVerification<Member>,
    auth: Auth<Member>,
) -> Result<Json<String>, HttpError> {
    let user = verification.verify().await?;
    assert!(user.has_verified_email());
    assert!(auth.user().await?.unwrap().has_verified_email());
    Ok(Json(user.auth_id()))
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

#[singleton]
struct MemberKey;

#[derive(Clone, Authenticatable)]
struct Operator {
    id: String,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

impl RequestGuard for MemberKey {
    type User = Member;

    async fn user(&self, request: &Request) -> openrust::Result<Option<Member>> {
        let (id, password) = match request.try_bearer_token()? {
            Some("same-account") => ("0007", None),
            Some("other-account") => ("0008", None),
            Some("with-password") => ("0008", Some(openrust::hash::make("request-secret").await?)),
            _ => return Ok(None),
        };
        Ok(Some(Member {
            id: id.into(),
            handle: "other".into(),
            email: "other@example.test".into(),
            email_verified_at: false,
            password,
            remember_token: None,
        }))
    }
}

async fn guarded_update(auth: Auth<Member>) -> Result<Response, HttpError> {
    auth.update_password(&Password::from("password-from-other-identity"))
        .await?;
    Ok(Response::no_content())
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

fn dispatch(
    app: &mut TestApp,
    request: http::Request<Body>,
) -> impl Future<Output = Result<TestResponse, Box<dyn std::error::Error + Send + Sync>>> + '_ {
    // 避免在生命周期测试的 future 中内联每次 HTTP 分发的状态。
    Box::pin(app.call(request))
}

async fn check_identity_limits(app: &mut TestApp, session: &str) {
    use openrust::testing::MakesHttpRequests;
    let web = http::Request::get("/limited")
        .header("cookie", session)
        .body(Body::empty())
        .unwrap();
    dispatch(app, web).await.unwrap().assert_ok();
    let key =
        || MakesHttpRequests::get(app.app(), "/limited-key").header("accept", "application/json");
    key().await.assert_status(401);
    key().token("same-account").await.assert_status(429);
    key().token("other-account").await.assert_ok();
    let operator = Operator {
        id: "0007".into(),
        password: None,
        remember_token: None,
    };
    let other = || MakesHttpRequests::get(app.app(), "/limited-operator").acting_as(&operator);
    other().await.assert_ok();
    other().await.assert_status(429);
    let guest = |last| MakesHttpRequests::get(app.app(), "/continuous").with_ip([192, 0, 2, last]);
    guest(1).await.assert_ok();
    guest(1).await.assert_status(429);
    guest(2).await.assert_ok();
    guest(1).header("cookie", session).await.assert_ok();
    let guarded = || {
        MakesHttpRequests::get(app.app(), "/continuous-key").header("accept", "application/json")
    };
    guarded().await.assert_status(401);
    guarded().token("same-account").await.assert_status(429);
    guarded().token("other-account").await.assert_ok();
    guest(1).acting_as(&operator).await.assert_ok();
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
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                    (
                        "queue".into(),
                        json!({"default":"sync","connections":{"sync":{"driver":"sync"}}}),
                    ),
                    (
                        "mail".into(),
                        json!({"default":"array","mailers":{"array":{"transport":"array"}},"from":{"address":"mail@example.test","name":"Mail"}}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"native_provider","lottery":[0,100]}),
                    ),
                ]
                .into())
            })
            .with_exceptions(|exceptions| {
                exceptions.render(|_: &InvalidVerificationLink, _| {
                    Some(Response::new((StatusCode::FORBIDDEN, Body::from("email-link-mismatch"))))
                });
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_services(|services| {
                services.instance(ConstructionCount::default());
            })
            .with_auth(|auth, _| {
                auth.session::<Members>();
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.post("/login", login);
                router.post("/login-change", login_and_change);
                router.post("/forget-change", forget_and_change).middleware_name("auth");
                router.get("/account", identity).middleware_name("auth");
                router.get("/limited", || "ok").middleware_name("auth").middleware_name("throttle:1,1,member");
                router.get("/limited-key", || "ok").middleware(Arc::new(Authenticate::via::<MemberKey>())).middleware_name("throttle:1,1,member");
                router.get("/limited-operator", || "ok").middleware_name("throttle:1,1,member");
                let continuous = openrust::http::middleware::Throttle::per_minute(1).bucket("member");
                router.get("/continuous", || "ok").middleware(continuous.clone());
                router.get("/continuous-key", || "ok").middleware(Arc::new(Authenticate::via::<MemberKey>())).middleware(continuous);
                router.post("/password", update);
                router.post("/password/check", |Valid(_): Valid<UpdatePassword>| async { "ok" })
                    .middleware(Arc::new(Authenticate::via::<MemberKey>()));
                router.post("/password/guarded", guarded_update)
                    .middleware(Arc::new(Authenticate::via::<MemberKey>()));
                router.post("/email/verification", send_verification);
                router.get("/email/verify/{id}/{hash}", verify_email);
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let scheduled = Date::from_utc("2026-01-31T18:12:00Z".parse().unwrap(), DateTimezone::UTC);
    app.travel_to(scheduled.clone());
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
        "CREATE TABLE native_members (id VARCHAR(64) PRIMARY KEY, handle VARCHAR(64), enabled BOOLEAN NOT NULL, email VARCHAR(255) NOT NULL, verification_count BIGINT NOT NULL DEFAULT 0, password TEXT, remember_token VARCHAR(128))",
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
        "INSERT INTO native_members (id, handle, email, enabled, password) VALUES ('0007', 'member', 'member@example.test', ?, ?)",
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
    dispatch(&mut app, attempt("wrong"))
        .await
        .unwrap()
        .assert_status(422)
        .assert_json_validation_errors(&["handle"]);
    let signed_in = dispatch(&mut app, attempt("original-secret"))
        .await
        .unwrap();
    signed_in.assert_ok().assert_exact_json(json!("0007"));
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    let persisted = connection
        .table("native_members")
        .first_row()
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
    Box::pin(check_identity_limits(&mut app, session)).await;
    // 无密码的请求身份不能回退到会话密码，即使两个身份的编号相同。
    for (cookie, token, password, status) in [
        ("", "with-password", "request-secret", 200),
        (session, "with-password", "request-secret", 200),
        (session, "with-password", "original-secret", 422),
        (session, "same-account", "original-secret", 422),
        (session, "other-account", "original-secret", 422),
        (session, "unknown", "original-secret", 401),
    ] {
        let mut request = post(
            "/password/check",
            cookie,
            json!({
                "current_password":password, "password":"replacement","password_confirmation":"replacement"
            }),
        );
        request
            .headers_mut()
            .insert("authorization", format!("Bearer {token}").parse().unwrap());
        let response = dispatch(&mut app, request).await.unwrap();
        response.assert_status(status);
        if status == 422 {
            response.assert_json_validation_errors(&["current_password"]);
        }
    }
    let provider: std::sync::Arc<dyn Provider<Member>> =
        app.app().container().make_async::<Members>().await.unwrap();
    assert!(matches!(
        provider
            .find_by_email("member@example.test")
            .await
            .err()
            .as_ref()
            .and_then(|error| error.downcast_ref::<AuthError>()),
        Some(AuthError::Configuration(_))
    ));
    let before = provider.find_for_login("member").await.unwrap().unwrap();
    signed_in.assert_authenticated_as(&before);
    let mailer = app
        .app()
        .container()
        .make::<MailManager>()
        .unwrap()
        .mailer(None)
        .unwrap();
    let email = dispatch(&mut app, post("/email/verification", session, json!({})))
        .await
        .unwrap();
    email.assert_ok();
    let url: String = serde_json::from_slice(email.body()).unwrap();
    let mail = mailer.sent().unwrap();
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].message.envelope().to, vec![Address::from(&before)]);
    assert!(mail[0].message.get_text_body().unwrap().contains(&url));
    assert!(
        mail[0]
            .message
            .get_text_body()
            .unwrap()
            .contains("This link expires in 60 minutes.")
    );
    let html = mail[0].message.get_html_body().unwrap();
    assert!(html.contains("This link expires in 60 minutes."));
    assert!(html.contains(&url.replace('&', "&amp;")));

    let visit = |url: &str, cookies: &str| {
        http::Request::get(url)
            .header("accept", "application/json")
            .header("cookie", cookies)
            .body(Body::empty())
            .unwrap()
    };
    dispatch(&mut app, visit(&url, ""))
        .await
        .unwrap()
        .assert_status(401);
    let duplicate = url.replacen("signature=", "signature=invalid&signature=", 1);
    assert_ne!(duplicate, url);
    dispatch(&mut app, visit(&duplicate, session))
        .await
        .unwrap()
        .assert_status(403);
    assert!(
        !provider
            .find(&before.id)
            .await
            .unwrap()
            .unwrap()
            .has_verified_email()
    );
    dispatch(&mut app, visit(&format!("{url}&changed=true"), session))
        .await
        .unwrap()
        .assert_status(403);
    app.travel_to(Date::from_utc(
        "2026-01-31T19:12:01Z".parse().unwrap(),
        DateTimezone::UTC,
    ));
    dispatch(&mut app, visit(&url, session))
        .await
        .unwrap()
        .assert_status(403);
    app.travel_to(scheduled);
    connection
        .statement(
            "UPDATE native_members SET email = 'MEMBER@example.test'",
            &[],
        )
        .await
        .unwrap();
    dispatch(&mut app, visit(&url, session))
        .await
        .unwrap()
        .assert_status(403)
        .assert_see_html("email-link-mismatch");
    provider.mark_email_as_verified(&before).await.unwrap();
    assert!(
        !provider
            .find(&before.id)
            .await
            .unwrap()
            .unwrap()
            .has_verified_email()
    );
    connection
        .statement(
            "UPDATE native_members SET email = 'member@example.test'",
            &[],
        )
        .await
        .unwrap();
    dispatch(&mut app, visit(&url, session))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!("0007"));
    dispatch(&mut app, visit(&url, session))
        .await
        .unwrap()
        .assert_ok();
    dispatch(&mut app, post("/email/verification", session, json!({})))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(mailer.sent().unwrap().len(), 1);
    assert!(
        provider
            .find(&before.id)
            .await
            .unwrap()
            .unwrap()
            .has_verified_email()
    );
    dispatch(&mut app, account(session))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({"id":"0007","handle":"member"}));
    dispatch(&mut app, account(remember))
        .await
        .unwrap()
        .assert_ok();
    let mut guarded = post("/password/guarded", session, json!({}));
    guarded
        .headers_mut()
        .insert("authorization", "Bearer other-account".parse().unwrap());
    dispatch(&mut app, guarded)
        .await
        .unwrap()
        .assert_status(403);
    assert_eq!(
        provider
            .find(&before.id)
            .await
            .unwrap()
            .unwrap()
            .auth_password(),
        before.auth_password(),
    );
    let updated = dispatch(&mut app, post("/password", &format!("{session}; {remember}"), json!({
        "current_password":"original-secret", "password":"new-secret","password_confirmation":"new-secret"
    }))).await.unwrap();
    updated.assert_ok().assert_exact_json(json!(true));
    let stale_update = provider
        .update_password(&before, before.auth_password().unwrap())
        .await;
    assert_eq!(stale_update.unwrap_err().status().as_u16(), 401);
    dispatch(&mut app, account(session))
        .await
        .unwrap()
        .assert_status(401);
    dispatch(&mut app, account(remember))
        .await
        .unwrap()
        .assert_status(401);
    let new_session = cookie(&updated, "native_provider");
    dispatch(&mut app, account(new_session))
        .await
        .unwrap()
        .assert_ok();
    dispatch(&mut app, attempt("original-secret"))
        .await
        .unwrap()
        .assert_status(422);
    dispatch(&mut app, attempt("new-secret"))
        .await
        .unwrap()
        .assert_ok();

    assert!(provider.find(&"0007".into()).await.unwrap().is_some());
    assert!(provider.find(&"7".into()).await.unwrap().is_none());
    connection
        .statement(
            "UPDATE native_members SET enabled = ?",
            &[Value::Bool(false)],
        )
        .await
        .unwrap();
    dispatch(&mut app, account(new_session))
        .await
        .unwrap()
        .assert_status(401);
    connection
        .statement(
            "UPDATE native_members SET enabled = ?, handle = 'disable-after-write'",
            &[Value::Bool(true)],
        )
        .await
        .unwrap();
    let login = dispatch(
        &mut app,
        post(
            "/login",
            "",
            json!({
                "handle": "disable-after-write", "password": "new-secret"
            }),
        ),
    )
    .await
    .unwrap();
    login.assert_ok();
    let old_cookie = cookie(&login, "native_provider");
    let logged_out = dispatch(
        &mut app,
        post(
            "/password",
            old_cookie,
            json!({
                "current_password": "new-secret",
                "password": "changed-secret",
                "password_confirmation": "changed-secret"
            }),
        ),
    )
    .await
    .unwrap();
    logged_out.assert_ok().assert_exact_json(json!(false));
    assert!(provider.find(&"0007".into()).await.unwrap().is_none());
    connection
        .statement(
            "UPDATE native_members SET enabled = ?",
            &[Value::Bool(true)],
        )
        .await
        .unwrap();
    assert!(provider.find(&"0007".into()).await.unwrap().is_some());
    for credentials in [old_cookie, cookie(&logged_out, "native_provider")] {
        dispatch(&mut app, account(credentials))
            .await
            .unwrap()
            .assert_status(401);
    }
    connection
        .statement("UPDATE native_members SET handle = 'member'", &[])
        .await
        .unwrap();
    let issued = dispatch(
        &mut app,
        post(
            "/login-change",
            "",
            json!({"handle":"member","password":"changed-secret"}),
        ),
    )
    .await
    .unwrap();
    issued.assert_successful();
    let fresh = cookie(&issued, "remember_web");
    dispatch(&mut app, account(fresh))
        .await
        .unwrap()
        .assert_ok();
    let cookies = format!("{}; {fresh}", cookie(&issued, "native_provider"));
    let expired = dispatch(&mut app, post("/forget-change", &cookies, json!({})))
        .await
        .unwrap();
    expired
        .assert_successful()
        .assert_cookie_expired("remember_web");
    dispatch(&mut app, account(fresh))
        .await
        .unwrap()
        .assert_status(401);

    connection
        .statement(
            "UPDATE native_members SET handle = 'rotate-after-write'",
            &[],
        )
        .await
        .unwrap();
    let login = dispatch(
        &mut app,
        post(
            "/login",
            "",
            json!({"handle":"rotate-after-write","password":"after-forget"}),
        ),
    )
    .await
    .unwrap();
    let remember = cookie(&login, "remember_web");
    let cookies = format!("{}; {remember}", cookie(&login, "native_provider"));
    let rotated = dispatch(&mut app, post("/password", &cookies, json!({
        "current_password":"after-forget", "password":"after-rotation", "password_confirmation":"after-rotation"
    }))).await.unwrap();
    rotated.assert_ok().assert_cookie_missing("remember_web");
    dispatch(&mut app, account(remember))
        .await
        .unwrap()
        .assert_status(401);
    dispatch(&mut app, account(cookie(&rotated, "native_provider")))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
}
