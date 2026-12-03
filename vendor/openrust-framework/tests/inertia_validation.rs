#![cfg(feature = "inertia")]

use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    inertia::{self, Config, Middleware, Page, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
    validation::{InvalidInput, RuleSet},
};
use serde_json::{Value, json};

struct Pages {
    all: bool,
}

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("test-version".into())
    }

    fn configure(&self, config: Config) -> Config {
        config.all_errors(self.all)
    }
}

async fn form() -> Page {
    inertia::render("Pages/Form", props! { mode => "example" })
}

fn validate_email(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let rules = RuleSet::parse([("email", "required|email")])?;
        request.validate(rules).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

async fn taken_email() -> Result<Response, HttpError> {
    Err(InvalidInput::new()
        .with("email", "This email is already registered.")
        .with("email", "Use a different email address.")
        .for_form("signup")
        .into())
}

fn fixture() -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"name":"Example","locale":"en","fallback_locale":"en","key":"a".repeat(32),"url":"https://example.test"})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .with_routing(Routing::default().web(|router: &mut Router| {
                let middleware = inertia::middleware(Pages { all: false });
                let all_messages = inertia::middleware(Pages { all: true });
                router.get("/form", form)?.middleware(middleware.clone());
                router.get("/signup", form)?.middleware(all_messages.clone());
                router.post("/form", validate_email)?.middleware(middleware);
                router.post("/signup", taken_email)?.middleware(all_messages);
                Ok(())
            }))
    }).unwrap();
    let path = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(
        path.join("app.blade.html"),
        "<html><head>{!! $inertia_head !!}</head><body><form>@csrf</form><b>{{ request()->query('tab', 'default') }}</b><i>{{ old('email', 'none') }}</i>{!! $inertia !!}</body></html>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn validation_errors_reach_the_selected_inertia_form_and_survive_asset_version_reload() {
    let fixture = fixture();
    let app = fixture.app();
    let redirect = app
        .post("/form")
        .header("x-inertia", "true")
        .from("/form")
        .form(json!({ "email": "" }))
        .await;
    redirect
        .assert_status(302)
        .assert_header("location", "/form");
    redirect.assert_session_present("errors.default");

    let conflict = MakesHttpRequests::get(app, "/form")
        .with_cookies_from(&redirect)
        .header("x-inertia", "true")
        .header("x-inertia-version", "old")
        .await;
    conflict.assert_status(409);

    let retry = MakesHttpRequests::get(app, "/form")
        .with_cookies_from(&conflict)
        .await;
    retry.assert_ok().assert_inertia().has("errors.email");
    let next = MakesHttpRequests::get(app, "/form")
        .with_cookies_from(&retry)
        .header("x-inertia", "true")
        .header("x-inertia-version", "test-version")
        .await;
    next.assert_ok()
        .assert_inertia()
        .equals("errors", json!({}));

    let redirected = app
        .post("/form")
        .header("x-inertia", "true")
        .from("/form")
        .form(json!({ "email": "invalid" }))
        .await;
    redirected.assert_status(302);
    let scoped = MakesHttpRequests::get(app, "/form")
        .header("x-inertia", "true")
        .header("x-inertia-version", "test-version")
        .header("x-inertia-error-bag", "billing")
        .with_cookies_from(&redirected)
        .await;
    scoped
        .assert_ok()
        .assert_inertia()
        .has("errors.billing.email")
        .missing("errors.email");
}

#[tokio::test]
async fn named_errors_keep_every_message_without_changing_the_json_validation_response() {
    let fixture = fixture();
    let app = fixture.app();
    let redirect = app
        .post("/signup")
        .header("x-inertia", "true")
        .from("/signup")
        .await;
    redirect
        .assert_status(302)
        .assert_header("location", "/signup");

    let response = MakesHttpRequests::get(app, "/signup")
        .header("x-inertia", "true")
        .header("x-inertia-version", "test-version")
        .with_cookies_from(&redirect)
        .await;
    response.assert_ok().assert_inertia().equals(
        "errors.signup.email",
        json!([
            "This email is already registered.",
            "Use a different email address."
        ]),
    );
    let json_validation = app
        .post("/form")
        .header("accept", "application/json")
        .form(json!({ "email": "" }))
        .await;
    json_validation
        .assert_unprocessable()
        .assert_header_missing("x-inertia");
    assert!(json_validation.json::<Value>().unwrap()["errors"]["email"].is_array());
}

#[tokio::test]
async fn root_blade_uses_real_request_queries_csrf_and_session_flash() {
    let fixture = fixture();
    let app = fixture.app();
    let initial = MakesHttpRequests::get(app, "/form?tab=signup").await;
    initial.assert_ok().assert_see_html("<b>signup</b>");
    let token = initial.session("_token").and_then(Value::as_str).unwrap();
    initial.assert_see_html(format!("name=\"_token\" value=\"{token}\""));
    let redirect = app
        .post("/form")
        .with_cookies_from(&initial)
        .from("/form?tab=signup")
        .form(json!({"_token":token,"email":"invalid email"}))
        .header("x-inertia", "true")
        .await;
    redirect.assert_redirect(Some("/form?tab=signup"));
    let page = MakesHttpRequests::get(app, "/form?tab=signup")
        .with_cookies_from(&redirect)
        .await;
    page.assert_ok().assert_see_html("<i>invalid email</i>");
    page.assert_inertia().has("errors.email");
}
