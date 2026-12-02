use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    foundation::configuration::Routing,
    prelude::*,
    testing::TestApp,
    validation::{Rule, RuleSet, Rules, ValidationError},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[tokio::test]
async fn standalone_rules_append_mixed_builders_and_customize_errors() {
    let rules = Rules::new()
        .field("name", [Rule::required().message("Enter :attribute.")])
        .label("name", "project")
        .label("name", "project name")
        .field("name", [Rule::max_length(5).message("Shorten :attribute.")])
        .field("format", (Rule::required(), Rule::regex(r"/\A[a-z]+\z/")))
        .field("subtitle", [Rule::required().message("Enter :attribute.")])
        .sometimes("subtitle")
        .field("quantity", [Rule::integer()])
        .nullable("quantity");
    let success = json!({"name":"cargo","format":"text","quantity":null});
    rules.validate(success.as_object().unwrap()).await.unwrap();
    for (input, expected) in [
        (json!({"format":"text"}), "Enter project name."),
        (
            json!({"name":"longer","format":"text"}),
            "Shorten project name.",
        ),
    ] {
        let result = rules.validate(input.as_object().unwrap()).await;
        let Err(ValidationError::Invalid(error)) = result else {
            panic!("应返回字段错误，实际 {result:?}");
        };
        assert_eq!(error.errors().messages()["name"], [expected]);
    }
    let invalid = json!({"name":"cargo","format":"TEXT","subtitle":null,"quantity":"text"});
    let Err(ValidationError::Invalid(error)) = rules.validate(invalid.as_object().unwrap()).await
    else {
        panic!("应分别报告无效格式、标题与数量");
    };
    assert_eq!(
        error
            .errors()
            .messages()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["format", "subtitle", "quantity"],
    );
    let invalid_path = Rules::new().field(r"name.\invalid", [Rule::required()]);
    assert!(matches!(
        RuleSet::try_from(invalid_path),
        Err(ValidationError::InvalidPath)
    ));
}

#[openrust::input]
struct Store {
    #[validate(required, min_value(1))]
    quantity: u32,
}

impl ValidatesRequest for Store {
    async fn authorize(request: &mut Request) -> Result<bool, HttpError> {
        Ok(request.header("x-denied")?.is_none())
    }

    async fn fluent_rules(&self, request: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        let limit = request
            .route("limit")
            .unwrap()
            .parse::<u32>()
            .map_err(|_| HttpError::NotFound)?;
        Ok(rules.label("quantity", "order quantity").field(
            "quantity",
            [Rule::max_value(limit).message("Reduce :attribute.")],
        ))
    }
}

async fn store(Valid(input): Valid<Store>) -> String {
    input.quantity.to_string()
}

#[tokio::test]
async fn fluent_request_rules_extend_declared_rules_over_real_http() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/orders/{limit}", store)?;
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/orders", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = |limit| {
        client
            .post(format!("{base}/{limit}"))
            .header("accept", "application/json")
    };
    for request in [
        post("3").json(&json!({"quantity":2})),
        post("3").form(&[("quantity", "2")]),
    ] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, "2");
    }
    for (quantity, contains) in [(0, "1"), (4, "Reduce order quantity.")] {
        let response = post("3")
            .json(&json!({"quantity":quantity}))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 422, "{body}");
        assert!(
            body["errors"]["quantity"][0]
                .as_str()
                .unwrap()
                .contains(contains),
            "{body}"
        );
    }
    let not_found = post("invalid")
        .json(&json!({"quantity":2}))
        .send()
        .await
        .unwrap();
    assert_eq!(not_found.status(), 404);
    let forbidden = post("invalid")
        .header("x-denied", "1")
        .body("invalid json")
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), 403);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
