use std::marker::PhantomData;

use openrust::{
    auth::{
        Authenticatable, Authenticate, Authenticated, RememberToken, UserProvider,
        guard::{Auth, RequestGuard},
    },
    contracts::{container::Container as _, foundation::Application as _, session::Session as _},
    database::{Connection, DatabaseManager},
    foundation::configuration::Routing,
    hash::PasswordHash,
    http::{HttpError, HttpFuture, Json, Request, Response, StatusCode},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

#[derive(Clone, Authenticatable)]
pub struct Member {
    pub id: u64,
    pub email: String,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

fn member(id: u64) -> Member {
    Member {
        id,
        email: format!("user{id}@example.test"),
        password: None,
        remember_token: None,
    }
}

struct Members(PhantomData<Member>);

impl UserProvider for Members {
    type User = Member;

    fn __id_column() -> &'static str {
        "member_key"
    }

    async fn find(&self, id: &u64) -> openrust::Result<Option<Member>> {
        if *id == 500 {
            return Err(std::io::Error::other("身份查询失败").into());
        }
        panic!("模拟身份不应加载用户提供器")
    }

    async fn find_for_login(&self, _: &str) -> openrust::Result<Option<Member>> {
        panic!("模拟身份不应读取登录凭据")
    }

    async fn update_password(&self, _: &Member, _: &PasswordHash) -> openrust::Result<()> {
        panic!("该测试不会修改密码")
    }

    async fn update_remember_token(&self, _: &Member, _: &str) -> openrust::Result<()> {
        panic!("该测试不会修改记住登录凭据")
    }
}

fn resolve_members(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if request.headers().contains_key("x-retry") {
            assert!(Auth::<Member>::of(request.parts()).await.is_err());
        }
        Auth::<Member>::of(request.parts()).await?;
        Auth::<Member>::of(request.parts()).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

#[tokio::test]
async fn auth_of_retries_failed_factories_and_caches_success_only_within_the_request() {
    use openrust::contracts::container::BindingResolutionError;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_auth(|auth, _| {
                auth.session::<Members>();
            })
            .with_route_files(
                Routing::default()
                    .web(|router: &mut Router| {
                        router.get("/resolve", resolve_members);
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.get("/resolve", resolve_members);
                        Ok(())
                    }),
            )
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    let attempts = Arc::new(AtomicUsize::new(0));
    let calls = attempts.clone();
    app.container()
        .bind::<Members, _>(move |_| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(BindingResolutionError::FactoryFailed {
                    service: std::any::type_name::<Members>(),
                    source: std::io::Error::other("首次解析失败").into(),
                });
            }
            Ok(Arc::new(Members(PhantomData)))
        })
        .unwrap();
    MakesHttpRequests::get(app, "/api/resolve")
        .await
        .assert_status(500);
    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    let first = MakesHttpRequests::get(app, "/resolve")
        .header("x-retry", "yes")
        .await;
    first.assert_status(204);
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    MakesHttpRequests::get(app, "/resolve")
        .with_cookies_from(&first)
        .await
        .assert_status(204);
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

#[openrust::input]
#[validate(authenticated)]
struct MemberEmail {
    #[validate(required, unique("identity_members", "email", ignore = user))]
    email: String,
}

async fn check_email(
    openrust::validation::Valid(form): openrust::validation::Valid<MemberEmail>,
) -> String {
    form.email
}

struct ApiKey;

impl RequestGuard for ApiKey {
    type User = Member;

    async fn user(&self, _: &Request) -> openrust::Result<Option<Member>> {
        panic!("模拟身份不应运行 API 守卫")
    }
}

#[derive(Clone)]
struct NativeAccount(u64);

impl Authenticatable for NativeAccount {
    type Id = u64;

    fn auth_id(&self) -> u64 {
        self.0
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

struct NativeKey;

impl RequestGuard for NativeKey {
    type User = NativeAccount;

    async fn user(&self, request: &Request) -> openrust::Result<Option<NativeAccount>> {
        Ok((request.try_bearer_token()? == Some("fixture-key")).then_some(NativeAccount(71)))
    }
}

async fn native_account(Authenticated(user): Authenticated<NativeAccount>) -> Json<u64> {
    Json(user.auth_id())
}

fn web_user(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let identity = openrust::auth::user_id(request).await?;
        let user = request
            .user(None)
            .await?
            .ok_or(HttpError::Unauthenticated)?;
        assert_eq!(
            identity,
            Some((json!(user.get_auth_identifier()), "member_key".to_owned()))
        );
        Response::json(
            StatusCode::OK,
            json!({
                "id":user.get_auth_identifier(),
                "cart":request.session()?.get("cart"),
            }),
        )
    })
}

async fn api_user(
    auth: Auth<Member>,
    Authenticated(user): Authenticated<Member>,
) -> Result<Json<u64>, HttpError> {
    assert_eq!(auth.user().await?.unwrap().id, user.id);
    Ok(Json(user.id))
}

fn consume_seed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        assert_eq!(request.session()?.get("cart.item"), Some(&json!("seed")));
        request.session_mut()?.forget(&["cart.item"]);
        Ok(Response::empty(StatusCode::FOUND)
            .header(http::header::LOCATION, "/identity/web".parse().unwrap()))
    })
}

