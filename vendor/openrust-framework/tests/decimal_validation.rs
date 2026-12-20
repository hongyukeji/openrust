use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
    time::Duration,
};

use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Json, Request},
    numeric::{Decimal, MAX_DECIMAL_DIGITS, MAX_DECIMAL_EXPONENT},
    routing::Router,
    validation::{
        Field, InputNumber, InputValue, Rule, RuleError, Rules, Valid, Validate, ValidationRule,
    },
};
use serde::{Deserialize, Deserializer, de};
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

#[openrust::input]
struct InvoiceLine {
    #[serde(alias = "charge")]
    #[validate(required, decimal(2))]
    amount: Option<Box<Decimal>>,
    approximate: f64,
}

#[openrust::input]
struct Invoice {
    entries: Vec<InvoiceLine>,
    totals: BTreeMap<String, Option<Decimal>>,
}

fn inspect_invoice(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        if request.try_header("x-mutation")? != Some("wide") {
            let raw = request.input("entries.0.charge").await?.unwrap();
            assert!(raw.is_number());
        }
        match request.try_header("x-mutation")? {
            Some("unrelated") => {
                request.merge(json!({"entries.0.note":"new"})).await?;
            }
            Some("amount") => {
                request
                    .merge(json!({"entries.0.charge":9007199254740994.0_f64}))
                    .await?;
            }
            Some("replace") => {
                request
                    .set_json(json!({"entries":[{"charge":2,"approximate":3.0}],"totals":{}}))?;
            }
            _ => {}
        }
        let invoice: Invoice = request.parse().await?;
        Ok(Json(json!({
            "amount": invoice.entries[0].amount,
            "approximate":invoice.entries[0].approximate,
            "totals":invoice.totals,
        })))
    })
}

#[openrust::input]
#[validate(anyone)]
struct WidePrice {
    #[serde(alias = "charge")]
    #[validate(required, min_value(0))]
    amount: Decimal,
    approximate: f64,
}

async fn validate_wide(Valid(input): Valid<WidePrice>) -> Json<Value> {
    Json(json!({"amount": input.amount, "approximate": input.approximate}))
}

fn parse_wide(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let input: WidePrice = request.parse().await?;
        Ok(Json(
            json!({"amount": input.amount, "approximate": input.approximate}),
        ))
    })
}

async fn parse_owned_wide(mut request: Request) -> Result<Json<Value>, HttpError> {
    parse_wide(&mut request).await
}

fn number_details(number: InputNumber) -> Json<Value> {
    Json(json!({
        "text": number.as_str(),
        "i64": number.as_i64(),
        "u64": number.as_u64(),
        "f64": number.as_f64(),
        "encoded": serde_json::to_string(&number).unwrap(),
    }))
}

async fn extract_number(Json(number): Json<InputNumber>) -> Json<Value> {
    number_details(number)
}

async fn buffered_number(mut request: Request) -> Result<Json<Value>, HttpError> {
    request.body_bytes().await?;
    Ok(number_details(request.json::<InputNumber>()?))
}

#[openrust::input]
struct NumberEntry {
    #[serde(alias = "amount.raw")]
    amount: Option<Box<InputNumber>>,
}

struct ExactDocumentTotal;

