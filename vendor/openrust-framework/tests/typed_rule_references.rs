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
#[serde(rename_all = "camelCase")]
struct Address {
    #[serde(alias = "country", rename = "country.code")]
    country_code: String,
    booking_date: String,
}

#[openrust::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
struct StoreOrder {
    #[serde(rename = "limits.max", alias = "limit")]
    allowed_quantity: u64,
    #[validate(lte(allowed_quantity))]
    quantity: u64,
    #[serde(alias = "delivery")]
    shipping: Option<Box<Address>>,
    #[validate(same(shipping.country_code))]
    billing_country: String,
    #[validate(different("shipping.country\\.code"))]
    previous_country: String,
    #[validate(after(shipping.booking_date))]
    shipped_on: String,
}

#[openrust::input]
#[validate(anyone)]
struct StoreOrders {
    lines: Vec<StoreOrder>,
}

async fn order(Valid(input): Valid<StoreOrder>) -> Json<Value> {
    let shipping = input.shipping.expect("通过比较的订单必须有地址");
    Json(json!({
        "limit":input.allowed_quantity, "quantity":input.quantity,
        "country": shipping.country_code, "billing":input.billing_country,
        "previous":input.previous_country, "shipped_on":input.shipped_on,
    }))
}

async fn orders(Valid(input): Valid<StoreOrders>) -> Json<Value> {
    Json(json!({"count":input.lines.len()}))
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_route_files(Routing::default().api(|router: &mut Router| {
        router.post("/order", order);
        router.post("/orders", orders);
        Ok(())
    }))
}

#[tokio::test]
async fn rust_field_references_follow_serde_paths_and_each_list_item() {
    let mut fixture = TestApp::create(configure).unwrap();
    let mut kernel = fixture.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap();

    let valid = json!({
        "limit": 8,
        "quantity": 6,
        "delivery": {"country":"US", "bookingDate":"2026-08-01"},
        "billingCountry":"US",
        "previousCountry":"CA",
        "shippedOn":"2026-08-02",
    });
    let form = [
        ("limit", "8"),
        ("quantity", "6"),
        ("delivery[country]", "US"),
        ("delivery[bookingDate]", "2026-08-01"),
        ("billingCountry", "US"),
        ("previousCountry", "CA"),
        ("shippedOn", "2026-08-02"),
    ];
    let post = |path| {
        client
            .post(format!("{base}/{path}"))
            .header("accept", "application/json")
    };
    for request in [post("order").json(&valid), post("order").form(&form)] {
        let response = request.send().await.unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["limit"], 8);
        assert_eq!(body["country"], "US");
        assert_eq!(body["quantity"], 6);
    }

    let mut invalid = valid.clone();
    invalid["quantity"] = json!(9);
    invalid["billingCountry"] = json!("FR");
    invalid["previousCountry"] = json!("US");
    invalid["shippedOn"] = json!("2026-07-31");

    let response = post("orders")
        .json(&json!({"lines": [valid, invalid]}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    for path in ["quantity", "billingCountry", "previousCountry", "shippedOn"] {
        assert!(
            body["errors"][format!("lines.1.{path}")].is_array(),
            "{body}"
        );
    }
    assert_eq!(body["errors"].as_object().unwrap().len(), 4);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let routes = fixture.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/orders"), "{routes:?}");
}
