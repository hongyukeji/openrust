use std::{net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    contracts::{http::Kernel as _, session::Session as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    testing::TestApp,
    validation::InvalidInput,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[openrust::input]
#[validate(anyone, form = "booking")]
struct Booking {
    #[transform(uppercase)]
    #[validate(required)]
    starts_on: String,
}

async fn book(Valid(input): Valid<Booking>) -> Result<Json<Value>, HttpError> {
    if input.starts_on == "TAKEN" {
        let index = 0;
        openrust::validation::invalid!(
            starts_on => ["Room is unavailable.", "Choose another day."],
            "items.0.code" => "Invalid item.",
            format!("members.{index}.id") => "Member cannot book.",
            starts_on => "Try the waitlist.",
        );
    }
    Ok(Json(json!({"start": input.starts_on})))
}

async fn explicit_form(_: Valid<Booking>) -> Result<Json<Value>, HttpError> {
    let error = InvalidInput::new()
        .with("starts_on", "Wrong venue.")
        .for_form("desk");
    Err(error.into())
}

async fn redirect_with_errors(mut request: Request) -> Result<Redirect, HttpError> {
    request.load_input().await?;
    let mut errors = InvalidInput::new();
    errors.add("starts_on", "Pick another day.");
    errors.add("starts_on", "Pick another day.");
    Ok(Redirect::to("/booking/errors")
        .with_input(&request)
        .with_errors(errors))
}

async fn redirect_to_explicit_form(_: Valid<Booking>) -> Redirect {
    let errors = InvalidInput::new()
        .with("starts_on", "Select a venue.")
        .for_form("cart");
    Redirect::to("/booking/errors")
        .with_errors(
            InvalidInput::new()
                .with("name", "Required.")
                .for_form("guest"),
        )
        .with_errors(errors)
}

async fn unscoped() -> Result<Json<Value>, HttpError> {
    invalid!(start => "Outside typed validation.");
}

fn legacy(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::{
        support::facades::Validator,
        validation::{Data, RuleSet},
    };
    Box::pin(async move {
        let data = Data::new(request.input(None).await?.unwrap_or_default())?;
        Validator::make(data, RuleSet::parse([("name", "required")])?)?
            .validate_with_bag("legacy")
            .await?;
        Ok(Response::empty(openrust::http::StatusCode::NO_CONTENT))
    })
}

fn read_errors(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        let session = request.session()?;
        Ok(Json(json!({
            "errors": session.get("errors"),
            "old": session.get("_old_input"),
        })))
    })
}

fn web(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/booking", book);
    router.post("/booking/explicit", explicit_form);
    router.post("/booking/unscoped", unscoped);
    router.post("/booking/legacy", legacy);
    router.post("/booking/redirect", redirect_with_errors);
    router.post("/booking/redirect-explicit", redirect_to_explicit_form);
    router.get("/booking/errors", read_errors);
    Ok(())
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/booking", book);
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost", "key": "a".repeat(32)})),
                ("session".into(), json!({"driver":"array", "cookie":"booking_session", "lottery":[0,100]})),
            ].into())
        })
        .with_route_files(Routing::default().web(web).api(api))
}

async fn send(
    address: SocketAddr,
    method: &str,
    path: &str,
    body: &str,
    headers: &str,
    status: u16,
) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {address}\r\nSec-Fetch-Site: same-origin\r\nReferer: http://{address}/booking/errors\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{path}: {response}");
        response
    }).await.unwrap()
}