impl ValidationRule for ExactDocumentTotal {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if field
            .input
            .get(r"totals.USD\.v1")
            .and_then(InputValue::as_exact_number)
            .is_some_and(|number| number.as_str() == "1e400")
        {
            Ok(())
        } else {
            Err(field.reject("The submitted total must keep its numeric spelling."))
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct NumberDocument {
    #[serde(deserialize_with = "deserialize_number_entries")]
    entries: Vec<NumberEntry>,
    #[validate(ExactDocumentTotal)]
    totals: BTreeMap<String, InputNumber>,
    decimal: Decimal,
    label: bool,
}

fn deserialize_number_entries<'de, D: Deserializer<'de>>(
    source: D,
) -> Result<Vec<NumberEntry>, D::Error> {
    Vec::deserialize(source)
}

fn number_document(input: NumberDocument) -> Json<Value> {
    Json(json!({
        "amount": input.entries[0].amount.as_deref().map(InputNumber::as_str),
        "total": input.totals["USD.v1"].as_str(),
        "decimal": input.decimal.to_string(),
        "label": input.label,
    }))
}

async fn parse_number_document(mut request: Request) -> Result<Json<Value>, HttpError> {
    Ok(number_document(request.parse().await?))
}

async fn validate_number_document(Valid(input): Valid<NumberDocument>) -> Json<Value> {
    number_document(input)
}

fn deserialize_reported_total<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<InputNumber, D::Error> {
    let number = InputNumber::deserialize(deserializer)?;
    match number.as_str() {
        "12.000" | "1e400" => Ok(number),
        _ => Err(de::Error::custom(
            "The reported total must keep its submitted spelling.",
        )),
    }
}

#[openrust::input]
#[validate(anyone)]
struct ReportedTotal {
    label: bool,
    #[serde(
        alias = "reported.total",
        deserialize_with = "deserialize_reported_total"
    )]
    total: InputNumber,
}

