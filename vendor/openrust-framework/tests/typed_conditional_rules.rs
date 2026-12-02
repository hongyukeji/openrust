use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _, foundation::configuration::Routing, prelude::*, testing::TestApp,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

#[openrust::input]
struct Address {
    #[serde(alias = "country", rename = "country.code")]
    country_code: String,
}

#[openrust::input]
#[serde(rename_all = "camelCase")]
struct Shipment {
    mode: String,
    enabled: Option<String>,
    count: Option<String>,
    terms: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    shipping: Option<Box<Address>>,
    #[validate(required_if(shipping.country_code, "US"))]
    state: Option<String>,
    #[validate(required_if(enabled, true))]
    reason: Option<String>,
    #[validate(required_if(count, 2))]
    count_reason: Option<String>,
    #[validate(required_unless(mode, "pickup"))]
    carrier: Option<String>,
    #[validate(required_with(phone, email))]
    contact_name: Option<String>,
    #[validate(required_with_all(phone, email))]
    preferred_contact: Option<String>,
    #[validate(required_without(phone, email))]
    contact_fallback: Option<String>,
    #[validate(required_without_all(phone, email))]
    no_contact_reason: Option<String>,
    #[validate(required_if_accepted(terms))]
    accepted_signature: Option<String>,
    #[validate(required_if_declined(terms))]
    declined_reason: Option<String>,
    #[validate(prohibited_if(mode, "pickup"))]
    label: Option<String>,
    #[validate(prohibited_unless(mode, "ship"))]
    tracking: Option<String>,
    #[validate(prohibited_if_accepted(terms))]
    declined_signature: Option<String>,
    #[validate(prohibited_if_declined(terms))]
    accepted_notes: Option<String>,
    #[validate(prohibits(phone, email))]
    guest: Option<String>,
    #[validate(accepted_if(mode, "ship"))]
    delivery_terms: Option<String>,
    #[validate(declined_if(mode, "ship"))]
    pickup_terms: Option<String>,
    #[validate(present_if(mode, "ship"))]
    gift_message: Option<String>,
    #[validate(present_unless(mode, "pickup"))]
    insurance: Option<String>,
    #[validate(present_with(phone, email))]
    contact_time: Option<String>,
    #[validate(present_with_all(phone, email))]
    contact_timezone: Option<String>,
    #[validate(missing_if(mode, "ship"))]
    pickup_location: Option<String>,
    #[validate(missing_unless(mode, "ship"))]
    delivery_location: Option<String>,
    #[validate(missing_with(phone, email))]
    anonymous_name: Option<String>,
    #[validate(missing_with_all(phone, email))]
    anonymous_code: Option<String>,
}

#[openrust::input]
#[validate(anyone)]
struct Batch {
    shipments: Vec<Shipment>,
}

async fn store(Valid(batch): Valid<Batch>) -> String {
    batch.shipments.len().to_string()
}

#[tokio::test]
async fn declared_conditions_check_aliased_siblings_on_real_http() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().api(|router: &mut Router| {
            router.post("/shipments", store)?;
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api/shipments", listener.local_addr().unwrap());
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

    let pickup = json!({
        "mode":"pickup", "shipping":{"country":"us"}, "count":"02.0", "countReason":"confirmed",
        "enabled":"off", "phone":null, "contactTime":null,
        "contactFallback":"at counter", "noContactReason":"walk-in",
        "terms":"off", "declinedReason":"opted out"
    });
    let ship = json!({
        "mode":"ship", "shipping":{"country":"US"}, "state":"CA",
        "enabled":"on", "reason":"manual review", "carrier":"post",
        "phone":"01234", "email":"contact@example.test", "contactName":"Sam", "preferredContact":"email",
        "terms":"on", "acceptedSignature":"Sam", "deliveryTerms":"yes", "pickupTerms":"no",
        "giftMessage":null, "insurance":null, "contactTime":null, "contactTimezone":null
    });
    let response = post()
        .json(&json!({"shipments":[&pickup, &ship]}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");

    let form = [
        ("shipments[0][mode]", "pickup"),
        ("shipments[0][shipping][country]", "us"),
        ("shipments[0][enabled]", "on"),
        ("shipments[0][reason]", "override"),
        ("shipments[0][count]", "2"),
        ("shipments[0][countReason]", "confirmed"),
        ("shipments[0][contactFallback]", "at counter"),
        ("shipments[0][noContactReason]", "walk-in"),
    ];
    let response = post().form(&form).send().await.unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");

    let invalid_pickup = json!({
        "mode":"pickup", "terms":"off", "shipping":{"country":"us"}, "contactFallback":"counter",
        "label":"post", "tracking":"x", "acceptedNotes":"x", "deliveryLocation":null
    });
    let invalid_ship = json!({
        "mode":"ship", "shipping":{"country":"US"}, "enabled":"on", "count":"2.0",
        "phone":"01234", "email":"contact@example.test", "terms":"on", "guest":"x",
        "declinedSignature":"x", "pickupLocation":null, "anonymousName":null, "anonymousCode":null
    });
    let response = post()
        .json(&json!({"shipments":[invalid_pickup, invalid_ship]}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 422, "{body}");
    let expected = [
        (
            "0",
            &[
                "noContactReason",
                "declinedReason",
                "label",
                "tracking",
                "acceptedNotes",
                "deliveryLocation",
            ][..],
        ),
        (
            "1",
            &[
                "state",
                "reason",
                "countReason",
                "carrier",
                "contactName",
                "preferredContact",
                "acceptedSignature",
                "guest",
                "declinedSignature",
                "deliveryTerms",
                "pickupTerms",
                "giftMessage",
                "insurance",
                "contactTime",
                "contactTimezone",
                "pickupLocation",
                "anonymousName",
                "anonymousCode",
            ][..],
        ),
    ];
    for (index, fields) in expected {
        for field in fields {
            assert!(
                body["errors"][format!("shipments.{index}.{field}")].is_array(),
                "{field}: {body}"
            );
        }
    }
    assert_eq!(body["errors"].as_object().unwrap().len(), 24, "{body}");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
}
