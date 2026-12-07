use openrust::{
    auth::{AuthManager, Authenticatable, RememberToken},
    container::Inject,
    contracts::auth::Authenticatable as RequestUser,
    feature::{RequireFeature, flag},
    foundation::{Application, configuration::Routing},
    hash::PasswordHash,
    http::{HttpFuture, Json, Method, StatusCode},
    routing::Router,
    support::{ProviderResult, ServiceProvider},
    testing::{MakesHttpRequests, TestApp, TestRequest},
};
use openrust_pennant::PennantServiceProvider;
use serde_json::{Value, json};

#[derive(Authenticatable, Clone)]
struct Customer {
    id: u64,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[flag(name = "member-preview")]
fn member_preview(customer: &Customer) -> bool {
    customer.id == 7
}

#[flag]
fn guest_preview(customer: Option<&Customer>) -> bool {
    customer.is_none()
}

#[flag]
fn global_banner() -> Option<String> {
    Some("preview".into())
}

#[flag]
fn planned() -> openrust::Result<bool> {
    Err(openrust::abort_with(422, "读取发布配置失败"))
}

struct Customers;

impl ServiceProvider for Customers {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let auth = app.make::<AuthManager>().await?;
            auth.via_request("preview-customer", |request| {
                let id = match request.headers().get("x-customer").map(|id| id.as_bytes()) {
                    Some(b"member") => Some(7),
                    Some(b"basic") => Some(9),
                    _ => None,
                };
                Box::pin(async move {
                    Ok(id.map(|id| {
                        Box::new(Customer {
                            id,
                            password: None,
                            remember_token: None,
                        }) as Box<dyn RequestUser>
                    }))
                })
            });
            Ok(())
        })
    }
}

struct UpgradePlan(&'static str);

async fn fallback(
    plan: Inject<UpgradePlan>,
    Json(payload): Json<Value>,
) -> (StatusCode, Json<Value>) {
    (
        StatusCode::PAYMENT_REQUIRED,
        Json(json!({"plan": plan.0, "selection": payload["selection"]})),
    )
}

async fn served() -> &'static str {
    "preview"
}

fn app(debug: bool) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_env("PENNANT_GUARD_TEST_DEBUG", if debug { "1" } else { "0" })
            .with_env("FEATURE_STORE", "memory")
            .with_config(|_, env| Ok([
                ("app".into(), json!({"locale":"en", "debug": env.get_utf8("PENNANT_GUARD_TEST_DEBUG")? == Some("1")})),
                ("auth".into(), json!({"defaults":{"guard":"preview"},"guards":{"preview":{"driver":"preview-customer"}}})),
            ].into()))
            .with_providers(vec![Box::new(Customers), Box::new(PennantServiceProvider)])
            .with_services(|services| {
                services.instance(UpgradePlan("teams"));
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router.get("/member", served)?
                    .middleware(RequireFeature::new(member_preview))
                    .middleware(RequireFeature::new(global_banner));
                router.get("/guest", served)?
                    .middleware(RequireFeature::new(guest_preview));
                router.post("/upgrade", served)?
                    .middleware(RequireFeature::new(member_preview).otherwise(fallback));
                router.get("/broken", served)?
                    .middleware(RequireFeature::new(planned).otherwise(fallback));
                Ok(())
            }))
    }).unwrap()
}

fn request(app: &TestApp, method: Method, path: &str, customer: &str) -> TestRequest {
    app.app()
        .request(method, path)
        .header("accept", "application/json")
        .header("x-customer", customer)
}

#[tokio::test]
async fn require_feature_resolves_users_guests_and_global_flags() {
    let app = app(true);
    let call = async |path, customer| request(&app, Method::GET, path, customer).await;
    assert_eq!(
        call("/api/member", "member").await.assert_ok().body(),
        b"preview"
    );
    call("/api/member", "basic")
        .await
        .assert_status(400)
        .assert_json_path("message", &json!("特性 `member-preview` 尚未启用"));
    call("/api/member", "").await.assert_status(400);
    call("/api/guest", "").await.assert_ok();
    call("/api/guest", "member").await.assert_status(400);
}

#[tokio::test]
async fn require_feature_preserves_request_for_fallback_and_propagates_errors() {
    let app = app(false);
    request(&app, Method::GET, "/api/member", "")
        .await
        .assert_status(400)
        .assert_dont_see("member-preview", false);
    request(&app, Method::POST, "/api/upgrade", "basic")
        .json(json!({"selection":2}))
        .await
        .assert_status(402)
        .assert_exact_json(&json!({"plan":"teams","selection":2}));
    assert_eq!(
        request(&app, Method::POST, "/api/upgrade", "member")
            .await
            .assert_ok()
            .body(),
        b"preview"
    );
    request(&app, Method::GET, "/api/broken", "")
        .await
        .assert_status(422)
        .assert_json_path("message", &json!("读取发布配置失败"));
}
