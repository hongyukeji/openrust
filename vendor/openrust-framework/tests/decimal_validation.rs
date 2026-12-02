use std::{collections::HashSet, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::Json,
    numeric::{Decimal, MAX_DECIMAL_DIGITS, MAX_DECIMAL_EXPONENT},
    routing::Router,
    validation::{Rule, Rules, Valid, Validate},
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
#[validate(anyone)]
struct ProductPrice {
    #[validate(required, decimal(2), min_value(0), multiple_of(0.05))]
    price: Decimal,
}

async fn calculate(Valid(input): Valid<ProductPrice>) -> Json<Value> {
    let fee: Decimal = "0.05".parse().unwrap();
    Json(json!({"subtotal": &input.price, "total": input.price + fee}))
}

#[test]
fn decimal_keeps_precision_scale_and_equality_across_arithmetic_and_serde() {
    let base: Decimal = "9007199254740993.25".parse().unwrap();
    let fee: Decimal = "0.05".parse().unwrap();
    assert_eq!((&base + &fee).to_string(), "9007199254740993.30");
    assert_eq!((&base - &fee).to_string(), "9007199254740993.20");
    assert_eq!((&fee * Decimal::from(4)).to_string(), "0.20");
    assert_eq!((Decimal::from(1) / Decimal::from(4)).to_string(), "0.25");
    let total: Decimal = [&Decimal::from(1), &fee].into_iter().sum();
    assert_eq!(total.to_string(), "1.05");

    assert_eq!(
        "1.245".parse::<Decimal>().unwrap().round(2).to_string(),
        "1.24"
    );
    assert_eq!(
        "1.255".parse::<Decimal>().unwrap().round(2).to_string(),
        "1.26"
    );
    assert_eq!((-&fee).abs(), fee);
    assert_eq!(base.fractional_digit_count(), 2);
    assert!(Decimal::default().is_zero());
    assert!(Decimal::from(u64::MAX).is_integer());
    assert!(Decimal::try_from(f64::INFINITY).is_err());
    assert_eq!(base.to_i64(), Some(9_007_199_254_740_993));
    assert_eq!(serde_json::to_value(&base).unwrap(), "9007199254740993.25");
    assert_eq!(
        serde_json::from_str::<Decimal>("9007199254740993").unwrap(),
        Decimal::from(9_007_199_254_740_993_i64)
    );
    let scales: HashSet<Decimal> = ["1", "1.00", "100e-2", "-0.0", "0"]
        .into_iter()
        .map(|value| value.parse().unwrap())
        .collect();
    assert_eq!(scales.len(), 2);
    let extreme: Decimal = format!("1e{MAX_DECIMAL_EXPONENT}").parse().unwrap();
    assert!(extreme.to_f64().is_none());
    let _: Decimal = "9".repeat(MAX_DECIMAL_DIGITS).parse().unwrap();
    for input in ["1_00", "1.2.3", "nan", "1e", "1e1001", "1e-1001"] {
        assert!(input.parse::<Decimal>().is_err(), "{input}");
    }
    assert!(
        "9".repeat(MAX_DECIMAL_DIGITS + 1)
            .parse::<Decimal>()
            .is_err()
    );
}

#[tokio::test]
async fn constructed_decimals_use_the_same_declared_rules_and_thresholds() {
    let valid = ProductPrice {
        price: "12.50".parse().unwrap(),
    };
    valid.validate().await.unwrap();
    let wrong_places = ProductPrice {
        price: "12.500".parse().unwrap(),
    };
    assert!(wrong_places.validate().await.is_err());

    let limit = Rules::new().field(
        "price",
        [Rule::min_value(
            "9007199254740993.25".parse::<Decimal>().unwrap(),
        )],
    );
    let exact = json!({"price":"9007199254740993.25"});
    let below = json!({"price":"9007199254740993.24"});
    limit.validate(exact.as_object().unwrap()).await.unwrap();
    assert!(limit.validate(below.as_object().unwrap()).await.is_err());
}

#[tokio::test]
async fn exact_decimal_strings_and_form_text_reach_a_real_http_handler() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure(root.path().into())
        .with_config(|_, _| {
            Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
        })
        .with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/price", calculate)?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/price", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let post = || client.post(&url).header("accept", "application/json");

    for request in [
        post().form(&[("price", "9007199254740993.25")]),
        post().json(&json!({"price":"9007199254740993.25"})),
    ] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(
            body,
            json!({"subtotal":"9007199254740993.25","total":"9007199254740993.30"})
        );
    }
    for number in ["12.500", "12.51", "-12.50", "1e1001"] {
        let response = post().form(&[("price", number)]).send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 422, "{body}");
        assert!(body["errors"]["price"].is_array(), "{body}");
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
