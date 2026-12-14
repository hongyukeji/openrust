use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
    sync::Arc,
    time::Duration,
};

use openrust::{
    contracts::http::Kernel as _,
    database::DatabaseManager,
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
    validation::{Query, Rule, Rules, ValidatesRequest},
};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

fn fallback_country() -> String {
    "gb".into()
}

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone)]
struct Registration {
    #[transform(lowercase)]
    #[validate(required, email, rule(Rule::unique_named("accounts", Some("email"))))]
    email: String,
    #[transform(uppercase)]
    #[serde(default = "fallback_country")]
    country: String,
    #[transform(uppercase)]
    #[serde(default)]
    tags: Vec<String>,
    #[transform(uppercase)]
    #[serde(default)]
    flags: BTreeSet<String>,
    #[transform(lowercase)]
    #[serde(default)]
    aliases: BTreeMap<String, Option<String>>,
}

async fn register(Valid(record): Valid<Registration>) -> Json<Registration> {
    Json(record)
}

fn parse(request: &mut Request) -> HttpFuture<'_, Result<Json<Registration>, HttpError>> {
    Box::pin(async move { Ok(Json(request.parse().await?)) })
}

async fn raw(Json(records): Json<Vec<Registration>>) -> Json<Vec<Registration>> {
    Json(records)
}

#[openrust::input]
#[validate(anyone)]
struct ConfirmedEmail {
    #[serde(default)]
    #[transform(uppercase)]
    #[validate(confirmed)]
    groups: Option<Vec<indexmap::IndexSet<String>>>,
    #[serde(alias = "login")]
    #[transform(lowercase)]
    #[validate(required, email, confirmed)]
    email: String,
    #[serde(default)]
    #[transform(uppercase)]
    #[validate(confirmed)]
    codes: Option<std::collections::HashSet<Code>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, serde::Deserialize, openrust::Newtype)]
#[serde(transparent)]
struct Code(String);

async fn confirm(Valid(input): Valid<ConfirmedEmail>) -> Json<Value> {
    let mut codes = input
        .codes
        .unwrap_or_default()
        .into_iter()
        .map(|code| code.0)
        .collect::<Vec<_>>();
    codes.sort();
    Json(json!({"email": input.email, "codes": codes}))
}

#[tokio::test]
async fn confirmation_of_a_transformed_field_uses_the_same_normalization() {
    let mut app = TestApp::create(build).unwrap();
    for (email, confirm, value, status) in [
        ("email", "email_confirmation", "taylor@Example.TEST", 200),
        ("login", "email_confirmation", "taylor@Example.TEST", 200),
        ("email", "email_confirmation", "someone@Example.TEST", 422),
    ] {
        let mut body = serde_json::Map::new();
        body.insert(email.into(), "Taylor@EXAMPLE.test".into());
        body.insert(confirm.into(), value.into());
        body.insert("codes".into(), json!(["br", "BR", "ö"]));
        body.insert("codes_confirmation".into(), json!(["Ö", "br"]));
        let request = http::Request::post("/api/confirm")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(openrust::http::Body::from(Value::Object(body).to_string()))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        if status == 200 {
            response
                .assert_json_path("email", json!("taylor@example.test"))
                .assert_json_path("codes", json!(["BR", "Ö"]));
        } else {
            assert!(response.json()["errors"]["email"].is_array());
        }
    }
    let request = http::Request::post("/api/confirm")
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(openrust::http::Body::from(
            "email=Taylor%40EXAMPLE.test&email_confirmation=taylor%40Example.TEST&codes%5B%5D=br&codes_confirmation%5B%5D=BR",
        ))
        .unwrap();
    app.call(request)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("codes", json!(["BR"]));
}

#[openrust::input]
#[derive(Serialize)]
#[validate(anyone)]
struct GenericCase<T>
where
    T: openrust::validation::TransformText + Serialize,
{
    #[transform(uppercase)]
    #[validate(required, confirmed)]
    value: T,
    #[serde(default)]
    children: Vec<GenericCase<T>>,
}

#[openrust::query]
#[serde(bound(deserialize = "T: serde::Deserialize<'de>"))]
struct SearchFilters<T>
where
    T: openrust::validation::TransformText + Serialize,
{
    #[transform(lowercase)]
    query: T,
}

