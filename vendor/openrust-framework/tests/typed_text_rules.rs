use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{http::Kernel as _, validation::Factory as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct Profile {
    #[validate(alpha, max_length(20))]
    display_name: String,
    #[validate(alpha_dash, ascii, doesnt_start_with("_"), lowercase)]
    username: String,
    #[validate(alpha_num, uppercase)]
    code: String,
    #[validate(starts_with("+1", "+44"), doesnt_end_with("-"))]
    phone: String,
    #[validate(ends_with(".txt", ".md"), doesnt_end_with(".exe.txt"))]
    attachment: String,
    #[validate(digits(4).message("Code must be :digits digits."))]
    pin: String,
    #[validate(digits_between(4, 6), min_digits(4), max_digits(6))]
    ticket: String,
    #[validate(not_one_of("root", "admin"))]
    alias: String,
    key: u64,
    #[validate(same(key))]
    repeat: u64,
    #[validate(different("key"))]
    previous: u64,
    #[serde(default)]
    nested: Option<ProfileCodes>,
}

#[openrust::input]
struct ProfileCodes {
    #[validate(required)]
    key: String,
    #[validate(same(key))]
    repeat: String,
    #[validate(different(key))]
    previous: String,
}

async fn store(Valid(profile): Valid<Profile>) -> Json<Value> {
    let nested = profile
        .nested
        .map(|codes| json!({"key":codes.key, "repeat":codes.repeat, "previous":codes.previous}));
    Json(json!({
        "nested": nested,
        "display_name": profile.display_name,
        "username": profile.username,
        "code": profile.code,
        "phone": profile.phone,
        "attachment": profile.attachment,
        "pin": profile.pin,
        "ticket": profile.ticket,
        "alias": profile.alias,
        "key": profile.key,
        "repeat": profile.repeat,
        "previous": profile.previous,
    }))
}

fn application(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| Ok([("app".into(), json!({"env":"testing", "locale":"en"}))].into()))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/profile", store)?;
            Ok(())
        }))
}

#[tokio::test]
async fn input_text_rules_accept_json_and_form_and_return_field_messages() {
    let temp = tempfile::tempdir().unwrap();
    let app = application(Application::configure(temp.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/profile", listener.local_addr().unwrap());
    let routes = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let valid = json!({
        "display_name": "Jose\u{301}",
        "username": "user_1",
        "code": "RUST7",
        "phone": "+44 123",
        "attachment": "readme.md",
        "pin": "0012",
        "ticket": "00010",
        "alias": "ADMIN",
        "key": 1,
        "repeat": 1,
        "previous": 2,
    });
    let api = || client.post(&url).header("accept", "application/json");
    let form: Vec<_> = valid
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| {
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            (key, text)
        })
        .collect();
    for request in [api().json(&valid), api().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["repeat"], 1);
        assert_eq!(body["pin"], "0012");
    }
    let mut valid_nested = valid.clone();
    valid_nested["nested"] = json!({"key":"inner", "repeat":"inner", "previous":"other"});
    let response = api().json(&valid_nested).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["nested"]["repeat"], "inner");

    let invalid = json!({
        "display_name": "Jose-2",
        "username": "_RüST",
        "code": "Ab-c",
        "phone": "+86-",
        "attachment": "bad.exe.txt",
        "pin": "００１２",
        "ticket": "1234567",
        "alias": "admin",
        "key": 1,
        "repeat": 2,
        "previous": 1,
        "nested": {"key":"inner", "repeat":"outer", "previous":"inner"},
    });
    let response = api().json(&invalid).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    let errors = body["errors"].as_object().unwrap();
    assert_eq!(
        errors.keys().collect::<Vec<_>>(),
        [
            "alias",
            "attachment",
            "code",
            "display_name",
            "nested.previous",
            "nested.repeat",
            "phone",
            "pin",
            "previous",
            "repeat",
            "ticket",
            "username"
        ]
    );
    assert_eq!(errors["pin"][0], "Code must be 4 digits.");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut test_app = TestApp::create(application).unwrap();
    let routes = test_app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/profile"), "{routes:?}");
}

#[tokio::test]
async fn constructors_preserve_literal_affixes_and_typed_choices() {
    let rules = RuleSet::new()
        .field("ascii", [Rule::ascii()])
        .unwrap()
        .field("identifier", [Rule::starts_with(["x, y"])])
        .unwrap()
        .field("numeric", [Rule::not_one_of(["1"])])
        .unwrap()
        .field("boolean", [Rule::not_one_of([true])])
        .unwrap();
    let data = Data::new(
        json!({"ascii":"a\u{0001}b", "identifier":"x, y-z", "numeric":1, "boolean":false}),
    )
    .unwrap();
    let factory = Factory::default();
    let mut validator = factory
        .make(data, rules, Default::default(), Default::default())
        .unwrap();
    assert!(validator.passes().await.unwrap());

    let rules = RuleSet::new()
        .field("ascii", [Rule::parse("ascii").unwrap()])
        .unwrap();
    let mut validator = factory
        .make(
            Data::new(json!({"ascii":"a\u{0001}b"})).unwrap(),
            rules,
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert!(!validator.passes().await.unwrap());
}
