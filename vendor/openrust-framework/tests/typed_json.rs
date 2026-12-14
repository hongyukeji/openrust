use std::{collections::BTreeMap, net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    numeric::Decimal,
    prelude::*,
    testing::TestApp,
    validation::Validate,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[derive(Deserialize, Serialize, Validate)]
#[serde(deny_unknown_fields)]
struct Post {
    title: String,
}

#[derive(Deserialize, Serialize)]
struct FloatPayload {
    below: f64,
    above: f64,
    exact: u64,
}

async fn numbers(Json(input): Json<FloatPayload>) -> Json<FloatPayload> {
    Json(input)
}

#[derive(Deserialize, Serialize, Validate)]
struct DecimalPayload {
    #[serde(alias = "charge")]
    amount: Decimal,
    label: String,
}

async fn decimal(Json(input): Json<DecimalPayload>) -> Json<DecimalPayload> {
    Json(input)
}

fn direct_decimal(
    request: &mut Request,
) -> HttpFuture<'_, Result<Json<DecimalPayload>, HttpError>> {
    Box::pin(async move { request.json_as().await.map(Json) })
}

fn replaced_decimal(
    request: &mut Request,
) -> HttpFuture<'_, Result<Json<DecimalPayload>, HttpError>> {
    Box::pin(async move {
        request.merge(json!({"charge":"2.30"})).await?;
        request.json_as().await.map(Json)
    })
}

struct Prefix(&'static str);

async fn typed(
    Params(id): Params<u32>,
    prefix: Inject<Prefix>,
    Json(post): Json<Post>,
) -> Json<Value> {
    Json(json!({"id": id, "title": format!("{}{}", prefix.0, post.title)}))
}

async fn typed_batch(Json(posts): Json<Vec<Post>>) -> Json<Vec<Post>> {
    Json(posts)
}

async fn buffered_batch(request: Request) -> Result<Json<Vec<Post>>, HttpError> {
    request.json().map(Json)
}

async fn buffered_scalar(request: Request) -> Result<Json<u32>, HttpError> {
    request.json().map(Json)
}

async fn buffered_decimal(request: Request) -> Result<Json<DecimalPayload>, HttpError> {
    request.json().map(Json)
}

fn decode_mode<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Option<String>, D::Error> {
    let mode = String::deserialize(decoder)?;
    if mode != "allowed" {
        return Err(serde::de::Error::custom("无效模式"));
    }
    Ok(Some(mode))
}

#[openrust::input]
struct Credential {
    #[serde(default, deserialize_with = "decode_mode")]
    mode: Option<String>,
    #[serde(alias = "passcode")]
    secret: openrust::hash::Password,
    #[transform(lowercase)]
    label: String,
    amount: Option<Decimal>,
}

async fn buffered_credentials(request: Request) -> Result<Response, HttpError> {
    let decoded = request.json::<Vec<Option<Box<Credential>>>>();
    let snapshot = format!("{request:?}");
    let (status, label, errors) = match decoded {
        Ok(entries) => {
            let credential = entries.into_iter().next().flatten().unwrap();
            assert!(!credential.secret.as_str().is_empty());
            (StatusCode::OK, Some(credential.label), None)
        }
        Err(HttpError::Validation(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            None,
            Some(error.errors().messages().clone()),
        ),
        Err(error) => return Err(error),
    };
    Response::json(
        status,
        json!({"label": label, "snapshot": snapshot, "errors": errors}),
    )
}

#[openrust::input]
struct CredentialGroup {
    #[serde(alias = "rows")]
    entries: Vec<Credential>,
}

async fn buffered_credential_group(request: Request) -> Result<Response, HttpError> {
    let decoded = request.json::<CredentialGroup>();
    let snapshot = format!("{request:?}");
    match decoded {
        Ok(group) => Response::json(
            StatusCode::OK,
            json!({
                "label": group.entries[0].label,
                "amount": group.entries[0].amount,
                "mode": group.entries[0].mode,
                "snapshot": snapshot,
            }),
        ),
        Err(HttpError::Validation(error)) => Response::json(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"snapshot": snapshot, "errors": error.errors().messages()}),
        ),
        Err(error) => Err(error),
    }
}

