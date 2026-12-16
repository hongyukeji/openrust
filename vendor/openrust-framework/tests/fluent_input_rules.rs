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
        Ok(request.try_header("x-denied")?.is_none())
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
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/orders/{limit}", store);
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

#[openrust::input]
struct Line {
    #[serde(rename = "displaySku")]
    #[validate(required, max_length(6), label = "SKU")]
    sku: Option<String>,
}

fn collection_rules(rules: Rules) -> Rules {
    rules
        .nested::<Line>("primary")
        .each::<Line>("lines")
        .label("lines", "line items")
        .invalid("lines", "Submit :attribute as a list.")
        .each_value("lines", [Rule::required()])
        .each::<Line>("translated")
        .keyed("translated")
        .nullable_items("translated")
        .item_label("translated", "translation")
        .item_invalid("translated", "Submit :attribute as an object.")
        .each_value("tags", [Rule::string().message("Invalid :attribute.")])
        .item_label("tags", "tag")
        .field("tags", [Rule::bail(), Rule::max_items(2)])
        .each_value("emptyable", [Rule::string()])
        .nullable_items("emptyable")
        .each_value("replaced", [Rule::integer()])
        .nested::<Line>("replaced")
        .nested::<Line>("replaced_again")
        .each_value("replaced_again", [Rule::integer()])
        .each_value("kind", [Rule::string()])
        .each_value("kind", [Rule::max_length(3)])
}

#[tokio::test]
async fn collection_rules_use_typed_children_and_submitted_list_and_map_keys() {
    let rules = collection_rules(Rules::new());
    let valid = json!({
        "primary":{"displaySku":"ABC"},
        "lines":{"2":{"displaySku":"MT"},"8":{"displaySku":"A"}},
        "translated":{"en":null,"pt":{"displaySku":"B"}},
        "tags":["a","b"],
        "emptyable":[null,"x"],
        "replaced":{"displaySku":"B"},
        "replaced_again":[2], "kind":["abc"]
    });
    rules.validate(valid.as_object().unwrap()).await.unwrap();
    let invalid = json!({
        "primary":true,
        "lines":{"2":{"displaySku":""},"8":null},
        "translated":{"en":null,"pt-BR":{"displaySku":"TOO_LONG"}},
        "tags":[17, 19, 23],
        "emptyable":[null, 10],
        "replaced":{"displaySku":""},
        "replaced_again":[2, "x"], "kind":["abcd"]
    });
    let Err(ValidationError::Invalid(error)) = rules.validate(invalid.as_object().unwrap()).await
    else {
        panic!("应返回集合和子对象错误");
    };
    let errors = error.errors().messages();
    for key in [
        "primary",
        "lines.2.displaySku",
        "lines.8",
        "translated.pt-BR.displaySku",
        "tags",
        "emptyable.1",
        "replaced.displaySku",
        "replaced_again.1",
        "kind.0",
    ] {
        assert!(errors.contains_key(key), "{key}: {errors:?}");
    }
    assert_eq!(errors.len(), 9, "{errors:?}");
    assert!(errors["translated.pt-BR.displaySku"][0].contains("SKU"));
    let wrong_shape =
        json!({"lines":{"a":{"displaySku":"B"}},"translated":[{"displaySku":"A"}],"tags":[1]});
    let Err(ValidationError::Invalid(error)) =
        rules.validate(wrong_shape.as_object().unwrap()).await
    else {
        panic!("应验证集合形状");
    };
    let errors = error.errors().messages();
    assert_eq!(errors["tags.0"], ["Invalid tag."]);
    assert!(errors.contains_key("lines") && errors.contains_key("translated"));
    assert_eq!(errors["lines"], ["Submit line items as a list."]);
    let misconfigured = Rules::new().nullable_items("tags");
    assert!(matches!(
        misconfigured.validate(valid.as_object().unwrap()).await,
        Err(ValidationError::InvalidRule)
    ));
}

#[tokio::test]
async fn shape_messages_keep_explicit_rule_errors_and_hint_named_positions() {
    let rules = Rules::new()
        .field(
            "primary",
            [Rule::array().message("This explicit array rule failed.")],
        )
        .nested::<Line>("primary")
        .invalid("primary", "The shape rule would also fail.")
        .each::<Line>("lines")
        .item_label("lines", "line")
        .item_invalid("lines", "Correct :attribute at position :position.")
        .nested::<Line>("nullable")
        .nullable("nullable")
        .invalid("nullable", "A nullable object is valid.");
    let input = json!({
        "primary": "x",
        "lines": [4, null, {"displaySku":""}],
        "nullable": null,
    });
    let Err(ValidationError::Invalid(error)) = rules.validate(input.as_object().unwrap()).await
    else {
        panic!("应返回显式规则和项目形状错误");
    };
    let errors = error.errors().messages();
    assert_eq!(errors["primary"], ["This explicit array rule failed."]);
    assert_eq!(errors["lines.0"], ["Correct line at position 1."]);
    assert!(errors["lines.1"][0].contains("required"), "{errors:?}");
    assert!(
        errors["lines.2.displaySku"][0].contains("SKU"),
        "{errors:?}"
    );
    assert!(!errors.contains_key("nullable"));
}

#[openrust::input]
struct ImportItems {
    source: String,
}

impl ValidatesRequest for ImportItems {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        Ok(collection_rules(rules))
    }
}

async fn import(Valid(input): Valid<ImportItems>) -> String {
    input.source
}

#[tokio::test]
async fn collection_rule_extensions_apply_over_real_http() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/import", import);
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/import", listener.local_addr().unwrap());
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
    let valid = json!({"source":"http","lines":[{"displaySku":"A"}],"tags":["t"]});
    assert_eq!(post().json(&valid).send().await.unwrap().status(), 200);
    assert_eq!(
        post()
            .form(&[
                ("source", "http"),
                ("lines[2][displaySku]", "A"),
                ("tags[]", "t")
            ])
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let invalid =
        json!({"source":"http","lines":[{"displaySku":""}],"translated":{"en":7},"tags":[1]});
    let response = post().json(&invalid).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    for key in ["lines.0.displaySku", "translated.en", "tags.0"] {
        assert!(body["errors"][key].is_array(), "{key}: {body}");
    }
    assert_eq!(
        body["errors"]["translated.en"],
        json!(["Submit translation as an object."])
    );
    let response = post()
        .json(&json!({"source":"http", "lines":{"named":{"displaySku":"A"}}}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]["lines"],
        json!(["Submit line items as a list."])
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
