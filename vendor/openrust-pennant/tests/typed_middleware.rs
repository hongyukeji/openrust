use openrust::{
    auth::{AuthManager, Authenticatable, RememberToken},
    container::Inject,
    contracts::auth::Authenticatable as RequestUser,
    database::{DatabaseManager, events::QueryBindings},
    feature::{self, HasFeatures, RequireFeature, ScopeKey, ShareFeatures, flag},
    foundation::{Application, configuration::Routing},
    hash::PasswordHash,
    http::{Html, HttpFuture, Json, Method, StatusCode},
    routing::Router,
    support::{ProviderResult, ServiceProvider},
    testing::{MakesHttpRequests, TestApp, TestRequest},
    view::{Blade, ViewData},
};
use openrust_pennant::PennantServiceProvider;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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

struct Team;

impl HasFeatures for Team {
    fn feature_key(&self) -> ScopeKey {
        ScopeKey::new("Team", 1)
    }
}

#[flag]
fn team_preview(_: &Team) -> bool {
    true
}

struct Billing;
struct Directory;

#[flag]
fn billing_portal(_: &Team, _: Inject<Billing>) -> bool {
    true
}

#[flag]
fn directory_access(_: &Team, _: Inject<Directory>) -> bool {
    true
}

async fn shared_page() -> openrust::Result<Html> {
    let banner = feature::value(global_banner).await?;
    let data = ViewData::from([("banner".into(), banner.into())]);
    Ok(Html::raw(Blade::render(
        "@if(feature('member-preview'))\nmember\n@endif\n@if(feature('guest_preview'))\nguest\n@endif\n{{ feature('global_banner') }} {{ $banner }}",
        &data,
    )?))
}

fn template_error(template: &str) -> String {
    let error = Blade::render(template, &ViewData::new()).unwrap_err();
    let source = std::error::Error::source(&error).expect("模板错误应包含具体原因");
    source.to_string()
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

mod prelude_consumer {
    use openrust::{auth::guard::Auth, prelude::*};
    use serde_json::{Value, json};

    use super::{Customer, guest_preview, member_preview};

    pub(super) async fn read(auth: Auth<Customer>) -> openrust::Result<Json<Value>> {
        let customer = auth.user().await?;
        let member = customer.features().active(member_preview).await?;
        let guest = customer.as_ref().features().active(guest_preview).await?;
        Ok(Json(json!({"member": member, "guest": guest})))
    }
}

async fn write_named_banner(Json(value): Json<Value>) -> openrust::Result<Json<Option<String>>> {
    let flag = feature::find("global_banner").unwrap();
    feature::activate_with(&flag, value).await?;
    Ok(Json(feature::value(global_banner).await?))
}

fn app(debug: bool, store: &'static str) -> TestApp {
    app_with_billing(debug, store, Arc::default())
}

fn app_with_billing(debug: bool, store: &'static str, billing_calls: Arc<AtomicUsize>) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_env("PENNANT_GUARD_TEST_DEBUG", if debug { "1" } else { "0" })
            .with_env("FEATURE_STORE", store)
            .with_config(|_, env| Ok([
                ("app".into(), json!({"locale":"en", "debug": env.get_utf8("PENNANT_GUARD_TEST_DEBUG")? == Some("1")})),
                ("auth".into(), json!({"defaults":{"guard":"preview"},"guards":{"preview":{"driver":"preview-customer"}}})),
                ("database".into(), json!({"default":"test","connections":{"test":{"driver":"sqlite","database":":memory:","max_connections":1}}})),
            ].into()))
            .with_providers(vec![Box::new(Customers), Box::new(PennantServiceProvider)])
            .with_services(move |services| {
                services.instance(UpgradePlan("teams"));
                services.bind::<Billing, _>(move |_| {
                    let attempt = billing_calls.fetch_add(1, Ordering::Relaxed);
                    Box::pin(async move {
                        if attempt == 0 {
                            return Err(openrust::contracts::container::BindingResolutionError::FactoryFailed {
                                service: "Billing",
                                source: openrust::abort_with(503, "计费服务暂不可用").with_header("retry-after", "60").into(),
                            });
                        }
                        Ok(Billing)
                    })
                });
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
                router.get("/shared", shared_page)?.middleware(ShareFeatures::<Customer>::new());
                router.get("/scope", prelude_consumer::read)?;
                router.post("/banner", write_named_banner)?;
                router.get("/banner", || async { feature::value(global_banner).await.map(Json) })?;
                router.get("/billing", || async { Team.features().active(billing_portal).await.map(Json) })?;
                router.get("/unshared", || async { template_error("{{ feature('global_banner') }}") })?;
                router.get("/unknown", || async { template_error("{{ feature('global-banner') }}") })?
                    .middleware(ShareFeatures::<Customer>::default());
                router.get("/wrong-scope", || async { template_error("{{ feature('team_preview') }}") })?
                    .middleware(ShareFeatures::<Customer>::new());
                Ok(())
            }))
    }).unwrap()
}

