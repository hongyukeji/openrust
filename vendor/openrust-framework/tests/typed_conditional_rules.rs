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

#[openrust::input]
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct ReviewLine {
    #[serde(
        alias = "stage",
        default = "default_review_status",
        deserialize_with = "decode_review_status"
    )]
    status: String,
    quantity: u32,
    #[validate(required_if(status, "approved"))]
    rationale: Option<String>,
    #[validate(prohibited_if(status, "approved"))]
    publication: Option<String>,
    #[validate(prohibited_if(quantity, 0))]
    zero_note: Option<String>,
}

fn default_review_status() -> String {
    "approved".to_owned()
}

fn decode_review_status<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    let text = <String as serde::Deserialize>::deserialize(input)?;
    Ok(text.trim().to_ascii_lowercase())
}

#[openrust::input]
#[validate(anyone)]
struct ReviewBatch {
    lines: Vec<ReviewLine>,
}

#[openrust::input]
#[validate(anyone)]
struct ReviewMap {
    lines: std::collections::BTreeMap<std::net::Ipv6Addr, ReviewLine>,
}

#[openrust::query]
struct ReviewMapQuery {
    lines: std::collections::BTreeMap<std::net::Ipv6Addr, ReviewLine>,
}

#[openrust::input]
#[validate(anyone)]
struct ReorderedReviewBatch {
    #[serde(deserialize_with = "reverse_review_lines")]
    lines: Vec<ReviewLine>,
}

fn reverse_review_lines<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Vec<ReviewLine>, D::Error> {
    let mut lines = <Vec<ReviewLine> as serde::Deserialize>::deserialize(input)?;
    lines.reverse();
    Ok(lines)
}

#[openrust::input]
#[validate(anyone)]
struct SortedReviewBatch {
    lines: std::collections::BTreeSet<ReviewLine>,
}

#[openrust::query]
struct ReviewQuery {
    #[serde(default = "default_review_status")]
    status: String,
    quantity: u32,
    #[validate(prohibited_if(status, "approved"))]
    publication: String,
}

fn review_routes(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/reviews", |Valid(batch): Valid<ReviewBatch>| async move {
        batch.lines.len().to_string()
    });
    router.post(
        "/mapped-reviews",
        |Valid(batch): Valid<ReviewMap>| async move { batch.lines.len().to_string() },
    );
    router.get(
        "/mapped-reviews",
        |Query(batch): Query<ReviewMapQuery>| async move { batch.lines.len().to_string() },
    );
    router.post(
        "/reordered-reviews",
        |Valid(batch): Valid<ReorderedReviewBatch>| async move { batch.lines.len().to_string() },
    );
    router.post(
        "/sorted-reviews",
        |Valid(batch): Valid<SortedReviewBatch>| async move { batch.lines.len().to_string() },
    );
    router.get(
        "/query-reviews",
        |Query(review): Query<ReviewQuery>| async move { review.quantity.to_string() },
    );
    Ok(())
}