async fn validate_reported_total(Valid(input): Valid<ReportedTotal>) -> Json<Value> {
    Json(json!({"label": input.label, "total": input.total.as_str()}))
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
    assert_eq!(
        "1.2300"
            .parse::<Decimal>()
            .unwrap()
            .normalized()
            .to_string(),
        "1.23"
    );
    assert_eq!(
        "1.239"
            .parse::<Decimal>()
            .unwrap()
            .with_scale(2)
            .to_string(),
        "1.23"
    );
    assert_eq!("-1.99".parse::<Decimal>().unwrap().to_i64(), Some(-1));
    assert_eq!("1.25".parse::<Decimal>().unwrap().to_f64(), Some(1.25));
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

#[test]
fn decimal_text_keeps_zero_scale_and_bounds_exponent_expansion() {
    for (input, expected) in [
        ("0e-3", "0.000"),
        ("-0.00", "0.00"),
        ("0e500", "0"),
        ("0.0000001000", "0.0000001000"),
        ("-5e-7", "-0.0000005"),
        ("1e20", "100000000000000000000"),
    ] {
        let value: Decimal = input.parse().unwrap();
        assert_eq!(value.to_string(), expected);
        assert_eq!(serde_json::to_value(&value).unwrap(), json!(expected));
        assert_eq!(expected.parse::<Decimal>().unwrap(), value);
    }
    let amount: Decimal = "3.00".parse().unwrap();
    let zero = &amount - &amount;
    assert_eq!(format!("{zero:>6}"), "  0.00");
    assert_eq!(format!("{zero:+}"), "+0.00");
    assert_eq!(format!("{zero:.3}"), "0.000");
    let over_limit: Decimal = format!("1.{}e-1000", "1".repeat(40)).parse().unwrap();
    assert!(over_limit.to_string().contains(['E', 'e']));
    assert_eq!(
        over_limit.to_string().parse::<Decimal>().unwrap(),
        over_limit
    );
    assert_eq!(Decimal::from(0).with_scale(5000).to_string(), "0");
}

#[test]
fn decimal_serde_float_visitors_match_native_conversions() {
    use serde::Deserialize;
    use serde::de::value::{Error, F32Deserializer, F64Deserializer};

    for value in [0.1_f32, -1.25, f32::MIN_POSITIVE, f32::MAX] {
        let decoded = Decimal::deserialize(F32Deserializer::<Error>::new(value)).unwrap();
        assert_eq!(
            decoded.to_string(),
            Decimal::try_from(value).unwrap().to_string()
        );
    }
    for value in [0.1_f64, -1.25, f64::MIN_POSITIVE, f64::MAX] {
        let decoded = Decimal::deserialize(F64Deserializer::<Error>::new(value)).unwrap();
        assert_eq!(
            decoded.to_string(),
            Decimal::try_from(value).unwrap().to_string()
        );
    }
    assert!(Decimal::deserialize(F32Deserializer::<Error>::new(f32::NAN)).is_err());
    assert!(Decimal::deserialize(F64Deserializer::<Error>::new(f64::INFINITY)).is_err());
    let malformed = format!("{}x", "9".repeat(MAX_DECIMAL_DIGITS));
    assert_eq!(
        malformed.parse::<Decimal>().unwrap_err(),
        "x".parse::<Decimal>().unwrap_err()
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
async fn exact_decimal_inputs_reach_real_http_handlers() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().into())
        .with_config(|_, _| {
            Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/price", calculate);
            router.post("/invoice", inspect_invoice);
            router.post("/wide", validate_wide);
            router.post("/wide/parse", parse_wide);
            router.post("/wide/owned", parse_owned_wide);
            router.post("/number", extract_number);
            router.post("/number/buffered", buffered_number);
            router.post("/number/parse", parse_number_document);
            router.post("/number/validate", validate_number_document);
            router
                .post("/number/custom", validate_reported_total)
                .middleware_name("precognitive");
            Ok(())
        }))
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/api", listener.local_addr().unwrap());
    let kernel = Arc::new(kernel);
    let router = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for (amount, expected) in [("0.000", "0.000"), ("1e-8", "0.00000001")] {
        let response = client
            .post(format!("{url}/wide"))
            .header("content-type", "application/json")
            .body(format!(r#"{{"charge":{amount},"approximate":0}}"#))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.json::<Value>().await.unwrap()["amount"], expected);
    }
    let post = || {
        client
            .post(format!("{url}/price"))
            .header("accept", "application/json")
    };
    let post_custom = |body: &'static str| {
        client
            .post(format!("{url}/number/custom"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .body(body)
    };
    for (input, spelling) in [
        (r#"{"label":true,"reported.total":12.000}"#, "12.000"),
        (r#"{"label":true,"reported.total":1e400}"#, "1e400"),
    ] {
        let response = post_custom(input).send().await.unwrap();
        let status = response.status();
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(status, 200, "{body}");
        assert_eq!(body, json!({"label":true,"total":spelling}));
    }
    for input in [
        r#"{"label":"bad","reported.total":12.000}"#,
        r#"{"label":"bad","reported.total":1e400}"#,
    ] {
        let response = post_custom(input).send().await.unwrap();
        let status = response.status();
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(status, 422, "{body}");
        let errors = body["errors"].as_object().unwrap();
        assert_eq!(errors.len(), 1, "{body}");
        assert!(errors.contains_key("label"), "{body}");
    }
    for input in [
        r#"{"reported.total":12.000}"#,
        r#"{"reported.total":1e400}"#,
    ] {
        let response = post_custom(input)
            .header("precognition", "true")
            .header("precognition-validate-only", "total")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 204, "{response:?}");
        assert_eq!(response.headers()["precognition-success"], "true");
    }
    let response = post_custom(r#"{"reported.total":1.0e400}"#)
        .header("precognition", "true")
        .header("precognition-validate-only", "total")
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.json::<Value>().await.unwrap();
    assert_eq!(status, 422, "{body}");
    assert!(body["errors"]["reported.total"].is_array(), "{body}");

    for path in ["number/parse", "number/validate"] {
        let post_document = |body: &'static str| {
            client
                .post(format!("{url}/{path}"))
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(body)
        };
        let response = post_document(
            r#"{"entries":[{"amount.raw":12.000}],"totals":{"USD.v1":1e400},"decimal":2e400,"label":true}"#,
        ).send().await.unwrap();
        let status = response.status();
        let response = response.json::<Value>().await.unwrap();
        assert_eq!(status, 200, "{response}");
        assert_eq!(
            response,
            json!({
                "amount":"12.000","total":"1e400",
                "decimal":"2e400".parse::<Decimal>().unwrap().to_string(),"label":true,
            })
        );

        let response = post_document(
            r#"{"entries":[{"amount.raw":"12.000"}],"totals":{"USD.v1":1e400},"decimal":2,"label":"bad"}"#,
        ).send().await.unwrap();
        let status = response.status();
        let response = response.json::<Value>().await.unwrap();
        assert_eq!(status, 422, "{response}");
        let errors = response["errors"].as_object().unwrap();
        assert!(errors.contains_key("entries.0.amount.raw"), "{response}");
        assert!(errors.contains_key("label"), "{response}");
        assert_eq!(errors.len(), 2, "{response}");

        let response = post_document(
            r#"{"entries":{"10":{"amount.raw":1.0},"2":{"amount.raw":12.000}},"totals":{"USD.v1":1e400},"decimal":2e400,"label":true}"#,
        ).send().await.unwrap();
        let status = response.status();
        let response = response.json::<Value>().await.unwrap();
        assert_eq!(status, 200, "{response}");
        assert_eq!(response["amount"], "12.000");
        assert_eq!(response["total"], "1e400");

        let response = post_document(
            r#"{"label":"bad","entries":{"10":{"amount.raw":1.0},"2":{"amount.raw":12.000}},"totals":{"USD.v1":1e400},"decimal":2e400}"#,
        ).send().await.unwrap();
        let status = response.status();
        let response = response.json::<Value>().await.unwrap();
        assert_eq!(status, 422, "{response}");
        let errors = response["errors"].as_object().unwrap();
        assert!(errors.contains_key("label"), "{response}");
        assert_eq!(errors.len(), 1, "{response}");

        let response = post_document(
            r#"{"entries":{"10":{"amount.raw":"wrong"},"2":{"amount.raw":12.000}},"totals":{"USD.v1":1e400},"decimal":2e400,"label":true}"#,
        ).send().await.unwrap();
        let status = response.status();
        let response = response.json::<Value>().await.unwrap();
        assert_eq!(status, 422, "{response}");
        assert!(
            response["errors"]["entries.10.amount.raw"].is_array(),
            "{response}"
        );
    }

    for request in [
        post().form(&[("price", "9007199254740993.25")]),
        post().json(&json!({"price":"9007199254740993.25"})),
        post()
            .header("content-type", "application/json")
            .body(r#"{"price":9007199254740993.25}"#),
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

    for (fields, expected) in [
        (r#""price":12.50"#, 200),
        (r#""price":12.500"#, 422),
        (r#""price":1.250e1"#, 422),
        (r#""price":12.500,"price":12.50"#, 200),
    ] {
        let response = post()
            .header("content-type", "application/json")
            .body(format!("{{{fields}}}"))
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            expected,
            "{}",
            response.text().await.unwrap()
        );
    }

    let payload = r#"{"entries":[{"charge":9007199254740993.25,"approximate":9007199254740993.25}],"totals":{"USD.v1":0.300,"debt":-4.100}}"#;
    for (operation, amount, approximate) in [
        ("unchanged", "9007199254740993.25", 9007199254740994.0_f64),
        ("unrelated", "9007199254740993.25", 9007199254740994.0_f64),
        ("amount", "9007199254740994.0", 9007199254740994.0_f64),
        ("replace", "2", 3.0),
    ] {
        let response = client
            .post(format!("{url}/invoice"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .header("x-mutation", operation)
            .body(payload)
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body: Value = response.json().await.unwrap();
        assert_eq!(status, 200, "{operation}: {body}");
        assert_eq!(body["amount"], amount, "{body}");
        assert_eq!(body["approximate"], approximate, "{body}");
        if operation != "replace" {
            assert_eq!(body["totals"], json!({"USD.v1":"0.300","debt":"-4.100"}));
        }
    }
    for endpoint in ["wide", "wide/parse", "wide/owned"] {
        for amount in ["1e400", "1.250e-400", "1.25e1000"] {
            let response = client
                .post(format!("{url}/{endpoint}"))
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(format!(r#"{{"charge":{amount},"approximate":1.25}}"#))
                .send()
                .await
                .unwrap();
            let status = response.status();
            let body: Value = response.json().await.unwrap();
            assert_eq!(status, 200, "{endpoint} {amount}: {body}");
            assert_eq!(
                body["amount"],
                amount.parse::<Decimal>().unwrap().to_string()
            );
            assert_eq!(body["approximate"], 1.25);
        }
        for (body, expected) in [
            (r#"{"charge":1e1001,"approximate":1.25}"#, 422),
            (r#"{"charge":1e400,"approximate":1e400}"#, 422),
            (r#"{"charge":01e400,"approximate":1.25}"#, 400),
            (r#"{"charge":1e400,"approximate":1.25} extra"#, 400),
        ] {
            let response = client
                .post(format!("{url}/{endpoint}"))
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            let status = response.status();
            let errors: Value = response.json().await.unwrap();
            assert_eq!(status, expected, "{endpoint} {body}: {errors}");
            if expected == 422 {
                // 合法 JSON 的浮点溢出应定位到字段，精确小数类型仍能接收 1e400。
                let field = if body.contains("1e1001") {
                    "charge"
                } else {
                    "approximate"
                };
                assert_eq!(errors["errors"].as_object().unwrap().len(), 1);
                assert!(errors["errors"][field].is_array(), "{errors}");
            }
        }
        for body in [
            r#"{"charge":1e400,"approximate":1e400,"approximate":1.25}"#,
            r#"{"charge":1e400,"approximate":{"discarded":1e400},"approximate":1.25}"#,
        ] {
            let response = client
                .post(format!("{url}/{endpoint}"))
                .header("content-type", "application/json")
                .header("accept", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            let status = response.status();
            let output: Value = response.json().await.unwrap();
            assert_eq!(status, 200, "{endpoint} {body}: {output}");
            assert_eq!(
                output["amount"],
                "1e400".parse::<Decimal>().unwrap().to_string()
            );
            assert_eq!(output["approximate"], 1.25);
        }
    }
    let response = client
        .post(format!("{url}/invoice"))
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .header("x-mutation", "wide")
        .body(r#"{"entries":[{"charge":1e400,"approximate":1.25}],"totals":{"USD.v1":2.50e410,"debt":4.100}}"#)
        .send().await.unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["amount"],
        "1e400".parse::<Decimal>().unwrap().to_string()
    );
    assert_eq!(body["approximate"], 1.25);
    assert_eq!(
        body["totals"]["USD.v1"],
        "2.50e410".parse::<Decimal>().unwrap().to_string()
    );
    assert_eq!(body["totals"]["debt"], "4.100");

    for endpoint in ["number", "number/buffered"] {
        for (raw, signed, unsigned, finite) in [
            ("12.00", Value::Null, Value::Null, json!(12.0)),
            ("-42", json!(-42), Value::Null, json!(-42.0)),
            (
                "18446744073709551615",
                Value::Null,
                json!(u64::MAX),
                json!(u64::MAX as f64),
            ),
            ("1e400", Value::Null, Value::Null, Value::Null),
        ] {
            let response = client
                .post(format!("{url}/{endpoint}"))
                .header("content-type", "application/json")
                .body(raw)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200, "{endpoint}: {raw}");
            let mut observed = response.json::<Value>().await.unwrap();
            let observed_float = observed.as_object_mut().unwrap().remove("f64").unwrap();
            assert_eq!(observed_float.as_f64(), finite.as_f64());
            assert_eq!(
                observed,
                json!({"text":raw,"i64":signed,"u64":unsigned,"encoded":raw}),
            );
        }
        let response = client
            .post(format!("{url}/{endpoint}"))
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .body(r#""12.00""#)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 422);
    }

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