fn json_body(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn declared_and_business_errors_share_the_web_session_and_api_pipeline() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (path, body, bag, field, message) in [
        (
            "/booking",
            r#"{"starts_on":"taken"}"#,
            "booking",
            "starts_on",
            Some("Room is unavailable."),
        ),
        (
            "/booking",
            r#"{"starts_on":"taken","_form":"row-7","password":"hidden"}"#,
            "row-7",
            "starts_on",
            Some("Room is unavailable."),
        ),
        (
            "/booking",
            r#"{"_form":"row-8"}"#,
            "row-8",
            "starts_on",
            None,
        ),
        (
            "/booking",
            r#"{"starts_on":"taken","_form":"row-7","_error_bag":"legacy"}"#,
            "legacy",
            "starts_on",
            Some("Room is unavailable."),
        ),
        (
            "/booking/explicit",
            r#"{"starts_on":"today","_form":"row-9"}"#,
            "desk",
            "starts_on",
            Some("Wrong venue."),
        ),
        (
            "/booking/unscoped",
            "{}",
            "default",
            "start",
            Some("Outside typed validation."),
        ),
        (
            "/booking/unscoped",
            r#"{"_form":"loose"}"#,
            "loose",
            "start",
            Some("Outside typed validation."),
        ),
        (
            "/booking/redirect",
            r#"{"starts_on":"today","_form":"row-redirect","password":"hidden"}"#,
            "row-redirect",
            "starts_on",
            Some("Pick another day."),
        ),
        (
            "/booking/redirect-explicit",
            r#"{"starts_on":"today","_form":"row-redirect"}"#,
            "cart",
            "starts_on",
            Some("Select a venue."),
        ),
    ] {
        let seed = send(
            address,
            "POST",
            "/booking/redirect-explicit",
            r#"{"starts_on":"today"}"#,
            "Accept: text/html\r\n",
            302,
        )
        .await;
        let session = seed
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: booking_session="))
            .and_then(|cookie| cookie.split(';').next())
            .unwrap();
        let html = format!("Cookie: booking_session={session}\r\nAccept: text/html\r\n");
        let response = send(address, "POST", path, body, &html, 302).await;
        assert!(
            response.contains("\r\nlocation: /booking/errors"),
            "{response}"
        );
        let cookie = response
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: booking_session="))
            .and_then(|cookie| cookie.split(';').next())
            .unwrap();
        let headers = format!("Cookie: booking_session={cookie}\r\n");
        if path == "/booking/redirect-explicit" {
            let first = send(address, "GET", "/booking/errors", "", &headers, 200).await;
            assert_eq!(
                json_body(&first)["errors"],
                json!({
                    "guest": {"name": ["Required."]},
                    "cart": {"starts_on": ["Select a venue."]}
                })
            );
            let html = format!("{headers}Accept: text/html\r\n");
            send(address, "POST", path, body, &html, 302).await;
            send(address, "POST", "/booking/redirect", body, &html, 302).await;
            let next = send(address, "GET", "/booking/errors", "", &headers, 200).await;
            assert_eq!(
                json_body(&next)["errors"],
                json!({"row-redirect": {"starts_on": ["Pick another day.", "Pick another day."]}})
            );
            continue;
        }
        let response = send(address, "GET", "/booking/errors", "", &headers, 200).await;
        let response = json_body(&response);
        assert_eq!(
            response["errors"].as_object().unwrap().len(),
            1,
            "{response}"
        );
        let messages = response["errors"][bag][field]
            .as_array()
            .unwrap_or_else(|| panic!("{response}"));
        assert!(!messages.is_empty());
        if let Some(message) = message {
            assert_eq!(messages[0], message, "{response}");
        }
        if path == "/booking/redirect" {
            assert_eq!(response["old"]["starts_on"], "today");
            assert!(response["old"].get("password").is_none());
            assert_eq!(
                messages.as_slice(),
                [json!("Pick another day."), json!("Pick another day.")]
            );
        }
        assert!(response["old"]["password"].is_null(), "{response}");
        if path == "/booking" && body.contains("\"taken\"") {
            assert_eq!(response["old"]["starts_on"], "taken");
        }
    }

    let typed = (
        "/booking/explicit",
        r#"{"starts_on":"today","password":"hidden"}"#,
    );
    let traditional = ("/booking/legacy", r#"{"bio":"draft","password":"hidden"}"#);
    for submissions in [[typed, traditional], [traditional, typed]] {
        let mut headers = String::from("Accept: text/html\r\n");
        for (path, input) in submissions {
            let response = send(address, "POST", path, input, &headers, 302).await;
            let cookie = response
                .lines()
                .find_map(|line| line.strip_prefix("set-cookie: booking_session="))
                .and_then(|cookie| cookie.split(';').next())
                .unwrap();
            headers = format!("Accept: text/html\r\nCookie: booking_session={cookie}\r\n");
        }
        let result = json_body(&send(address, "GET", "/booking/errors", "", &headers, 200).await);
        assert_eq!(
            result["errors"]["desk"],
            json!({"starts_on":["Wrong venue."]})
        );
        if submissions[1] == traditional {
            assert_eq!(
                result["errors"]["legacy"]["name"],
                json!(["The name field is required."])
            );
            assert_eq!(result["old"], json!({"bio":"draft"}));
        } else {
            assert!(result["errors"].get("legacy").is_none());
            assert_eq!(result["old"], json!({"starts_on":"today"}));
        }
        let expired = send(address, "GET", "/booking/errors", "", &headers, 200).await;
        assert_eq!(json_body(&expired), json!({"errors":null,"old":null}));
    }

    let response = send(
        address,
        "POST",
        "/api/booking",
        r#"{"starts_on":"taken","_form":"row-7"}"#,
        "Accept: application/json\r\n",
        422,
    )
    .await;
    let response = json_body(&response);
    assert_eq!(
        response["errors"]["starts_on"],
        json!([
            "Room is unavailable.",
            "Choose another day.",
            "Try the waitlist."
        ])
    );
    assert_eq!(response["errors"]["items.0.code"], json!(["Invalid item."]));
    assert_eq!(
        response["errors"]["members.0.id"],
        json!(["Member cannot book."])
    );

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("booking/explicit"), "{routes:?}");
}

#[test]
fn invalid_input_retains_message_order_and_serializes_only_the_fields() {
    let mut errors = InvalidInput::new();
    assert!(errors.is_empty());
    assert_eq!(errors.form(), "default");
    errors.add("title", "Missing.").add("title", "Missing.");
    let errors = errors.with("body", "Too short.").for_form("paper");
    assert!(!errors.is_empty());
    assert_eq!(errors.form(), "paper");
    assert_eq!(errors.errors()["title"], ["Missing.", "Missing."]);
    assert_eq!(errors.to_string(), "Missing. (and 2 more errors)");
    let json = serde_json::to_value(&errors).unwrap();
    assert_eq!(
        json,
        json!({"title":["Missing.","Missing."],"body":["Too short."]})
    );
    let decoded: InvalidInput = serde_json::from_value(json).unwrap();
    assert_eq!(decoded.errors(), errors.errors());
    assert_eq!(decoded.form(), "default");
}
