use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{
        http::Kernel as _,
        validation::{Factory as _, Validator as _},
    },
    foundation::configuration::Routing,
    prelude::*,
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet, valid_email},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const CASES: &[(&str, bool)] = &[
    ("reader@example.org", true),
    ("reader+tag@例え.テスト", true),
    ("郵件@例え.テスト", true),
    ("\"quoted local\"@example.org", true),
    ("reader(comment)@example.org", false),
    ("reader@hyphen-.org", false),
    ("reader@example.org.", false),
    ("reader@under_score.org", false),
    ("reader@exam\nple.org", false),
    ("a..b@example.org", false),
];

#[tokio::test]
async fn rust_email_syntax_is_shared_by_the_public_rule_and_helper() {
    let standard = RuleSet::new()
        .field("email", [Rule::email_address()])
        .unwrap();
    let factory = Factory::default();
    for &(email, passes) in CASES {
        assert_eq!(valid_email(email), passes, "{email:?}");
        let mut validator = factory
            .make(
                Data::new(json!({"email":email})).unwrap(),
                standard.clone(),
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(validator.validate().await.is_ok(), passes, "{email:?}");
    }
    assert!(!valid_email(&format!("{}@example.org", "字".repeat(22))));
    assert!(!valid_email(&format!(
        "a@{}",
        vec!["a".repeat(63); 4].join(".")
    )));
}

#[openrust::input]
#[validate(anyone)]
struct EmailInput {
    #[validate(required, email)]
    email: String,
}

async fn store(Valid(input): Valid<EmailInput>) -> String {
    input.email
}

#[tokio::test]
async fn rust_email_declaration_uses_the_native_syntax_over_json_and_form() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/subscribers", store);
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/subscribers", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = || client.post(&url).header("accept", "application/json");
    for &(email, passes) in CASES {
        for request in [
            post().json(&json!({"email":email})),
            post().form(&[("email", email)]),
        ] {
            let response = request.send().await.unwrap();
            let status = response.status();
            if passes {
                assert_eq!(status, 200, "{email:?}");
                assert_eq!(response.text().await.unwrap(), email);
            } else {
                let body: Value = response.json().await.unwrap();
                assert_eq!(status, 422, "{email:?}: {body}");
                assert!(body["errors"]["email"].is_array(), "{body}");
            }
        }
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
