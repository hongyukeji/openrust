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
    left.unwrap().assert_ok().assert_exact_json(&json!({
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
        .assert_exact_json(&json!("0007"));
    two.call(request("GET", "/api/current", Some("two")))
        .await
        .unwrap()
        .assert_ok();
    assert_eq!(first.calls.load(Ordering::Acquire), 5);
    assert_eq!(second.calls.load(Ordering::Acquire), 2);
}