#[tokio::test]
async fn decoded_review_lines_keep_their_rules_when_a_neighbor_fails_decoding() {
    let app =
        TestApp::create(|builder| builder.with_route_files(Routing::default().api(review_routes)))
            .unwrap();
    let mut kernel = app.http_kernel();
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
    let post = |route: &str, lines: Value| {
        client
            .post(format!("{base}/{route}"))
            .header("accept", "application/json")
            .json(&json!({ "lines": lines }))
            .send()
    };

    let invalid = post(
        "reviews",
        json!([
            { "stage": " APPROVED ", "quantity": 1 },
            { "stage": "pending", "quantity": "wrong" },
        ]),
    )
    .await
    .unwrap();
    assert_eq!(invalid.status(), 422);
    let errors = invalid.json::<Value>().await.unwrap();
    assert!(errors["errors"]["lines.1.quantity"].is_array(), "{errors}");
    assert!(errors["errors"]["lines.0.rationale"].is_array(), "{errors}");
    assert!(
        errors["errors"].get("lines.1.rationale").is_none(),
        "{errors}"
    );

    let cases: [(Value, &[&str], &[&str]); 4] = [
        (
            json!([
                { "quantity": 1, "publication": "prepared" },
                { "stage": "pending", "quantity": "wrong", "zero_note": "kept" },
            ]),
            &["lines.0.publication", "lines.1.quantity"],
            &["lines.0.rationale", "lines.1.zero_note"],
        ),
        (
            json!([{ "quantity": "wrong", "publication": "prepared" }]),
            &["lines.0.quantity", "lines.0.publication"],
            &["lines.0.rationale"],
        ),
        (
            json!([{ "stage": "pending", "zero_note": "kept" }]),
            &["lines.0.quantity"],
            &["lines.0.zero_note"],
        ),
        (
            json!([{ "stage": null, "quantity": 1, "publication": "kept" }]),
            &["lines.0.stage"],
            &["lines.0.publication"],
        ),
    ];
    for (lines, expected, absent) in cases {
        let response = post("reviews", lines).await.unwrap();
        assert_eq!(response.status(), 422);
        let errors = response.json::<Value>().await.unwrap();
        for path in expected {
            assert!(errors["errors"][path].is_array(), "{path}: {errors}");
        }
        for path in absent {
            assert!(errors["errors"].get(path).is_none(), "{path}: {errors}");
        }
    }

    let form = client
        .post(format!("{base}/reviews"))
        .header("accept", "application/json")
        .form(&[
            ("lines[7][stage]", "pending"),
            ("lines[7][quantity]", "wrong"),
            ("lines[3][stage]", " APPROVED "),
            ("lines[3][quantity]", "1"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(form.status(), 422);
    let errors = form.json::<Value>().await.unwrap();
    assert!(errors["errors"]["lines.7.quantity"].is_array(), "{errors}");
    assert!(errors["errors"]["lines.3.rationale"].is_array(), "{errors}");

    let form_defaults = client
        .post(format!("{base}/reviews"))
        .header("accept", "application/json")
        .form(&[
            ("lines[7][stage]", "pending"),
            ("lines[7][quantity]", "wrong"),
            ("lines[3][quantity]", "1"),
            ("lines[3][publication]", "prepared"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(form_defaults.status(), 422);
    let errors = form_defaults.json::<Value>().await.unwrap();
    assert!(errors["errors"]["lines.7.quantity"].is_array(), "{errors}");
    assert!(
        errors["errors"]["lines.3.publication"].is_array(),
        "{errors}"
    );
    assert!(
        errors["errors"].get("lines.3.rationale").is_none(),
        "{errors}"
    );

    for route in ["reordered-reviews", "sorted-reviews"] {
        let response = post(
            route,
            json!([
                { "stage": "pending", "quantity": 1 },
                { "stage": " APPROVED ", "quantity": "wrong" },
            ]),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), 422);
        let errors = response.json::<Value>().await.unwrap();
        assert!(
            errors["errors"]["lines.1.quantity"].is_array(),
            "{route}: {errors}"
        );
        assert!(
            errors["errors"].get("lines.0.rationale").is_none(),
            "{route}: {errors}"
        );
    }

    let valid = post(
        "reviews",
        json!([
            { "quantity": 1 },
            { "stage": "pending", "quantity": 2 },
        ]),
    )
    .await
    .unwrap();
    assert_eq!(valid.status(), 200);
    assert_eq!(valid.text().await.unwrap(), "2");

    let query = client
        .get(format!(
            "{base}/query-reviews?quantity=wrong&publication=prepared"
        ))
        .header("accept", "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(query.status(), 400);
    let errors = query.json::<Value>().await.unwrap();
    assert!(errors["errors"]["quantity"].is_array(), "{errors}");
    assert!(errors["errors"]["publication"].is_array(), "{errors}");

    let expanded = "2001:0DB8:0:0:0:0:0:1";
    let invalid = "2001:0DB8:0:0:0:0:0:2";
    let expected = [
        format!("lines.{expanded}.rationale"),
        format!("lines.{invalid}.quantity"),
    ];
    let ignored = format!("lines.{invalid}.zero_note");
    let mapped_json = post(
        "mapped-reviews",
        json!({
            expanded: { "stage": " APPROVED ", "quantity": 1 },
            invalid: { "stage": "pending", "quantity": "wrong", "zero_note": "kept" }
        }),
    );
    let fields = [
        (format!("lines[{expanded}][stage]"), " APPROVED "),
        (format!("lines[{expanded}][quantity]"), "1"),
        (format!("lines[{invalid}][stage]"), "pending"),
        (format!("lines[{invalid}][quantity]"), "wrong"),
        (format!("lines[{invalid}][zero_note]"), "kept"),
    ];
    let mapped_form = client
        .post(format!("{base}/mapped-reviews"))
        .header("accept", "application/json")
        .form(&fields)
        .send();
    let mapped_query = client
        .get(format!("{base}/mapped-reviews"))
        .header("accept", "application/json")
        .query(&fields)
        .send();
    for (response, status) in [
        (mapped_json.await.unwrap(), 422),
        (mapped_form.await.unwrap(), 422),
        (mapped_query.await.unwrap(), 400),
    ] {
        assert_eq!(response.status(), status);
        let errors = response.json::<Value>().await.unwrap();
        for key in &expected {
            assert!(errors["errors"][key].is_array(), "{errors}");
        }
        assert!(errors["errors"].get(&ignored).is_none(), "{errors}");
        assert_eq!(errors["errors"].as_object().unwrap().len(), 2, "{errors}");
    }

    let collision = post(
        "mapped-reviews",
        json!({
            expanded: { "stage": "pending", "quantity": 1 },
            "2001:db8::1": { "stage": "pending", "quantity": 2 }
        }),
    )
    .await
    .unwrap();
    assert_eq!(collision.status(), 422);
    let errors = collision.json::<Value>().await.unwrap();
    assert!(errors["errors"]["lines"].is_array(), "{errors}");
    server.abort();
}

#[tokio::test]
async fn declared_conditions_check_aliased_siblings_on_real_http() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/shipments", store);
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

#[openrust::input]
struct Measurement {
    #[serde(alias = "reading", rename = "temp.value")]
    temperature: Option<f32>,
}

#[openrust::input]
#[validate(anyone)]
struct DecodedConditions {
    measurement: Option<Box<Measurement>>,
    #[validate(required_if(measurement.temperature, 0.3))]
    temperature_note: Option<String>,
    observed: openrust::time::Timestamp,
    #[validate(required_if(observed, "2025-01-01T07:00:00-05:00"))]
    timestamp_note: Option<String>,
    calendar: openrust::time::civil::Date,
    #[validate(required_if(calendar, "2025-01-01"))]
    date_note: Option<String>,
    local: openrust::time::civil::DateTime,
    #[validate(required_if(local, "2025-01-01 12:00:00.000"))]
    datetime_note: Option<String>,
    clock: openrust::time::civil::Time,
    #[validate(required_if(clock, "12:00:00.000"))]
    time_note: Option<String>,
    #[validate(required_if("clock", "12:00:00.000"))]
    raw_time_note: Option<String>,
    zone: openrust::time::ZonedDateTime,
    #[validate(required_if(zone, "2025-01-01T07:00:00-05:00[America/New_York]"))]
    zone_note: Option<String>,
    text: Option<String>,
    #[validate(required_if(text, "0.3"))]
    exact_text: Option<String>,
}

#[openrust::input]
#[validate(anyone)]
struct IntegerConditions {
    #[serde(alias = "wire")]
    number: u64,
    #[validate(required_if(number, 18446744073709551615_u64))]
    note: Option<String>,
}

async fn integers(Valid(_): Valid<IntegerConditions>) -> &'static str {
    "accepted"
}

#[openrust::input]
#[validate(anyone)]
struct SignedConditions {
    #[serde(alias = "wire")]
    number: i64,
    #[validate(required_if(number, -9223372036854775808_i64))]
    minimum_note: Option<String>,
    #[validate(required_if(number, 9223372036854775807_i64))]
    maximum_note: Option<String>,
}

async fn signed_integers(Valid(_): Valid<SignedConditions>) -> &'static str {
    "accepted"
}

#[openrust::input]
#[validate(anyone)]
struct FloatConditions {
    #[serde(alias = "wire")]
    number: f32,
    #[serde(alias = "wide")]
    precise: f64,
}

#[openrust::input]
#[validate(anyone)]
struct FloatBatch {
    #[serde(alias = "rows")]
    readings: Vec<FloatConditions>,
}

async fn validated_batch(Valid(batch): Valid<FloatBatch>) -> String {
    batch.readings.len().to_string()
}

async fn json_batch(Json(batch): Json<FloatBatch>) -> String {
    batch.readings.len().to_string()
}

async fn floats(Valid(values): Valid<FloatConditions>) -> &'static str {
    if values.number.is_finite() && values.precise.is_finite() {
        "accepted"
    } else {
        "non-finite"
    }
}

async fn decoded(Valid(_): Valid<DecodedConditions>) -> &'static str {
    "decoded"
}

#[openrust::input]
struct GaugeFilter {
    #[serde(alias = "c")]
    code: u32,
}

#[openrust::input]
#[validate(anyone)]
struct AggregateConditions {
    readings: Vec<f32>,
    #[validate(required_if(readings, [0.3, 0.2]))]
    reading_note: Option<String>,
    flags: Option<Vec<bool>>,
    #[validate(required_if(flags, [1, 0]))]
    flags_note: Option<String>,
    tags: std::collections::HashSet<String>,
    #[validate(prohibited_if(tags, ["a", "b"]))]
    blocked: Option<String>,
    groups: std::collections::BTreeSet<u32>,
    #[validate(required_if(groups, ["03", "02", "03"]))]
    group_note: Option<String>,
    #[validate(required_if("groups", ["03", "02", "03"]))]
    raw_group_note: Option<String>,
    windows: std::collections::BTreeMap<String, Vec<openrust::time::Timestamp>>,
    #[validate(required_if(windows, json!({"opening":["2025-01-01T07:00:00-05:00"]})))]
    schedule_note: Option<String>,
    filter: GaugeFilter,
    #[validate(required_if(filter, json!({"code": 7})))]
    filter_note: Option<String>,
}

async fn aggregates(Valid(_): Valid<AggregateConditions>) -> &'static str {
    "aggregate conditions passed"
}

#[openrust::input]
struct Calibration {
    #[serde(alias = "reading", rename = "rms.value")]
    rms: f32,
    #[serde(deserialize_with = "decode_levels")]
    levels: Vec<u32>,
    observed: openrust::time::Timestamp,
    label: Option<String>,
    #[serde(default = "default_revision")]
    revision: u32,
}

fn default_revision() -> u32 {
    4
}

fn default_stage() -> String {
    "open".to_owned()
}

fn decode_levels<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<u32>, D::Error> {
    let text = <String as serde::Deserialize>::deserialize(input)?;
    text.split(',')
        .map(|value| u32::from_str_radix(value, 16).map_err(serde::de::Error::custom))
        .collect()
}

fn calibration_condition() -> Value {
    json!([{
        "rms.value": 0.3,
        "levels": ["10", "11"],
        "observed": "2025-01-01T07:00:00-05:00",
        "revision": 4,
        "metadata": "ignored by the typed comparison"
    }])
}

#[openrust::input]
#[validate(anyone)]
struct TypedObjectConditions {
    profiles: Vec<Calibration>,
    #[serde(default = "default_stage")]
    stage: String,
    #[validate(required_if(profiles, calibration_condition()))]
    note: Option<String>,
    #[validate(required_if("profiles", calibration_condition()))]
    raw_note: Option<String>,
    #[validate(required_unless(stage, "open"))]
    closed_reason: Option<String>,
    #[validate(required_if(stage, "open"))]
    submitted_stage_reason: Option<String>,
}

async fn objects(Valid(_): Valid<TypedObjectConditions>) -> &'static str {
    "object conditions passed"
}