async fn generic_case(Valid(input): Valid<GenericCase<String>>) -> Json<Value> {
    Json(json!(input))
}

async fn search_query(Query(input): Query<SearchFilters<String>>) -> Json<Value> {
    Json(json!({"query":input.query}))
}

#[tokio::test]
async fn generic_transform_types_bind_in_real_request_consumers() {
    let mut app = TestApp::create(build).unwrap();
    let submit = http::Request::post("/api/generic-confirm")
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body(openrust::http::Body::from(
            r#"{"value":"Öa","value_confirmation":"öA","children":[{"value":"ßb","value_confirmation":"SSB"}]}"#,
        ))
        .unwrap();
    app.call(submit)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("value", json!("ÖA"))
        .assert_json_path("children.0.value", json!("SSB"));
    app.get("/api/search-query?query=OPEN")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("query", json!("open"));
}

#[openrust::input]
struct DynamicConfirmation<T>
where
    T: openrust::validation::TransformText + Serialize,
{
    #[transform(lowercase)]
    email: T,
    recipients: Vec<Recipient>,
    units: Option<u32>,
}

#[openrust::input]
struct Recipient {
    #[transform(uppercase)]
    code: String,
}

impl ValidatesRequest for DynamicConfirmation<String> {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        assert_eq!(self.email, "hello@example.test");
        Ok(rules
            .field("email", [Rule::confirmed()])
            .field("recipients.*.code", [Rule::confirmed()])
            .field("units", [Rule::confirmed()]))
    }
}

#[openrust::input]
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct ConfirmedMember {
    #[serde(alias = "token")]
    #[transform(uppercase)]
    #[validate(confirmed)]
    code: String,
}

#[openrust::input]
struct ConfirmedMembers {
    #[serde(alias = "rows")]
    members: std::collections::BTreeSet<ConfirmedMember>,
    explicit: Option<bool>,
}

impl ValidatesRequest for ConfirmedMembers {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        if self.explicit == Some(true) {
            Ok(rules.field(
                "members.*.code",
                [Rule::parse("confirmed:members.*.repeat").unwrap()],
            ))
        } else {
            Ok(rules)
        }
    }
}

async fn confirm_members(Valid(input): Valid<ConfirmedMembers>) -> Json<Value> {
    Json(json!(
        input
            .members
            .into_iter()
            .map(|member| member.code)
            .collect::<Vec<_>>()
    ))
}

async fn dynamic_confirmation(Valid(input): Valid<DynamicConfirmation<String>>) -> Json<Value> {
    Json(json!({"email": input.email, "code": input.recipients[0].code, "units": input.units}))
}

#[tokio::test]
async fn dynamic_confirmed_uses_field_transformation_for_nested_values() {
    let mut app = TestApp::create(build).unwrap();
    for (confirmation, status) in [("jö", 200), ("different", 422)] {
        let request = http::Request::post("/api/dynamic-confirm")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(openrust::http::Body::from(
                json!({
                    "email": "Hello@EXAMPLE.test",
                    "email_confirmation": "hello@Example.test",
                    "recipients": [{"code": "Jö", "code_confirmation": confirmation}],
                })
                .to_string(),
            ))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        if status == 200 {
            response.assert_json_path("code", json!("JÖ"));
        } else {
            let errors = response.json();
            assert!(errors["errors"]["recipients.0.code"].is_array());
            assert!(errors["errors"].get("email").is_none());
        }
    }
}

#[openrust::input]
#[validate(anyone)]
struct ConfirmedCount {
    #[validate(confirmed)]
    count: u32,
}

fn parse_reference<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<u32, D::Error> {
    let raw = <String as serde::Deserialize>::deserialize(decoder)?;
    raw.trim_start_matches('#')
        .parse()
        .map_err(serde::de::Error::custom)
}

#[openrust::input]
struct Reference {
    #[serde(alias = "ref", deserialize_with = "parse_reference")]
    number: u32,
    #[transform(uppercase)]
    zone: String,
}

#[openrust::input]
#[validate(anyone)]
struct ConfirmedReference {
    #[validate(confirmed)]
    entry: Reference,
}

async fn confirm_reference(Valid(input): Valid<ConfirmedReference>) -> Json<Value> {
    Json(json!([input.entry.number, input.entry.zone]))
}

