use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    auth::{
        AuthResult, Authenticatable, Authenticate, Authenticated, RememberToken,
        guard::{Auth, RequestGuard},
    },
    container::{Inject, singleton},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::Routing,
    hash::PasswordHash,
    http::{Body, HttpError, HttpFuture, Json, Request, Response, StatusCode},
    routing::Router,
    testing::TestApp,
};
use serde_json::{Value, json};

#[derive(Clone, Authenticatable)]
struct ApiAccount {
    id: String,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[derive(Clone, Authenticatable)]
struct Operator {
    id: u64,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

struct ApiKeyStore {
    accepted: &'static str,
    calls: AtomicUsize,
}

#[singleton]
struct ApiKeys {
    #[inject]
    keys: Inject<ApiKeyStore>,
}

impl RequestGuard for ApiKeys {
    type User = ApiAccount;

    async fn user(&self, request: &mut Request) -> AuthResult<Option<ApiAccount>> {
        self.keys.calls.fetch_add(1, Ordering::AcqRel);
        match request.try_bearer_token()? {
            Some(key) if key == self.keys.accepted => Ok(Some(ApiAccount {
                id: "0007".into(),
                password: None,
                remember_token: None,
            })),
            Some("service-unavailable") => Err(HttpError::InvalidRequest.into()),
            _ => Ok(None),
        }
    }
}

#[singleton]
struct OperatorKeys;

impl RequestGuard for OperatorKeys {
    type User = Operator;

    async fn user(&self, _: &mut Request) -> AuthResult<Option<Operator>> {
        Ok(Some(Operator {
            id: 13,
            password: None,
            remember_token: None,
        }))
    }
}

#[singleton]
struct UnusedApiKeys;

impl RequestGuard for UnusedApiKeys {
    type User = ApiAccount;

    async fn user(&self, _: &mut Request) -> AuthResult<Option<ApiAccount>> {
        panic!("同类型身份只能读取一次");
    }
}

async fn current(
    Authenticated(account): Authenticated<ApiAccount>,
    Authenticated(operator): Authenticated<Operator>,
    auth: Auth<ApiAccount>,
) -> Result<Json<Value>, HttpError> {
    Ok(Json(json!({
        "account":account.auth_id(),
        "operator":operator.auth_id(),
        "auth":auth.id().await?,
    })))
}

async fn logout(auth: Auth<ApiAccount>) -> Result<&'static str, HttpError> {
    auth.logout().await?;
    Ok("logged out")
}

fn request_account(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let account = request
            .user_as::<ApiAccount>(None)
            .await?
            .map(|user| user.auth_id());
        Response::json(StatusCode::OK, account)
    })
}

fn app(accepted: &'static str) -> TestApp {
    TestApp::create(|builder| {
        builder
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_services(move |services| {
                services.instance(ApiKeyStore {
                    accepted,
                    calls: AtomicUsize::new(0),
                });
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router
                    .get("/current", current)?
                    .middleware(Arc::new(Authenticate::via::<ApiKeys>()))
                    .middleware(Arc::new(Authenticate::via::<UnusedApiKeys>()))
                    .middleware(Arc::new(Authenticate::via::<OperatorKeys>()));
                router
                    .post("/logout", logout)?
                    .middleware(Arc::new(Authenticate::via::<ApiKeys>()));
                router
                    .get("/request", request_account)?
                    .middleware(Arc::new(Authenticate::via::<ApiKeys>()));
                Ok(())
            }))
    })
    .unwrap()
}

fn request(method: &str, path: &str, key: Option<&str>) -> http::Request<Body> {
    let request = http::Request::builder()
        .method(method)
        .uri(path)
        .header("accept", "application/json");
    let request = if let Some(key) = key {
        request.header("authorization", format!("Bearer {key}"))
    } else {
        request
    };
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn typed_request_guards_cache_per_type_and_isolate_applications() {
    let mut one = app("one");
    let mut two = app("two");
    one.boot().await.unwrap();
    two.boot().await.unwrap();
    let first = one.app().container().make::<ApiKeyStore>().unwrap();
    let second = two.app().container().make::<ApiKeyStore>().unwrap();
    assert_eq!(first.calls.load(Ordering::Acquire), 0);
    assert_eq!(second.calls.load(Ordering::Acquire), 0);

    let (left, right) = tokio::join!(
        one.call(request("GET", "/api/current", Some("one"))),
        two.call(request("GET", "/api/current", Some("one"))),
    );
    left.unwrap().assert_ok().assert_exact_json(json!({
        "account":"0007","operator":13,"auth":"0007",
    }));
    right.unwrap().assert_status(401);
    assert_eq!(first.calls.load(Ordering::Acquire), 1);
    assert_eq!(second.calls.load(Ordering::Acquire), 1);

    one.call(request("GET", "/api/current", None))
        .await
        .unwrap()
        .assert_status(401);
    one.call(request("GET", "/api/current", Some("service-unavailable")))
        .await
        .unwrap()
        .assert_status(400);
    one.call(request("POST", "/api/logout", Some("one")))
        .await
        .unwrap()
        .assert_status(500);
    one.call(request("GET", "/api/request", Some("one")))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!("0007"));
    two.call(request("GET", "/api/current", Some("two")))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(first.calls.load(Ordering::Acquire), 5);
    assert_eq!(second.calls.load(Ordering::Acquire), 2);
}

#[openrust::input]
#[validate(anyone)]
struct AccountUpdate {
    #[validate(min_length(2))]
    display_name: String,
}

#[tokio::test]
async fn standalone_axum_uses_authentication_and_validated_body_extractors() {
    use openrust::contracts::auth::Authenticatable as ResolvedUser;
    use openrust::http::UserResolver;
    use openrust::prelude::{Authenticated, Valid};

    let resolver = UserResolver(Arc::new(|request, _| {
        let user = match request
            .headers()
            .get("x-fixture-user")
            .and_then(|value| value.to_str().ok())
        {
            Some("account") => Some(Arc::new(ApiAccount {
                id: "007".into(),
                password: None,
                remember_token: None,
            }) as Arc<dyn ResolvedUser>),
            Some("operator") => Some(Arc::new(Operator {
                id: 13,
                password: None,
                remember_token: None,
            }) as Arc<dyn ResolvedUser>),
            _ => None,
        };
        Box::pin(async move { Ok(user) })
    }));
    let app = axum::Router::new()
        .route(
            "/account",
            axum::routing::post(
                |account: Authenticated<ApiAccount>,
                 headers: http::HeaderMap,
                 update: Valid<AccountUpdate>| async move {
                    Json(json!({
                        "account": account.auth_id(),
                        "header": headers["x-preserved"].to_str().unwrap(),
                        "name": update.into_inner().display_name,
                    }))
                },
            ),
        )
        .layer(axum::Extension(resolver));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::new();
    for (identity, name, status) in [
        ("account", "Ada", 200),
        ("account", "A", 422),
        ("guest", "Ada", 401),
        ("operator", "Ada", 500),
    ] {
        let response = client
            .post(format!("http://{address}/account"))
            .header("x-fixture-user", identity)
            .header("x-preserved", "preserved")
            .json(&json!({"display_name":name}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        if status == 200 {
            assert_eq!(
                response.json::<Value>().await.unwrap(),
                json!({
                    "account":"007", "header":"preserved", "name":"Ada"
                })
            );
        } else if status == 422 {
            assert!(response.json::<Value>().await.unwrap()["errors"]["display_name"].is_array());
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
