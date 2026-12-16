use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{
        http::Kernel as _,
        validation::{Factory as _, Validator as _},
    },
    foundation::configuration::Routing,
    prelude::*,
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet, Rules, ValidationError},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn aliases(rules: Rules) -> Rules {
    rules
        .field("contact.email", [Rule::required(), Rule::email()])
        .alias("contact.email", "e.mail")
        .alias("contact.email", "address")
        .field("items.0.sku", [Rule::max_length(5)])
        .alias("items.0.sku", "ref")
}

#[tokio::test]
async fn standalone_aliases_resolve_precedence_and_keep_submitted_errors_after_reset() {
    let rules = aliases(Rules::new());
    for valid in [
        json!({"contact":{"email":"valid@example.org","e.mail":"x","address":"x"}}),
        json!({"contact":{"e.mail":"valid@example.org","address":"x"}}),
        json!({"contact":{"address":"valid@example.org"},"items":[{"ref":"A"}]}),
    ] {
        rules.validate(valid.as_object().unwrap()).await.unwrap();
    }
    let mut validator = Factory::default()
        .make(
            Data::new(json!({"contact":{"e.mail":"x","address":"valid@example.org"},"items":[{"ref":"longer"}]})).unwrap(),
            RuleSet::try_from(rules).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    assert_eq!(
        validator.get_value("contact.email").unwrap(),
        Some(&json!("x"))
    );
    assert!(matches!(
        validator.validate().await,
        Err(ValidationError::Invalid(_))
    ));
    assert!(validator.errors().has("contact.e.mail"));
    assert!(validator.errors().has("items.0.ref"));
    validator.set_data(Data::new(json!({"contact":{"address":"x"}})).unwrap());
    assert!(matches!(
        validator.validate().await,
        Err(ValidationError::Invalid(_))
    ));
    assert!(validator.errors().has("contact.address"));
    assert!(!validator.errors().has("contact.e.mail"));

    let invalid = Rules::new().alias("items.*.sku", "ref");
    assert!(matches!(
        RuleSet::try_from(invalid),
        Err(ValidationError::InvalidPath)
    ));
}

#[openrust::input]
struct Import {
    source: String,
}

impl ValidatesRequest for Import {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        Ok(aliases(rules)
            .field("document", [Rule::file()])
            .alias("document", "upload"))
    }
}

async fn import(Valid(input): Valid<Import>) -> String {
    input.source
}

#[tokio::test]
async fn request_aliases_validate_json_forms_and_files_over_real_http() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/imports", import);
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/imports", listener.local_addr().unwrap());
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

    let valid = json!({"source":"http","contact":{"email":"valid@example.org","e.mail":"bad"}});
    assert_eq!(post().json(&valid).send().await.unwrap().status(), 200);
    let form = [
        ("source", "http"),
        ("contact[address]", "valid@example.org"),
        ("items[0][ref]", "X"),
    ];
    assert_eq!(post().form(&form).send().await.unwrap().status(), 200);

    let invalid = json!({"source":"http","contact":{"e.mail":"invalid","address":"valid@example.org"},
                         "items":[{"ref":"longer"}],"upload":"not a file"});
    let response = post().json(&invalid).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    for key in ["contact.e.mail", "items.0.ref", "upload"] {
        assert!(body["errors"][key].is_array(), "{key}: {body}");
    }

    let multipart = concat!(
        "--fixed\r\nContent-Disposition: form-data; name=\"source\"\r\n\r\nhttp\r\n",
        "--fixed\r\nContent-Disposition: form-data; name=\"contact[address]\"\r\n\r\nvalid@example.org\r\n",
        "--fixed\r\nContent-Disposition: form-data; name=\"upload\"; filename=\"note.txt\"\r\n",
        "Content-Type: text/plain\r\n\r\nhello\r\n--fixed--\r\n",
    );
    let response = post()
        .header("content-type", "multipart/form-data; boundary=fixed")
        .body(multipart)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, "http");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