async fn buffered_password(request: Request) -> Result<Json<usize>, HttpError> {
    let value = request.json::<openrust::hash::Password>()?;
    Ok(Json(value.as_str().len()))
}

fn decode_detached<'de, D: serde::Deserializer<'de>>(
    decoder: D,
) -> Result<openrust::hash::Password, D::Error> {
    serde_json::from_value(Value::deserialize(decoder)?).map_err(serde::de::Error::custom)
}

#[openrust::input]
struct DetachedCredential {
    #[serde(alias = "wire", deserialize_with = "decode_detached")]
    proof: openrust::hash::Password,
    label: String,
}

async fn detached_credentials(request: Request) -> Result<Response, HttpError> {
    let decoded = request.json::<DetachedCredential>();
    let snapshot = format!("{request:?}");
    match decoded {
        Ok(value) => {
            assert!(!value.proof.as_str().is_empty() && !value.label.is_empty());
            Response::json(StatusCode::OK, json!({"snapshot": snapshot}))
        }
        Err(HttpError::Validation(error)) => Response::json(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"snapshot": snapshot, "errors": error.errors().messages()}),
        ),
        Err(error) => Err(error),
    }
}

fn detached_string<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<String, D::Error> {
    decode_detached(decoder).map(|proof| proof.as_str().to_owned())
}

#[openrust::input]
struct DetachedString {
    #[validate(password)]
    #[serde(alias = "wire", deserialize_with = "detached_string")]
    proof: String,
    label: String,
}

async fn detached_strings(request: Request) -> Result<Response, HttpError> {
    let decoded = request.json::<DetachedString>();
    let status = match decoded {
        Ok(value) => {
            assert_eq!(value.proof, value.label);
            StatusCode::OK
        }
        Err(HttpError::Validation(error)) => {
            assert!(error.errors().messages().contains_key("label"));
            StatusCode::UNPROCESSABLE_ENTITY
        }
        Err(error) => return Err(error),
    };
    Response::json(status, json!({"snapshot": format!("{request:?}")}))
}

fn decode_proof<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<String, D::Error> {
    let proof = openrust::hash::Password::deserialize(decoder)?;
    Ok(proof.as_str().to_owned())
}

#[openrust::input]
struct DynamicCredential {
    #[serde(alias = "wire", deserialize_with = "decode_proof")]
    proof: String,
    amount: Decimal,
    label: String,
}

async fn buffered_dynamic_credentials(request: Request) -> Result<Response, HttpError> {
    let decoded = request.json::<DynamicCredential>();
    let snapshot = format!("{request:?}");
    match decoded {
        Ok(credential) => {
            assert_eq!(credential.proof, credential.label);
            Response::json(
                StatusCode::OK,
                json!({"amount": credential.amount, "snapshot": snapshot}),
            )
        }
        Err(HttpError::Validation(error)) => Response::json(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({"snapshot": snapshot, "errors": error.errors().messages()}),
        ),
        Err(error) => Err(error),
    }
}

fn after_load(request: &mut Request) -> HttpFuture<'_, Result<Json<Vec<Post>>, HttpError>> {
    Box::pin(async move {
        request.load_input().await?;
        request.json().map(Json)
    })
}

fn without_load(request: &mut Request) -> HttpFuture<'_, Result<Json<Vec<Post>>, HttpError>> {
    Box::pin(async move { request.json().map(Json) })
}

fn buffered_after_replace(
    request: &mut Request,
) -> HttpFuture<'_, Result<Json<DecimalPayload>, HttpError>> {
    Box::pin(async move {
        request
            .replace(json!({ "charge": "1", "label": "changed" }))
            .await?;
        request.json().map(Json)
    })
}

async fn scalar(Json(value): Json<Option<String>>) -> Json<Option<String>> {
    Json(value)
}