fn fixture_connection(app: &TestApp) -> Option<Connection> {
    if std::env::var_os("TEST_MYSQL_URL").is_none()
        && std::env::var_os("TEST_POSTGRES_URL").is_none()
    {
        return None;
    }
    Some(
        app.app()
            .container()
            .make::<DatabaseManager>()
            .unwrap()
            .connection(None)
            .unwrap(),
    )
}

async fn fixture(session_table: &'static str) -> TestApp {
    let mut fixture = TestApp::create(move |builder| {
        builder
            .with_env("IDENTITY_TEST_SESSION_TABLE", session_table)
            .with_services(|services| {
                services.instance(NativeKey);
                services.instance(Members(PhantomData));
            })
            .with_config(|_, environment| {
                let external = std::env::var("TEST_MYSQL_URL")
                    .or_else(|_| std::env::var("TEST_POSTGRES_URL"))
                    .ok();
                let mut settings = [
                    (
                        "app".into(),
                        json!({"locale":"en", "key":"a".repeat(32), "url":"https://example.test"}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into_iter()
                .collect::<std::collections::BTreeMap<String, serde_json::Value>>();
                if let Some(url) = external {
                    let session_table = environment
                        .get_utf8("IDENTITY_TEST_SESSION_TABLE")?
                        .expect("测试夹具必须指定会话表");
                    settings.insert(
                        "session".into(),
                        json!({"driver":"database","table":session_table}),
                    );
                    settings.insert(
                        "database".into(),
                        json!({"default":"fixture","connections":{"fixture":{"url":url}}}),
                    );
                } else {
                    settings.insert("database".into(), json!({"default":"fixture","connections":{"fixture":{"driver":"sqlite","database":":memory:"}}}));
                }
                Ok(settings)
            })
            .with_auth(|auth, _| {
                auth.session::<Members>();
            })
            .with_route_files(
                Routing::default()
                    .web(|router: &mut Router| {
                        router
                            .get("/identity/web", web_user)
                            .middleware_name("auth:web");
                        router.post("/identity/email", check_email);
                        router.post("/identity/key-email", check_email)
                            .middleware(std::sync::Arc::new(Authenticate::via::<NativeKey>()));
                        router
                            .get("/identity/consume", consume_seed)
                            .middleware_name("auth:web");
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router
                            .get("/identity/api", api_user)
                            .middleware(std::sync::Arc::new(Authenticate::via::<ApiKey>()));
                        router
                            .get("/identity/native", native_account)
                            .middleware(std::sync::Arc::new(Authenticate::via::<NativeKey>()));
                        Ok(())
                    }),
            )
    })
    .unwrap();
    fixture.boot().await.unwrap();
    if let Some(connection) = fixture_connection(&fixture) {
        connection.statement(
            &format!("CREATE TABLE IF NOT EXISTS {session_table} (id VARCHAR(255) PRIMARY KEY, user_id BIGINT NULL, ip_address VARCHAR(45) NULL, user_agent TEXT NULL, payload TEXT NOT NULL, last_activity BIGINT NOT NULL)"),
            &[],
        ).await.unwrap();
    }
    fixture
}

#[tokio::test]
async fn unique_excludes_only_the_wrapped_members_configured_key() {
    let fixture = fixture("identity_email_sessions").await;
    let app = fixture.app();
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE identity_members (member_key BIGINT PRIMARY KEY, id BIGINT, email VARCHAR(80))", &[]).await.unwrap();
    db.statement(
        "INSERT INTO identity_members VALUES (17,18,'mine'),(18,17,'theirs'),(19,71,'token')",
        &[],
    )
    .await
    .unwrap();
    let post = |email: &str| {
        MakesHttpRequests::post(app, "/identity/email")
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .json(json!({"email": email, "member_key": 18, "id": 18}))
    };
    post("mine").acting_as(&member(17)).await.assert_ok();
    post("theirs")
        .acting_as(&member(17))
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    post("theirs").acting_as(&member(18)).await.assert_ok();
    let mixed = |email: &str| {
        MakesHttpRequests::post(app, "/identity/key-email")
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .acting_as(&member(17))
            .token("fixture-key")
            .json(json!({"email": email}))
    };
    mixed("token").await.assert_ok();
    mixed("mine")
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    post("available").await.assert_status(401);
    post("available")
        .with_session(json!({"_auth.web.id":500}))
        .await
        .assert_status(500);
}

#[tokio::test]
async fn synthetic_identity_reaches_typed_and_legacy_consumers_without_login() {
    let session_table = "identity_synthetic_sessions";
    let fixture = fixture(session_table).await;
    let app = fixture.app();
    let user = member(17);
    let first = MakesHttpRequests::get(app, "/identity/web")
        .acting_as(&user)
        .with_session(json!({"cart.item":"item","cart.quantity":1}))
        .with_session(json!({"cart.quantity":2}))
        .await;
    first
        .assert_ok()
        .assert_guest()
        .assert_json_path("id", json!(17))
        .assert_json_path("cart", json!({"item":"item","quantity":2}));
    MakesHttpRequests::get(app, "/identity/web")
        .with_cookies_from(&first)
        .header("accept", "application/json")
        .await
        .assert_status(401);
    if let Some(connection) = fixture_connection(&fixture) {
        let users = connection
            .table(session_table)
            .where_not_null("user_id")
            .count_column("*")
            .await
            .unwrap();
        assert_eq!(users, 0);
    }
    let other = member(99);
    let left = MakesHttpRequests::get(app, "/api/identity/api").acting_as(&user);
    let right = MakesHttpRequests::get(app, "/api/identity/api").acting_as(&other);
    let (left, right) = tokio::join!(left.send(), right.send());
    left.unwrap().assert_exact_json(json!(17));
    right.unwrap().assert_exact_json(json!(99));
}

#[tokio::test]
async fn native_only_test_actor_is_scoped_to_its_user_type() {
    let fixture = fixture("identity_native_sessions").await;
    let app = fixture.app();
    let native = || MakesHttpRequests::get(app, "/api/identity/native");
    native().await.assert_status(401);
    native().token("fixture-key").await.assert_exact_json(71);
    native()
        .token("fixture-key")
        .acting_as(&NativeAccount(42))
        .await
        .assert_exact_json(42);
    native().await.assert_status(401);
    MakesHttpRequests::get(app, "/identity/web")
        .acting_as(&NativeAccount(42))
        .header("accept", "application/json")
        .await
        .assert_status(401);
}

#[tokio::test]
async fn redirect_replays_the_test_actor_but_does_not_reseed_the_session() {
    let fixture = fixture("identity_redirect_sessions").await;
    let response = MakesHttpRequests::get(fixture.app(), "/identity/consume")
        .acting_as(&member(17))
        .with_session(json!({"cart.item":"seed","cart.quantity":3}))
        .follow_redirects()
        .await;
    response
        .assert_ok()
        .assert_guest()
        .assert_json_path("id", json!(17))
        .assert_json_path("cart", json!({"quantity":3}));
    assert!(response.session("cart.item").is_none());
}

#[tokio::test]
async fn cloned_requests_preserve_the_test_actor_with_independent_session_presets() {
    let fixture = fixture("identity_clone_sessions").await;
    let request = MakesHttpRequests::get(fixture.app(), "/identity/consume")
        .acting_as(&member(17))
        .with_session(json!({"cart.item":"seed","cart.quantity":3}))
        .follow_redirects();
    let variant = request.clone().with_session(json!({"cart.quantity":4}));
    let (first, second) = tokio::join!(request.send(), variant.send());
    for (response, quantity) in [(first, 3), (second, 4)] {
        let response = response.unwrap();
        response
            .assert_ok()
            .assert_guest()
            .assert_json_path("id", json!(17))
            .assert_json_path("cart", json!({"quantity":quantity}));
        assert!(response.session("cart.item").is_none());
    }
}