async fn confirm_count(Valid(input): Valid<ConfirmedCount>) -> Json<Value> {
    Json(json!({"count": input.count}))
}

#[tokio::test]
async fn confirmed_values_are_decoded_as_the_field_type() {
    let mut app = TestApp::create(build).unwrap();
    for (mime, payload, status) in [
        (
            "application/x-www-form-urlencoded",
            "count=42&count_confirmation=042",
            200,
        ),
        (
            "application/x-www-form-urlencoded",
            "count=42&count_confirmation=43",
            422,
        ),
        (
            "application/x-www-form-urlencoded",
            "count=42&count_confirmation=invalid",
            422,
        ),
        (
            "application/json",
            r#"{"count":42,"count_confirmation":"42"}"#,
            422,
        ),
        (
            "application/json",
            r#"{"count":42,"count_confirmation":42}"#,
            200,
        ),
    ] {
        let request = http::Request::post("/api/confirm-count")
            .header("content-type", mime)
            .header("accept", "application/json")
            .body(openrust::http::Body::from(payload))
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_status(status);
        if status == 200 {
            response.assert_json_path("count", json!(42));
        } else {
            response.assert_json_validation_errors(&["count"]);
        }
    }
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/register", register)?;
    router.post("/preview", parse)?;
    router.post("/batch", raw)?;
    router.post("/confirm", confirm)?;
    router.post("/confirm-count", confirm_count)?;
    router.post("/confirm-reference", confirm_reference)?;
    router.post("/generic-confirm", generic_case)?;
    router.post("/dynamic-confirm", dynamic_confirmation)?;
    router.post("/confirm-members", confirm_members)?;
    router.get("/search-query", search_query)?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|root, _| {
            Ok([
                ("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost"})),
                ("database".into(), json!({
                    "default": "sqlite",
                    "connections": {"sqlite": {"driver": "sqlite", "database": root.join("db.sqlite")}}
                })),
            ].into())
        })
        .with_routing(Routing::default().api(api))
}

async fn post(address: SocketAddr, uri: &str, media: &str, body: &str, status: u16) -> Value {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "POST {uri} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{uri}: {response}");
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }).await.unwrap()
}

