use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{
        http::Kernel as _,
        validation::{Factory as _, Validator as _},
    },
    foundation::configuration::Routing,
    prelude::*,
    testing::TestApp,
    validation::{Data, Factory, Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
enum Status {
    Draft,
    Published,
}

#[openrust::input]
#[validate(anyone)]
struct Order {
    #[validate(one_of("2026-12-18T00:00:00Z"))]
    instant: jiff::Timestamp,
    #[validate(not_one_of("2026-12-18T08:00:00+08:00"))]
    excluded: jiff::Timestamp,
    #[validate(one_of("1"))]
    wrapped: Option<Value>,
    #[validate(one_of("draft"))]
    status: Status,
    #[validate(one_of("02.0"))]
    count: u32,
    #[validate(one_of("on"))]
    enabled: bool,
    #[validate(one_of("0.1"))]
    ratio: f32,
    #[validate(not_one_of("03.0"))]
    priority: u32,
    #[validate(one_of("550E8400-E29B-41D4-A716-446655440000"))]
    id: uuid::Uuid,
    #[validate(one_of("01"))]
    code: String,
    #[validate(one_of("1"))]
    raw_flag: Value,
    #[validate(one_of("2"))]
    raw_number: Value,
    #[validate(one_of(""))]
    raw_empty: Value,
}

async fn store(Valid(order): Valid<Order>) -> Json<Value> {
    Json(order.validation_data().unwrap().as_value().clone())
}

#[tokio::test]
async fn declared_choices_use_decoded_types_over_real_json_and_forms() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/orders", store);
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/orders", listener.local_addr().unwrap());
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
    let id = "550e8400-e29b-41d4-a716-446655440000";
    let data = json!({"status":"draft","count":2,"enabled":true,"ratio":0.1,"priority":1,"id":id,"code":"01",
        "raw_flag":true,"raw_number":2.0,"raw_empty":false,"wrapped":true,
        "instant":"2026-12-18T08:00:00+08:00","excluded":"2026-12-18T00:00:01Z"});
    let form = [
        ("instant", "2026-12-18T08:00:00+08:00"),
        ("excluded", "2026-12-18T00:00:01Z"),
        ("wrapped", "1"),
        ("status", "draft"),
        ("count", "2"),
        ("enabled", "on"),
        ("ratio", "0.1"),
        ("priority", "1"),
        ("id", id),
        ("code", "01"),
        ("raw_flag", "1"),
        ("raw_number", "2"),
        ("raw_empty", ""),
    ];
    for request in [post().json(&data), post().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["count"], 2);
        assert_eq!(body["enabled"], true);
        assert_eq!(body["code"], "01");
    }
    let mut data = data;
    for overflow in [json!(1e40), json!(-1e40)] {
        data["ratio"] = overflow;
        let response = post().json(&data).send().await.unwrap();
        assert_eq!(response.status(), 422);
        let body: Value = response.json().await.unwrap();
        assert!(body["errors"]["ratio"].is_array(), "{body}");
    }
    data["instant"] = json!("2026-12-18T00:00:01Z");
    data["excluded"] = json!("2026-12-18T00:00:00Z");
    data["wrapped"] = json!(false);
    data["status"] = json!("published");
    data["count"] = json!(3);
    data["enabled"] = json!(false);
    data["ratio"] = json!(0.1001);
    data["priority"] = json!(3);
    data["id"] = json!("550e8400-e29b-41d4-a716-446655440001");
    data["code"] = json!("1");
    data["raw_flag"] = json!(false);
    data["raw_number"] = json!(2.1);
    data["raw_empty"] = json!(true);
    let response = post().json(&data).send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    for key in [
        "status",
        "count",
        "enabled",
        "ratio",
        "priority",
        "id",
        "code",
        "instant",
        "excluded",
        "wrapped",
        "raw_flag",
        "raw_number",
        "raw_empty",
    ] {
        assert!(body["errors"][key].is_array(), "{key}: {body}");
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}

#[tokio::test]
async fn programmatic_choices_keep_existing_exact_value_equality() {
    for (value, passes) in [(json!("2"), true), (json!(2), false)] {
        let rules = RuleSet::new()
            .field("choice", [Rule::one_of(["2"])])
            .unwrap();
        let mut validator = Factory::default()
            .make(
                Data::new(json!({"choice":value})).unwrap(),
                rules,
                Default::default(),
                Default::default(),
            )
            .unwrap();
        assert_eq!(validator.validate().await.is_ok(), passes);
    }
}