fn direct(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let typed: u32 = request.json_as().await?;
        assert!(matches!(
            request.json_field(None).await,
            Err(HttpError::InvalidRequest)
        ));
        Ok(Json(json!({ "number": typed })))
    })
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/posts/{id}", typed)?;
    router.post("/batch", typed_batch)?;
    router.post("/buffered-batch", buffered_batch)?;
    router.post("/buffered-scalar", buffered_scalar)?;
    router.post("/buffered-decimal", buffered_decimal)?;
    router.post("/buffered-credentials", buffered_credentials)?;
    router.post("/buffered-credential-group", buffered_credential_group)?;
    router.post("/buffered-password", buffered_password)?;
    router.post("/detached-credentials", detached_credentials)?;
    router.post("/detached-strings", detached_strings)?;
    router.post(
        "/buffered-dynamic-credentials",
        buffered_dynamic_credentials,
    )?;
    router.post("/after-load", after_load)?;
    router.post("/without-load", without_load)?;
    router.post("/buffered-after-replace", buffered_after_replace)?;
    router.post("/scalar", scalar)?;
    router.post("/numbers", numbers)?;
    router.post("/decimals", decimal)?;
    router.post("/direct-decimals", direct_decimal)?;
    router.post("/replaced-decimals", replaced_decimal)?;
    router.post("/direct", direct)?;
    router.get("/broken", || async { Json(BTreeMap::from([((1, 2), 3)])) })?;
    Ok(())
}

fn web(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/web", typed_batch)?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    json!({
                        "env": "testing", "locale": "en", "url": "http://localhost",
                        "key": "a".repeat(32), "request_body_limit": 128
                    }),
                ),
                (
                    "session".into(),
                    json!({
                        "driver": "array", "cookie": "typed_json_session", "lottery": [0, 100]
                    }),
                ),
            ]
            .into())
        })
        .registered(|application| {
            application
                .container()
                .instance(Arc::new(Prefix("Post: ")))?;
            Ok(())
        })
        .with_routing(Routing::default().api(api).web(web))
}

async fn exchange(address: SocketAddr, request: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut socket = TcpStream::connect(address).await.unwrap();
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        response
    })
    .await
    .expect("TCP response")
}

async fn post(address: SocketAddr, path: &str, media: &str, body: &str, status: u16) -> String {
    let accept = if path == "/web" {
        "text/html"
    } else {
        "application/json"
    };
    let wire = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nSec-Fetch-Site: same-origin\r\nAccept: {accept}\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let response = exchange(address, &wire).await;
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{response}"
    );
    response
}

