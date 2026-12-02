use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::{http::Kernel as _, validation::Factory as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
    validation::{Data, Factory, Number, Rule, RuleSet},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct StorePrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: String,
    #[validate(decimal(1, 3))]
    measurement: String,
    #[validate(between(0.0, 5.0))]
    rating: f64,
    #[validate(between(u64::MAX - 1, u64::MAX))]
    version: u64,
    #[validate(gte(rating), lte(rating))]
    previous_rating: f64,
    #[validate(gt(rating))]
    high_rating: f64,
    #[validate(lt("rating"))]
    low_rating: f64,
    range: Range,
}

#[openrust::input]
struct Range {
    #[validate(required)]
    minimum: u64,
    #[validate(gte(minimum))]
    maximum: u64,
}

async fn store(Valid(price): Valid<StorePrice>) -> Json<Value> {
    Json(json!({
        "price": price.price,
        "measurement": price.measurement,
        "rating": price.rating,
        "version": price.version,
        "previous_rating": price.previous_rating,
        "high_rating": price.high_rating,
        "low_rating": price.low_rating,
        "range": [price.range.minimum, price.range.maximum],
    }))
}

fn application(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| Ok([("app".into(), json!({"env":"testing", "locale":"en"}))].into()))
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/prices", store)?;
            Ok(())
        }))
}

#[tokio::test]
async fn typed_numeric_rules_distinguish_place_value_over_http() {
    let root = tempfile::tempdir().unwrap();
    let app = application(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/prices", listener.local_addr().unwrap());
    let handler = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, handler).await.unwrap() });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();
    let post = || client.post(&url).header("accept", "application/json");
    let valid = json!({
        "price": "12.50",
        "measurement": "0.001",
        "rating": 1.0,
        "version": u64::MAX,
        "previous_rating": 1.0,
        "high_rating": 1.0000000000000002,
        "low_rating": 0.9999999999999999,
        "range": {"minimum": 3, "maximum": 3},
    });
    let form = [
        ("price", "12.50".into()),
        ("measurement", "0.001".into()),
        ("rating", "1.0".into()),
        ("version", u64::MAX.to_string()),
        ("previous_rating", "1".into()),
        ("high_rating", "1.0000000000000002".into()),
        ("low_rating", "0.9999999999999999".into()),
        ("range[minimum]", "3".into()),
        ("range[maximum]", "3".into()),
    ];
    for request in [post().json(&valid), post().form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["version"], u64::MAX);
        assert_eq!(body["price"], "12.50");
    }
    let invalid = json!({
        "price": "12.53",
        "measurement": "1e-2",
        "rating": 6.0,
        "version": u64::MAX - 2,
        "previous_rating": 5.0,
        "high_rating": 6.0,
        "low_rating": 7.0,
        "range": {"minimum": 5, "maximum": 4},
    });
    let response = post().json(&invalid).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["errors"].as_object().unwrap().len(), 8, "{body}");
    for field in [
        "price",
        "measurement",
        "rating",
        "version",
        "previous_rating",
        "high_rating",
        "low_rating",
        "range.maximum",
    ] {
        assert!(body["errors"][field].is_array(), "{field}: {body}");
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(application).unwrap();
    let console = app.artisan(["route:list", "--json"]).await;
    console.assert_successful();
    assert!(console.stdout.contains("api/prices"));
}

#[tokio::test]
async fn numeric_rule_constructors_reject_invalid_bounds_without_altering_legacy_rules() {
    for (value, rule, expected) in [
        (json!("0.30"), Rule::multiple_of(0.01), true),
        (json!("-0.30"), Rule::multiple_of(-0.03), true),
        (json!("0.31"), Rule::multiple_of(0.03), false),
        (json!(0), Rule::multiple_of(0), false),
        (json!(0), Rule::multiple_of(f64::NAN), false),
        (json!(0), Rule::between(-1, f64::INFINITY), false),
        (json!(1), Rule::between(2, 1), false),
        (json!("2.30"), Rule::decimal(2), true),
        (json!("2.3"), Rule::decimal_between(2, 4), false),
        (json!("1e999999999"), Rule::between(1, 100), false),
        (json!("ab"), Rule::between(2, 2), false),
        (json!("ab"), Rule::parse("between:2,2").unwrap(), true),
        (json!("abc"), Rule::gt("minimum"), false),
        (json!("abc"), Rule::parse("gt:minimum").unwrap(), true),
        (json!(6), Rule::gte("missing"), false),
        (json!(1.0000000000000002), Rule::max_value(1), false),
        (json!("0.30"), Rule::max_value(0.3_f64), true),
        (json!("0.30"), Rule::min_value(0.3_f32), true),
        (json!(1), Rule::min_value(f64::NAN), false),
        (json!(1), Rule::max_value(1_usize), true),
    ] {
        let data = Data::new(json!({"value":value, "minimum":"ab"})).unwrap();
        let rules = RuleSet::new().field("value", [rule]).unwrap();
        let mut validator = Factory::default()
            .make(data, rules, Default::default(), Default::default())
            .unwrap();
        assert_eq!(validator.passes().await.unwrap(), expected, "{value}");
    }

    let wide: Number = u128::MAX.into();
    assert_eq!(wide.to_string(), u128::MAX.to_string());
    let data = Data::new(json!({"count":u64::MAX})).unwrap();
    let rules = RuleSet::new()
        .field("count", [Rule::max_value(wide)])
        .unwrap();
    let mut validator = Factory::default()
        .make(data, rules, Default::default(), Default::default())
        .unwrap();
    assert!(validator.passes().await.unwrap());
}