#[tokio::test]
async fn field_transforms_run_before_rules_and_decoding_consumers() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("db.sqlite")).unwrap();
    let mut app = build(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE accounts (email TEXT COLLATE BINARY PRIMARY KEY)",
        &[],
    )
    .await
    .unwrap();
    db.statement("INSERT INTO accounts VALUES ('used@example.test')", &[])
        .await
        .unwrap();

    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let media = "application/json";
    let invalid = post(
        address,
        "/api/register",
        media,
        r#"{"email":"Used@EXAMPLE.test"}"#,
        422,
    )
    .await;
    assert!(
        invalid["errors"]["email"].as_array().unwrap()[0]
            .as_str()
            .unwrap()
            .contains("taken")
    );

    let valid = post(address, "/api/register", media,
        r#"{"email":"New@EXAMPLE.test","tags":["Straße","Gold"],"flags":["a","A"],"aliases":{"KeepKey":"HELLO","absent":null}}"#,
        200).await;
    assert_eq!(
        valid,
        json!({
            "email":"new@example.test", "country":"GB", "tags":["STRASSE","GOLD"],
            "flags":["A"], "aliases":{"KeepKey":"hello","absent":null}
        })
    );

    let parsed = post(
        address,
        "/api/preview",
        "application/x-www-form-urlencoded",
        "email=Used%40EXAMPLE.test&country=de",
        200,
    )
    .await;
    assert_eq!(parsed["email"], "used@example.test");
    assert_eq!(parsed["country"], "DE");

    let batch = post(
        address,
        "/api/batch",
        media,
        r#"[{"email":"Used@EXAMPLE.test"},{"email":"Other@EXAMPLE.test"}]"#,
        200,
    )
    .await;
    assert_eq!(batch[0]["email"], "used@example.test");
    assert_eq!(batch[1]["email"], "other@example.test");

    let confirmed = post(
        address,
        "/api/confirm",
        media,
        r#"{"email":"Taylor@EXAMPLE.test","email_confirmation":"taylor@Example.test"}"#,
        200,
    )
    .await;
    assert_eq!(confirmed["email"], "taylor@example.test");
    let rejected = post(
        address,
        "/api/confirm",
        media,
        r#"{"email":"Taylor@EXAMPLE.test","email_confirmation":"other@Example.test"}"#,
        422,
    )
    .await;
    assert!(rejected["errors"]["email"].is_array());

    let generic = post(
        address,
        "/api/generic-confirm",
        media,
        r#"{"value":"Öa","value_confirmation":"öA","children":[{"value":"ßb","value_confirmation":"SSB"}]}"#,
        200,
    )
    .await;
    assert_eq!(
        generic,
        json!({"value": "ÖA", "children": [{"value": "SSB", "children": []}]})
    );
    let query = reqwest::Client::new()
        .get(format!("http://{address}/api/search-query?query=OPEN"))
        .header("accept", "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(query.status(), 200);
    assert_eq!(
        query.json::<Value>().await.unwrap(),
        json!({"query":"open"})
    );

    let accepted = post(address, "/api/confirm-members", "application/json",
        r#"{"rows":[{"token":"ab","code_confirmation":"AB"},{"token":"AB","code_confirmation":"ab"}]}"#, 200).await;
    assert_eq!(accepted, json!(["AB"]));
    let rejected = post(address, "/api/confirm-members", "application/x-www-form-urlencoded",
        "rows[2][token]=ab&rows[2][code_confirmation]=AB&rows[5][token]=AB&rows[5][code_confirmation]=other", 422).await;
    assert_eq!(
        rejected["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["rows.5.token"]
    );
    let accepted = post(address, "/api/confirm-members", "application/json",
        r#"{"explicit":true,"rows":[{"token":"ab","code_confirmation":"AB","repeat":"ab"},{"token":"AB","code_confirmation":"ab","repeat":"AB"}]}"#, 200).await;
    assert_eq!(accepted, json!(["AB"]));
    let rejected = post(address, "/api/confirm-members", "application/x-www-form-urlencoded",
        "explicit=1&rows[2][token]=ab&rows[2][code_confirmation]=AB&rows[2][repeat]=ab&rows[5][token]=AB&rows[5][code_confirmation]=ab&rows[5][repeat]=wrong", 422).await;
    assert_eq!(
        rejected["errors"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["rows.5.token"]
    );
    for (confirmation, status) in [
        (json!([["B", "a", "A"], ["C"]]), 200),
        (json!([["C"], ["B", "A"]]), 422),
        (json!([["a", "x"], ["C"]]), 422),
    ] {
        let body = json!({"email":"user@example.test","email_confirmation":"user@example.test",
            "groups":[["a","b"],["c"]],"groups_confirmation":confirmation});
        let result = post(
            address,
            "/api/confirm",
            "application/json",
            &body.to_string(),
            status,
        )
        .await;
        if status == 422 {
            assert!(result["errors"]["groups"].is_array(), "{result}");
        }
    }
    let accepted = post(address, "/api/confirm-reference", "application/json",
        r##"{"entry":{"ref":"#042","zone":"eu"},"entry_confirmation":{"number":"42","zone":"Eu"}}"##, 200).await;
    assert_eq!(accepted, json!([42, "EU"]));
    for (reference, status) in [("042", 200), ("43", 422), ("bad", 422)] {
        let body = format!(
            "entry[number]=42&entry[zone]=Eu&entry_confirmation[ref]={reference}&entry_confirmation[zone]=eu"
        );
        let result = post(
            address,
            "/api/confirm-reference",
            "application/x-www-form-urlencoded",
            &body,
            status,
        )
        .await;
        if status == 422 {
            assert!(result["errors"]["entry"].is_array(), "{result}");
        } else {
            assert_eq!(result, json!([42, "EU"]));
        }
    }
    let dynamic = post(
        address,
        "/api/dynamic-confirm",
        "application/x-www-form-urlencoded",
        "email=Hello%40EXAMPLE.test&email_confirmation=hello%40Example.test&recipients%5B0%5D%5Bcode%5D=J%C3%B6&recipients%5B0%5D%5Bcode_confirmation%5D=j%C3%B6&units=42&units_confirmation=042",
        200,
    )
    .await;
    assert_eq!(
        dynamic,
        json!({"email":"hello@example.test","code":"JÖ","units":42})
    );

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/register"), "{routes:?}");
}