fn json_body(response: &str) -> Value {
    assert!(
        response.contains("\r\ncontent-type: application/json"),
        "{response}"
    );
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn typed_json_uses_the_application_pipeline_and_real_transport() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure(root.path().to_owned()))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let reply = post(
        address,
        "/api/posts/7?title=query",
        "Application/Problem+JSON; charset=utf-8",
        r#"{"title":"  Hello  "}"#,
        200,
    )
    .await;
    assert_eq!(json_body(&reply), json!({"id": 7, "title": "Post: Hello"}));
    let reply = post(
        address,
        "/api/batch",
        "application/json",
        r#"[{"title":"One"},{"title":"Two"}]"#,
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!([{"title": "One"}, {"title": "Two"}])
    );
    for path in ["/api/batch", "/api/buffered-batch"] {
        let reply = post(
            address,
            path,
            "application/json",
            r#"{"10":{"title":"Ten"},"2":{"title":"Two"}}"#,
            200,
        )
        .await;
        assert_eq!(json_body(&reply), json!([{"title":"Two"}, {"title":"Ten"}]));

        let reply = post(
            address,
            path,
            "application/json",
            r#"{"10":{"title":10},"2":{"title":false}}"#,
            422,
        )
        .await;
        let body = json_body(&reply);
        assert!(body["errors"]["2.title"].is_array(), "{body}");
        assert!(body["errors"]["10.title"].is_array(), "{body}");
    }
    let reply = post(
        address,
        "/api/scalar",
        "application/json",
        r#""hello""#,
        200,
    )
    .await;
    assert_eq!(json_body(&reply), json!("hello"));
    let reply = post(address, "/api/scalar", "application/json", "null", 200).await;
    assert_eq!(json_body(&reply), Value::Null);
    let reply = post(
        address,
        "/api/direct?number=99",
        "application/json",
        "17",
        200,
    )
    .await;
    assert_eq!(json_body(&reply), json!({"number": 17}));
    for path in [
        "/api/decimals",
        "/api/direct-decimals",
        "/api/buffered-decimal",
    ] {
        for number in ["9007199254740993.250", "1.25e400"] {
            let payload = format!(r#"{{"charge":{number},"label":"  fee  "}}"#);
            let reply = post(address, path, "application/json", &payload, 200).await;
            let expected = number.parse::<Decimal>().unwrap().to_string();
            assert_eq!(
                json_body(&reply),
                json!({"amount":expected,"label":"fee"}),
                "{path}"
            );
        }
    }
    let reply = post(
        address,
        "/api/buffered-after-replace",
        "application/json",
        r#"{"charge":9007199254740993.250,"label":"  fee  "}"#,
        200,
    )
    .await;
    assert_eq!(
        json_body(&reply),
        json!({"amount":"9007199254740993.250","label":"fee"})
    );
    for path in ["/api/buffered-batch", "/api/after-load"] {
        let reply = post(
            address,
            path,
            "application/json",
            r#"[{"title":"  One  "}]"#,
            200,
        )
        .await;
        assert_eq!(json_body(&reply), json!([{"title": "One"}]));
        let reply = post(
            address,
            path,
            "application/json",
            r#"[{},{"title":false}]"#,
            422,
        )
        .await;
        let errors = &json_body(&reply)["errors"];
        assert!(errors["0.title"].is_array() && errors["1.title"].is_array());
    }
    post(
        address,
        "/api/without-load",
        "application/json",
        r#"[{"title":"One"}]"#,
        500,
    )
    .await;
    let reply = post(
        address,
        "/api/buffered-scalar?number=99",
        "application/json",
        "17",
        200,
    )
    .await;
    assert_eq!(json_body(&reply), json!(17));
    for (payload, status) in [
        (
            r#"[{"passcode":"inbound-secret","passcode_confirmation":"confirm-secret","label":"MiXeD"},null]"#,
            200,
        ),
        (
            r#"[{"passcode":"inbound-secret","passcode_confirmation":"confirm-secret","label":false}]"#,
            422,
        ),
    ] {
        let reply = post(
            address,
            "/api/buffered-credentials",
            "application/json",
            payload,
            status,
        )
        .await;
        let body = json_body(&reply);
        let snapshot = body["snapshot"].as_str().unwrap();
        assert!(!snapshot.contains("inbound-secret") && !snapshot.contains("confirm-secret"));
        assert_eq!(snapshot.matches("[redacted]").count(), 2, "{snapshot}");
        if status == 200 {
            assert_eq!(body["label"], "mixed");
        }
    }
    for (count, label, status) in [
        (36, json!("MiXeD"), 200),
        (37, json!("MiXeD"), 422),
        (37, json!(false), 422),
    ] {
        let password = "é".repeat(count);
        let payload = json!([{"passcode": password, "label": label}]).to_string();
        let reply = post(
            address,
            "/api/buffered-credentials",
            "application/json",
            &payload,
            status,
        )
        .await;
        let body = json_body(&reply);
        assert!(!body["snapshot"].as_str().unwrap().contains(&password));
        if status == 422 {
            assert!(
                body["errors"]["0.passcode"][0]
                    .as_str()
                    .unwrap()
                    .contains("72 bytes")
            );
            assert_eq!(body["errors"]["0.label"].is_array(), label == false);
        }
        let reply = post(
            address,
            "/api/buffered-password",
            "application/json",
            &json!(password).to_string(),
            status,
        )
        .await;
        let body = json_body(&reply);
        if status == 422 {
            assert!(
                body["errors"]["body"][0]
                    .as_str()
                    .unwrap()
                    .contains("72 bytes")
            );
        } else {
            assert_eq!(body, json!(72));
        }
    }
    for (mode, status) in [("allowed", 200), ("broken", 422)] {
        let payload = format!(
            r#"{{"rows":[{{"mode":"{mode}","passcode":"in-secret","passcode_confirmation":"cf-secret","label":"visible"}}]}}"#
        );
        let reply = post(
            address,
            "/api/buffered-credential-group",
            "application/json",
            &payload,
            status,
        )
        .await;
        let body = json_body(&reply);
        let snapshot = body["snapshot"].as_str().unwrap();
        assert_eq!(snapshot.matches("[redacted]").count(), 2, "{snapshot}");
        assert!(!snapshot.contains("-secret") && snapshot.contains("visible"));
        if status == 422 {
            assert!(body["errors"]["rows.0.mode"].is_array(), "{body}");
        } else {
            assert_eq!(body["mode"], mode);
        }
    }
    for (confirmation, preserved) in [
        (json!([{"passcode":"cf-secret","note":"visible"}]), true),
        (json!([{"secret":"cf-secret","note":"visible"}]), true),
        (json!("cf-secret"), false),
    ] {
        let payload = json!({
            "entries":[{"passcode":"in-secret","label":"MiXeD"}],
            "entries_confirmation":confirmation,
        })
        .to_string();
        let reply = post(
            address,
            "/api/buffered-credential-group",
            "application/json",
            &payload,
            200,
        )
        .await;
        let body = json_body(&reply);
        let snapshot = body["snapshot"].as_str().unwrap();
        assert!(!snapshot.contains("in-secret") && !snapshot.contains("cf-secret"));
        assert_eq!(snapshot.contains("visible"), preserved);
        assert_eq!(snapshot.matches("[redacted]").count(), 2, "{snapshot}");
        assert_eq!(body["label"], "mixed");
    }
    let reply = post(
        address,
        "/api/buffered-credential-group",
        "application/json",
        r#"{"entries":[{"passcode":"in-secret","label":false}],"entries_confirmation":[{"secret":"cf-secret","note":"visible"}]}"#,
        422,
    )
    .await;
    let body = json_body(&reply);
    let snapshot = body["snapshot"].as_str().unwrap();
    assert!(!snapshot.contains("-secret") && snapshot.contains("visible"));
    assert_eq!(snapshot.matches("[redacted]").count(), 2, "{snapshot}");
    let reply = post(
        address, "/api/buffered-credential-group", "application/json",
        r#"{"entries":{"10":{"passcode":"b-secret","label":"B"},"2":{"passcode":"a-secret","label":"A","amount":9007199254740993.250}}}"#,
        200,
    ).await;
    let body = json_body(&reply);
    let snapshot = body["snapshot"].as_str().unwrap();
    assert_eq!(snapshot.matches("[redacted]").count(), 2, "{snapshot}");
    assert!(!snapshot.contains("-secret"), "{snapshot}");
    assert_eq!(body["label"], "a");
    assert_eq!(body["amount"], "9007199254740993.250");
    let reply = post(
        address,
        "/api/buffered-dynamic-credentials",
        "application/json",
        r#"{"wire":"mat\u0063h","amount":9007199254740993.250,"label":"match"}"#,
        200,
    )
    .await;
    let body = json_body(&reply);
    assert_eq!(body["amount"], "9007199254740993.250");
    let snapshot = body["snapshot"].as_str().unwrap();
    assert_eq!(snapshot.matches("[redacted]").count(), 1, "{snapshot}");
    assert_eq!(snapshot.matches("\"match\"").count(), 1, "{snapshot}");
    for (label, status) in [(json!("same-value"), 200), (json!(false), 422)] {
        let payload =
            json!({"label": label, "wire": "same-value", "wire_confirmation": "hidden-copy"});
        let reply = post(
            address,
            "/api/detached-strings",
            "application/json",
            &payload.to_string(),
            status,
        )
        .await;
        let body = json_body(&reply);
        let snapshot = body["snapshot"].as_str().unwrap();
        assert_eq!(snapshot.matches("[redacted]").count(), 2);
        assert_eq!(
            snapshot.matches("same-value").count(),
            usize::from(status == 200)
        );
        assert!(!snapshot.contains("hidden-copy"));
    }
    for (count, status) in [(3, 200), (36, 200), (37, 422)] {
        let proof = "é".repeat(count);
        let label = if count == 3 { proof.as_str() } else { "ok" };
        let payload = json!({"wire": proof, "wire_confirmation": "copy", "label": label});
        let reply = post(
            address,
            "/api/detached-credentials",
            "application/json",
            &payload.to_string(),
            status,
        )
        .await;
        let body = json_body(&reply);
        let snapshot = body["snapshot"].as_str().unwrap();
        assert_eq!(snapshot.matches("[redacted]").count(), 2);
        assert_eq!(snapshot.matches(&proof).count(), usize::from(count == 3));
        assert!(!snapshot.contains("copy"));
        if status == 422 {
            assert!(
                body["errors"]["wire"][0]
                    .as_str()
                    .unwrap()
                    .contains("72 bytes")
            );
        }
    }
    let password = "é".repeat(37);
    let reply = post(
        address,
        "/api/buffered-dynamic-credentials",
        "application/json",
        &format!(r#"{{"amount":0,"label":false,"wire":"{password}"}}"#),
        422,
    )
    .await;
    let body = json_body(&reply);
    let snapshot = body["snapshot"].as_str().unwrap();
    assert!(!snapshot.contains(&password));
    assert_eq!(snapshot.matches("[redacted]").count(), 1, "{snapshot}");
    assert!(body["errors"]["label"].is_array());
    assert!(
        body["errors"]["wire"][0]
            .as_str()
            .unwrap()
            .contains("72 bytes")
    );
    post(address, "/api/buffered-batch", "application/json", "", 400).await;
    post(address, "/api/buffered-batch", "application/json", "[", 400).await;
    post(
        address,
        "/api/buffered-batch",
        "multipart/form-data; boundary=x",
        "--x\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nOne\r\n--x--\r\n",
        400,
    )
    .await;
    let replaced = post(
        address,
        "/api/replaced-decimals",
        "application/json",
        r#"{"charge":9007199254740993.250,"label":"fee"}"#,
        200,
    )
    .await;
    assert_eq!(json_body(&replaced)["amount"], "2.30");
    let out_of_range = post(
        address,
        "/api/decimals",
        "application/json",
        r#"{"charge":1e1001,"label":"fee"}"#,
        422,
    )
    .await;
    assert!(json_body(&out_of_range)["errors"]["charge"].is_array());
    let duplicate = post(
        address,
        "/api/posts/7",
        "application/json",
        r#"{"title":1e400,"title":"Kept"}"#,
        200,
    )
    .await;
    assert_eq!(json_body(&duplicate)["title"], "Post: Kept");
    let object = post(
        address,
        "/api/decimals",
        "application/json",
        r#"{"charge":{"\u0024serde_json::private::RawValue":"123"},"label":"fee"}"#,
        422,
    )
    .await;
    assert!(
        json_body(&object)["errors"]["amount"].is_array()
            || json_body(&object)["errors"]["charge"].is_array()
    );
    let values =
        r#"{"below":0.9999999999999999,"above":1.0000000000000002,"exact":18446744073709551615}"#;
    let reply = post(address, "/api/numbers", "application/json", values, 200).await;
    let wire_body = reply.split_once("\r\n\r\n").unwrap().1;
    assert_eq!(wire_body, values);
    let overflow = post(
        address,
        "/api/numbers",
        "application/json",
        r#"{"below":0,"above":1e400,"exact":1}"#,
        422,
    )
    .await;
    assert!(json_body(&overflow)["errors"]["above"].is_array());
    post(
        address,
        "/api/numbers",
        "application/json",
        r#"{"below":0,"above":1e+,"exact":1}"#,
        400,
    )
    .await;
    let replaced = post(
        address,
        "/api/numbers",
        "application/json",
        r#"{"below":0,"above":1e400,"above":2.5,"exact":1}"#,
        200,
    )
    .await;
    assert_eq!(json_body(&replaced)["above"], 2.5);
    post(address, "/api/batch", "application/json", "{not json", 400).await;
    post(address, "/api/scalar", "application/json", "", 400).await;
    post(
        address,
        "/api/batch",
        "application/x-www-form-urlencoded",
        "title=hello",
        415,
    )
    .await;
    post(address, "/api/batch", "text/json", "[]", 415).await;
    post(
        address,
        "/api/batch",
        "application/json",
        &" ".repeat(129),
        413,
    )
    .await;
    let reply = post(
        address,
        "/api/batch",
        "application/json",
        r#"[{"title":"One"},{"title":2}]"#,
        422,
    )
    .await;
    assert!(json_body(&reply)["errors"]["1.title"].is_array(), "{reply}");
    let reply = post(
        address,
        "/api/batch",
        "application/json",
        r#"[{"title":false},{},{"title":[]}]"#,
        422,
    )
    .await;
    let body = json_body(&reply);
    let errors = body["errors"].as_object().unwrap();
    assert_eq!(
        errors.keys().map(String::as_str).collect::<Vec<_>>(),
        ["0.title", "1.title", "2.title"],
        "{reply}"
    );
    let reply = post(address, "/api/posts/7", "application/json", "{}", 422).await;
    assert!(json_body(&reply)["errors"]["title"].is_array(), "{reply}");
    let reply = post(address, "/web", "application/json", "[{}]", 422).await;
    assert!(!reply.contains("\r\nlocation:"), "{reply}");
    let reply = exchange(
        address,
        &format!("GET /api/broken HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"),
    )
    .await;
    assert!(reply.starts_with("HTTP/1.1 500 "), "{reply}");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/posts/{id}"), "{routes:?}");
}

#[tokio::test]
async fn json_is_also_a_native_axum_request_extractor() {
    use axum::extract::FromRequest as _;
    let request = http::Request::post("/")
        .header("content-type", "application/json")
        .body(Body::from(r#"[{"title":"One"}]"#))
        .unwrap();
    let Json(posts) = Json::<Vec<Post>>::from_request(request, &()).await.unwrap();
    assert_eq!(posts[0].title, "One");
    let response = axum::response::IntoResponse::into_response(Json(posts));
    assert_eq!(response.status(), StatusCode::OK);

    let request = http::Request::post("/")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"charge":1.25e400,"label":"fee"}"#))
        .unwrap();
    let Json(exact) = Json::<DecimalPayload>::from_request(request, &())
        .await
        .unwrap();
    assert_eq!(exact.amount, "1.25e400".parse::<Decimal>().unwrap());

    let request = http::Request::post("/")
        .header("content-type", "application/json")
        .body(Body::from(r#"[{},{"title":false}]"#))
        .unwrap();
    let rejection = Json::<Vec<Post>>::from_request(request, &())
        .await
        .err()
        .unwrap();
    assert_eq!(rejection.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(rejection.into_body(), 4096)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body["errors"]["0.title"][0], "The 0.title field is required.",
        "{body}"
    );
    assert!(body["errors"]["1.title"].is_array(), "{body}");

    let request = http::Request::post("/")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"[{"title":false,"admin":true},{"title":"Two","extra":""}]"#,
        ))
        .unwrap();
    let rejection = Json::<Vec<Post>>::from_request(request, &())
        .await
        .err()
        .unwrap();
    assert_eq!(rejection.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(rejection.into_body(), 4096)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["errors"]["0.title"].is_array(), "{body}");
    assert_eq!(
        body["errors"]["0.admin"][0],
        "The 0.admin field is prohibited."
    );
    assert_eq!(
        body["errors"]["1.extra"][0],
        "The 1.extra field is prohibited."
    );
}