async fn programmatic(mut request: Request) -> Result<&'static str, HttpError> {
    use openrust::validation::{Rule, Rules};

    let input = request
        .input(None)
        .await?
        .ok_or(HttpError::InvalidRequest)?;
    let input = input.as_object().ok_or(HttpError::InvalidRequest)?;
    Rules::new()
        .field("address", [Rule::required_if_value("mode", "ship")])
        .field("carrier", [Rule::required_unless_value("mode", "pickup")])
        .field("label", [Rule::prohibited_if_value("enabled", true)])
        .field("notes", [Rule::prohibited_unless_value("mode", "pickup")])
        .field("agreed", [Rule::accepted_if_value("mode", "ship")])
        .field("declined", [Rule::declined_if_value("mode", "ship")])
        .field(
            "confirmation",
            [Rule::present_if_value("package", ["a", "b"])],
        )
        .field("insurance", [Rule::present_unless_value("mode", "pickup")])
        .field(
            "handoff",
            [Rule::missing_if_value(
                "meta",
                json!({"revision": 1, "flags":["same"]}),
            )],
        )
        .field("allergens", [Rule::missing_unless_value("mode", "pickup")])
        .field(
            "null_reason",
            [Rule::required_if_value("optional", None::<u32>)],
        )
        .field(
            "legacy_absence",
            [Rule::missing_if_value("not_submitted", ())],
        )
        .field(
            "items.*.reason",
            [Rule::required_if_value("quantity", 5_u32)],
        )
        .validate(input)
        .await?;
    Ok("accepted")
}

