use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    foundation::configuration::{ApplicationBuilder, Routing},
    prelude::*,
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct Register {
    #[serde(default)]
    #[validate(accepted.message("Accept the terms."), not_one_of(false).message("Unexpected terms."))]
    terms: bool,
    #[serde(default)]
    newsletter: bool,
    #[validate(declined)]
    marketing: Option<bool>,
    #[validate(present)]
    memo: Option<String>,
    #[validate(missing)]
    internal_id: Option<String>,
    #[validate(filled)]
    nickname: Option<String>,
    #[validate(prohibited.message("Do not send this code."), regex(r"\A[A-Z]+\z").message("The code is malformed."))]
    reserved_code: Option<String>,
    #[validate(required)]
    count: u8,
    #[validate(required)]
    archived: bool,
}

async fn register(Valid(input): Valid<Register>) -> Json<Value> {
    Json(json!({
        "terms": input.terms, "newsletter": input.newsletter, "marketing": input.marketing,
        "memo": input.memo, "internal_id": input.internal_id, "nickname": input.nickname,
        "reserved_code": input.reserved_code, "count": input.count, "archived": input.archived,
    }))
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_route_files(Routing::default().api(|router: &mut Router| {
        router.post("/register", register);
        Ok(())
    }))
}

#[tokio::test]
async fn presence_and_checkbox_rules_run_through_json_and_form() {
    let mut app = TestApp::create(configure).unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/register", listener.local_addr().unwrap());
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
    let valid = json!({"terms":true, "marketing":false, "memo":null, "count":0, "archived":false});
    let form = [
        ("terms", "on"),
        ("marketing", "off"),
        ("memo", ""),
        ("count", "0"),
        ("archived", "false"),
    ];
    for request in [post().json(&valid), post().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["terms"], true);
        assert_eq!(body["newsletter"], false);
        assert_eq!(body["memo"], Value::Null);
        assert_eq!(body["count"], 0);
        assert_eq!(body["archived"], false);
    }

    let mut missing = valid.clone();
    let fields = missing.as_object_mut().unwrap();
    for key in ["terms", "marketing", "memo"] {
        fields.remove(key);
    }
    let response = post().json(&missing).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["errors"]["terms"], json!(["Accept the terms."]));
    assert!(body["errors"]["marketing"].is_array());
    assert!(body["errors"]["memo"].is_array());
    assert!(
        !body["errors"]
            .as_object()
            .unwrap()
            .contains_key("newsletter")
    );

    let rejected = json!({
        "terms":false, "marketing":true, "memo":"", "count":0, "archived":false,
        "internal_id":null, "nickname":"  ", "reserved_code":"malformed",
    });
    let response = post().json(&rejected).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["errors"]["terms"], json!(["Accept the terms."]));
    assert!(body["errors"]["internal_id"].is_array());
    assert!(body["errors"]["nickname"].is_array());
    assert!(body["errors"]["marketing"].is_array());
    assert_eq!(
        body["errors"]["reserved_code"],
        json!(["Do not send this code.", "The code is malformed."])
    );
    assert!(!body["errors"].as_object().unwrap().contains_key("memo"));

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/register"), "{routes:?}");
}