#[tokio::test]
async fn injected_feature_dependency_errors_preserve_http_and_allow_retry() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = app_with_billing(false, "memory", calls.clone());
    app.boot().await.unwrap();
    let missing = app
        .app()
        .scope(Team.features().active(directory_access))
        .await
        .unwrap_err();
    assert!(
        missing
            .to_string()
            .contains("特性 `directory_access` 的依赖注入失败")
    );

    request(&app, Method::GET, "/api/billing", "")
        .await
        .assert_status(503)
        .assert_header("retry-after", "60");
    for _ in 0..2 {
        request(&app, Method::GET, "/api/billing", "")
            .await
            .assert_ok()
            .assert_exact_json(&json!(true));
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn prelude_exposes_option_scopes_to_http_consumers() {
    let app = app(false, "memory");
    for (customer, member, guest) in [("member", true, false), ("", false, true)] {
        request(&app, Method::GET, "/api/scope", customer)
            .await
            .assert_ok()
            .assert_exact_json(&json!({"member":member,"guest":guest}));
    }
}

#[tokio::test]
async fn invalid_named_activation_returns_422_and_keeps_the_stored_value() {
    let app = app(false, "memory");
    request(&app, Method::POST, "/api/banner", "")
        .json("selected")
        .await
        .assert_ok()
        .assert_exact_json(&json!("selected"));
    for input in [json!({"color":"red"}), json!(false)] {
        request(&app, Method::POST, "/api/banner", "")
            .json(input)
            .await
            .assert_status(422)
            .assert_see("global_banner", false);
        request(&app, Method::GET, "/api/banner", "")
            .await
            .assert_ok()
            .assert_exact_json(&json!("selected"));
    }
}

fn request(app: &TestApp, method: Method, path: &str, customer: &str) -> TestRequest {
    app.app()
        .request(method, path)
        .header("accept", "application/json")
        .header("x-customer", customer)
}

#[tokio::test]
async fn require_feature_resolves_users_guests_and_global_flags() {
    let app = app(true, "memory");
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
    let app = app(false, "memory");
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

#[tokio::test]
async fn share_features_batches_scopes_and_reuses_values_in_a_blade_request() {
    let mut app = app(false, "database");
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .scope(async { feature::fake(planned, false) })
        .await;
    let database = app.app().make::<DatabaseManager>().await.unwrap();
    let connection = database.connection(None).unwrap();
    connection.enable_query_log();
    for (customer, expected, key) in [
        ("member", "member preview preview", "Customer|7"),
        ("", "guest preview preview", "__feature_null"),
    ] {
        connection.flush_query_log();
        let response = request(&app, Method::GET, "/api/shared", customer).await;
        let body = std::str::from_utf8(response.assert_ok().body()).unwrap();
        assert_eq!(
            body.split_whitespace().collect::<Vec<_>>().join(" "),
            expected
        );
        let reads = connection
            .get_query_log()
            .into_iter()
            .filter(|entry| {
                entry.query.to_ascii_lowercase().starts_with("select")
                    && entry.query.contains("features")
            })
            .collect::<Vec<_>>();
        assert_eq!(reads.len(), 1);
        assert!(
            matches!(&reads[0].bindings, QueryBindings::Positional(values)
            if values.iter().any(|value| value == &key.into()) && values.iter().any(|value| value == &"__feature_global".into()))
        );
    }
    request(&app, Method::GET, "/api/unshared", "member")
        .await
        .assert_ok()
        .assert_see("需要当前路由启用 ShareFeatures", false);
    request(&app, Method::GET, "/api/unknown", "member")
        .await
        .assert_ok()
        .assert_see("是否指 `global_banner`", false);
    request(&app, Method::GET, "/api/wrong-scope", "member")
        .await
        .assert_ok()
        .assert_see("不属于当前用户或全局作用域", false);
}