#[tokio::test]
async fn programmatic_decoded_and_aggregate_conditions_run_on_real_http() {
    use openrust::validation::RuleValue;

    let app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/programmatic-conditions", programmatic);
            router.post("/decoded-conditions", decoded);
            router.post("/integer-conditions", integers);
            router.post("/signed-conditions", signed_integers);
            router.post("/float-conditions", floats);
            router.post("/float-batch", validated_batch);
            router.post("/float-json", json_batch);
            router.post("/aggregate-conditions", aggregates);
            router.post("/object-conditions", objects);
            Ok(())
        }))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/api/programmatic-conditions",
        listener.local_addr().unwrap()
    );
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

    let response = post()
        .json(&json!({
            "mode":"ship","enabled":"on","label":"invalid","notes":"invalid","agreed":"no",
            "declined":"yes","package":["a","b"],"meta":{"revision":1.0,"flags":["same"]},
            "handoff":"invalid","allergens":null,"optional":null,"legacy_absence":null,
            "items":[{"quantity":"05.0"},{"quantity":"4"}]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    let errors = body["errors"].as_object().unwrap();
    assert_eq!(errors.len(), 13, "{errors:?}");
    for key in [
        "address",
        "carrier",
        "label",
        "notes",
        "agreed",
        "declined",
        "confirmation",
        "insurance",
        "handoff",
        "allergens",
        "null_reason",
        "legacy_absence",
        "items.0.reason",
    ] {
        assert!(errors.contains_key(key), "{key}: {errors:?}");
    }

    let response = post()
        .json(&json!({
            "mode":"pickup","label":"allowed","package":["b","a"],
            "meta":{"revision":"1","flags":["same"]},"handoff":"allowed",
            "items":[{"quantity":5,"reason":"supplied"},{"quantity":"4"}]
        }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body, "accepted");

    let response = post()
        .form(&[
            ("mode", "pickup"),
            ("enabled", "yes"),
            ("label", "excluded"),
            ("items[0][quantity]", "005.0"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        ["items.0.reason", "label"].into_iter().collect()
    );
    let integer_url = url.replace("/programmatic-conditions", "/integer-conditions");
    let float_url = url.replace("/programmatic-conditions", "/float-conditions");
    for route in ["/float-batch", "/float-json"] {
        let endpoint = url.replace("/programmatic-conditions", route);
        let post_batch = |payload| {
            client
                .post(&endpoint)
                .header("accept", "application/json")
                .header("content-type", "application/json")
                .body(payload)
        };
        let valid = post_batch(r#"{"rows":[{"wire":1,"wide":1e308}]}"#)
            .send()
            .await
            .unwrap();
        assert_eq!(valid.status(), 200);
        assert_eq!(valid.text().await.unwrap(), "1");
        let invalid = post_batch(r#"{"rows":[{"wire":1e39,"wide":1e309},{"wire":2,"wide":3},{"wire":false,"wide":-1e400}]}"#)
            .send().await.unwrap();
        let status = invalid.status();
        let body = invalid.text().await.unwrap();
        assert_eq!(status, 422, "{route}: {body}");
        let result: Value = serde_json::from_str(&body).unwrap();
        let errors = result["errors"].as_object().unwrap();
        assert_eq!(errors.len(), 4, "{route}: {body}");
        for field in ["rows.0.wire", "rows.0.wide", "rows.2.wire", "rows.2.wide"] {
            assert!(errors[field].is_array(), "{route}: {body}");
        }
    }
    for (number, precise, error) in [
        ("3.4e38", "1.79e308", None),
        ("1e39", "1", Some("wire")),
        ("-1e39", "1", Some("wire")),
        ("1", "1e309", Some("wide")),
        ("1", "-1e309", Some("wide")),
        ("NaN", "1", Some("wire")),
        ("1", "inf", Some("wide")),
    ] {
        for json in [false, true] {
            if json && (number == "NaN" || precise == "inf") {
                continue;
            }
            let request = client.post(&float_url).header("accept", "application/json");
            let request = if json {
                request
                    .header("content-type", "application/json")
                    .body(format!(r#"{{"wire":{number},"wide":{precise}}}"#))
            } else {
                request.form(&[("wire", number), ("wide", precise)])
            };
            let response = request.send().await.unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            if let Some(key) = error {
                assert_eq!(status, 422, "{json} {number} {precise}: {body}");
                let result: Value = serde_json::from_str(&body).unwrap();
                let errors = result["errors"].as_object().unwrap();
                assert_eq!(errors.len(), 1, "{body}");
                assert!(errors.contains_key(key), "{body}");
            } else {
                assert_eq!(status, 200, "{body}");
                assert_eq!(body, "accepted");
            }
        }
    }
    let signed_url = url.replace("/programmatic-conditions", "/signed-conditions");
    for (endpoint, number, error) in [
        (&integer_url, "18446744073709551614", None),
        (&integer_url, "18446744073709551615", Some("note")),
        (&integer_url, "18446744073709551616", Some("wire")),
        (&integer_url, "-1", Some("wire")),
        (&signed_url, "-9223372036854775809", Some("wire")),
        (&signed_url, "-9223372036854775808", Some("minimum_note")),
        (&signed_url, "-9223372036854775807", None),
        (&signed_url, "9223372036854775806", None),
        (&signed_url, "9223372036854775807", Some("maximum_note")),
        (&signed_url, "9223372036854775808", Some("wire")),
    ] {
        for json in [true, false] {
            let request = client.post(endpoint).header("accept", "application/json");
            let request = if json {
                request
                    .header("content-type", "application/json")
                    .body(format!(r#"{{"wire":{number}}}"#))
            } else {
                request.form(&[("wire", number)])
            };
            let response = request.send().await.unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            if let Some(key) = error {
                assert_eq!(status, 422, "{json} {number}: {body}");
                let result: Value = serde_json::from_str(&body).unwrap();
                let errors = result["errors"].as_object().unwrap();
                assert_eq!(errors.len(), 1, "{json} {number}: {body}");
                assert!(errors.contains_key(key), "{json} {number}: {body}");
            } else {
                assert_eq!(status, 200, "{json} {number}: {body}");
                assert_eq!(body, "accepted");
            }
        }
    }
    let decoded_url = url.replace("/programmatic-conditions", "/decoded-conditions");
    let post_decoded = || {
        client
            .post(&decoded_url)
            .header("accept", "application/json")
    };
    let mut input = json!({
        "measurement":{"reading":0.3000000005}, "observed":"2025-01-01T12:00:00Z",
        "calendar":"2025-01-01","local":"2025-01-01T12:00:00","clock":"12:00:00",
        "zone":"2025-01-01T12:00:00Z[UTC]", "text":"0.3000000005",
    });
    let response = post_decoded().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        [
            "temperature_note",
            "timestamp_note",
            "date_note",
            "datetime_note",
            "time_note",
            "zone_note"
        ]
        .into_iter()
        .collect(),
    );
    for name in [
        "temperature_note",
        "timestamp_note",
        "date_note",
        "datetime_note",
        "time_note",
        "zone_note",
    ] {
        input[name] = json!("supplied");
    }
    let response = post_decoded().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    let response = post_decoded()
        .form(&[
            ("measurement[reading]", "0.30"),
            ("observed", "2025-01-02T12:00:00Z"),
            ("calendar", "2025-01-02"),
            ("local", "2025-01-01T13:00:00"),
            ("clock", "12:01:00"),
            ("zone", "2025-01-01T13:00:00Z[UTC]"),
            ("text", "0.30"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["temperature_note"],
    );
    let response = post_decoded()
        .form(&[
            ("measurement[reading]", "invalid"),
            ("observed", "invalid"),
            ("calendar", "2025-01-02"),
            ("local", "2025-01-01T13:00:00"),
            ("clock", "12:01:00"),
            ("zone", "2025-01-01T13:00:00Z[UTC]"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    let errors = body["errors"].as_object().unwrap();
    assert!(errors.contains_key("observed"), "{errors:?}");
    assert!(!errors.contains_key("temperature_note"), "{errors:?}");
    assert!(!errors.contains_key("timestamp_note"), "{errors:?}");
    let aggregate_url = url.replace("/programmatic-conditions", "/aggregate-conditions");
    let post_aggregate = || {
        client
            .post(&aggregate_url)
            .header("accept", "application/json")
    };
    let response = post_aggregate()
        .json(&json!({
            "readings":[0.3000000005, 0.2],"flags":[true,false],"tags":["b","a","a"], "blocked":"unavailable",
            "groups":[2,3],"windows":{"opening":["2025-01-01T12:00:00Z"]},"filter":{"c":7},
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        [
            "blocked",
            "filter_note",
            "flags_note",
            "group_note",
            "reading_note",
            "schedule_note"
        ]
        .into_iter()
        .collect(),
    );
    let response = post_aggregate()
        .json(&json!({
            "readings":[0.2,0.3000000005],"flags":[false,true],"tags":["a","c"],"blocked":"allowed",
            "groups":[3],"windows":{"closing":["2025-01-01T12:00:00Z"]},"filter":{"c":8},
        }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    assert_eq!(status, 200, "{}", response.text().await.unwrap());
    let response = post_aggregate()
        .form(&[
            ("readings[0]", "0.3000000005"),
            ("readings[1]", "0.2"),
            ("flags[0]", "yes"),
            ("flags[1]", "no"),
            ("tags[0]", "b"),
            ("tags[1]", "a"),
            ("tags[2]", "a"),
            ("groups[0]", "2"),
            ("groups[1]", "3"),
            ("windows[opening][0]", "2025-01-01T12:00:00Z"),
            ("filter[c]", "7"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        body["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        [
            "filter_note",
            "flags_note",
            "group_note",
            "reading_note",
            "schedule_note"
        ]
        .into_iter()
        .collect(),
    );
    assert!(RuleValue::try_from(i128::from(i64::MAX)).is_ok());
    assert!(RuleValue::try_from(i128::MIN).is_err());
    assert!(RuleValue::try_from(u128::MAX).is_err());

    let object_url = url.replace("/programmatic-conditions", "/object-conditions");
    let post_object = || {
        client
            .post(&object_url)
            .header("accept", "application/json")
    };
    let mut input = json!({
        "profiles":[{"reading":0.3000000005,"levels":"a,b","observed":"2025-01-01T12:00:00Z"}]
    });
    let response = post_object().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let errors: Value = response.json().await.unwrap();
    assert!(errors["errors"]["note"].is_array(), "{errors}");
    assert!(errors["errors"]["raw_note"].is_null(), "{errors}");
    assert!(errors["errors"]["closed_reason"].is_null(), "{errors}");
    assert!(
        errors["errors"]["submitted_stage_reason"].is_null(),
        "{errors}"
    );

    let response = post_object()
        .form(&[
            ("profiles[0][reading]", "0.3000000005"),
            ("profiles[0][levels]", "a,b"),
            ("profiles[0][observed]", "2025-01-01T12:00:00Z"),
        ])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
    let errors: Value = response.json().await.unwrap();
    assert!(errors["errors"]["note"].is_array(), "{errors}");
    assert!(errors["errors"]["raw_note"].is_null(), "{errors}");

    input["profiles"][0]["label"] = json!("non-null");
    let response = post_object().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    input["profiles"][0]["label"] = Value::Null;
    input["profiles"][0]["levels"] = json!("b,a");
    let response = post_object().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 200, "{}", response.text().await.unwrap());
    input["stage"] = json!("open");
    let response = post_object().json(&input).send().await.unwrap();
    assert_eq!(response.status(), 422);
    let errors: Value = response.json().await.unwrap();
    assert!(
        errors["errors"]["submitted_stage_reason"].is_array(),
        "{errors}"
    );
    assert!(errors["errors"]["closed_reason"].is_null(), "{errors}");
    server.abort();
}
