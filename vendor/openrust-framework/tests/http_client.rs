use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    extract::State,
    response::IntoResponse,
    routing::{any, get},
};
use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use openrust::http::client::{Error, Factory, Part, Response};
use serde_json::{Value, json};

#[test]
fn outbound_spans_follow_every_transport_attempt() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "client_span_subscriber_fixture"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn client_span_subscriber_fixture() {
    use futures_util::StreamExt as _;
    use std::{collections::BTreeMap, fmt::Debug, sync::Mutex};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    let attempts = Arc::new(AtomicUsize::new(0));
    let router = Router::new()
        .route(
            "/private-path",
            get(|State(attempts): State<Arc<AtomicUsize>>| async move {
                if attempts.fetch_add(1, Ordering::Relaxed) == 0 {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                (StatusCode::FOUND, [(header::LOCATION, "/complete")]).into_response()
            }),
        )
        .route("/complete", any(|| async { StatusCode::NO_CONTENT }))
        .with_state(Arc::clone(&attempts));
    let (origin, server) = serve(router).await;
    let factory = Factory::new().unwrap();
    let response = factory
        .pending_request()
        .with_token("private-token")
        .retry(2, Duration::ZERO)
        .get(&format!("{origin}/private-path?key=private-query"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    let comparable = factory
        .pending_request()
        .send(
            Method::from_bytes(b"PROPFIND").unwrap(),
            &format!("{origin}/complete"),
        )
        .await
        .unwrap();
    assert_eq!(comparable.status(), StatusCode::NO_CONTENT);

    let broken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = broken.local_addr().unwrap();
    let close = tokio::spawn(async move {
        let (socket, _) = broken.accept().await.unwrap();
        drop(socket);
    });
    assert!(matches!(
        factory
            .pending_request()
            .get(&format!("http://{address}/private-failure"))
            .await,
        Err(Error::Connection(_))
    ));
    close.await.unwrap();
    server.abort();
    let _ = server.await;

    factory.stub_url(
        "https://client-span.test/private-fake",
        Response::new(StatusCode::NOT_FOUND, HeaderMap::new(), b"private-body"),
    );
    let fake = factory
        .pending_request()
        .get("https://client-span.test/private-fake")
        .await
        .unwrap();
    assert_eq!(fake.status(), StatusCode::NOT_FOUND);

    let truncated = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = truncated.local_addr().unwrap();
    let close = tokio::spawn(async move {
        let (mut socket, _) = truncated.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(socket.read_u8().await.unwrap());
        }
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nfirst")
            .await
            .unwrap();
    });
    let response = factory
        .pending_request()
        .stream()
        .get(&format!("http://{address}/private-stream"))
        .await
        .unwrap();
    let mut body = response.into_stream().unwrap();
    assert_eq!(body.next().await.unwrap().unwrap(), "first");
    assert!(matches!(body.next().await, Some(Err(Error::Connection(_)))));
    assert!(body.next().await.is_none());
    close.await.unwrap();

    let spans = spans.0.lock().unwrap();
    let client_spans: Vec<_> = spans
        .iter()
        .map(|span| &span.0)
        .filter(|fields| {
            fields
                .get("sentry.op")
                .is_some_and(|value| value == "http.client")
        })
        .collect();
    let expected = [
        ("GET", Some("503"), None, Some("ERROR")),
        ("GET", Some("302"), Some("1"), None),
        ("GET", Some("204"), Some("2"), None),
        ("HTTP", Some("204"), None, None),
        ("GET", None, None, Some("ERROR")),
        ("GET", Some("404"), None, Some("ERROR")),
        ("GET", Some("200"), None, Some("ERROR")),
    ];
    assert_eq!(client_spans.len(), expected.len());
    for (fields, (method, status, resend, error)) in client_spans.into_iter().zip(expected) {
        assert_eq!(fields["sentry.name"], method);
        assert_eq!(
            fields.get("http.response.status_code").map(String::as_str),
            status
        );
        assert_eq!(
            fields.get("http.request.resend_count").map(String::as_str),
            resend
        );
        assert_eq!(fields.get("otel.status_code").map(String::as_str), error);
        assert!(fields.values().all(|value| !value.contains("private-")));
    }
}

#[tokio::test]
async fn sends_real_requests_and_classifies_responses() {
    async fn echo(request: axum::extract::Request) -> impl IntoResponse {
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, 65536).await.unwrap();
        let method = parts.method;
        let uri = parts.uri;
        let headers = parts.headers;
        let value = json!({
            "method": method.as_str(),
            "query": uri.query(),
            "type": headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()),
            "accept": headers.get(header::ACCEPT).and_then(|value| value.to_str().ok()),
            "authorization": headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()),
            "body": String::from_utf8_lossy(&body)
        });
        (
            [(header::CONTENT_TYPE, "application/json")],
            value.to_string(),
        )
    }
    let service = Router::new()
        .route("/api/echo", any(echo))
        .route(
            "/missing",
            get(|| async { (StatusCode::NOT_FOUND, "missing") }),
        )
        .route(
            "/redirect",
            get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/missing")]) }),
        );
    let (origin, task) = serve(service).await;
    let factory = Factory::new().unwrap();
    let response = factory
        .pending_request()
        .base_url(format!("{origin}/api"))
        .accept_json()
        .with_token("example")
        .with_query_parameters([("q".into(), "有 & space".into())])
        .post("/echo?existing=yes", &json!({"name": "Rust"}))
        .await
        .unwrap();
    assert!(response.ok());
    assert_eq!(response.header("content-type").unwrap(), "application/json");
    let body = response.json::<Value>().unwrap();
    assert_eq!(body["query"], "q=%E6%9C%89%20%26%20space");
    assert_eq!(body["method"], "POST");
    assert_eq!(body["accept"], "application/json");
    assert_eq!(body["authorization"], "Bearer example");
    assert_eq!(body["type"], "application/json");
    assert_eq!(
        serde_json::from_str::<Value>(body["body"].as_str().unwrap()).unwrap(),
        json!({"name": "Rust"})
    );

    let url = format!("{origin}/api/echo");
    let form = factory
        .pending_request()
        .as_form()
        .with_basic_auth("foo", "bar")
        .put(&url, &[("title", "a b")])
        .await
        .unwrap()
        .json::<Value>()
        .unwrap();
    assert_eq!(form["body"], "title=a+b");
    assert_eq!(form["authorization"], "Basic Zm9vOmJhcg==");
    assert_eq!(form["query"], Value::Null);

    struct CountedForm(AtomicUsize);
    impl serde::Serialize for CountedForm {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let _ = self.0.fetch_add(1, Ordering::Relaxed);
            [("repeat", json!(false)), ("repeat", json!(2))].serialize(serializer)
        }
    }
    factory.fake(|_| None);
    let data = CountedForm(AtomicUsize::new(0));
    let form: Value = factory
        .pending_request()
        .as_form()
        .post(&url, &data)
        .await
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(data.0.load(Ordering::Relaxed), 1);
    assert_eq!(form["body"], "repeat=false&repeat=2");
    let requests = factory.recorded();
    assert_eq!(
        requests.last().unwrap().0.diagnostic_data(),
        json!({"repeat":2})
    );
    assert_eq!(
        requests.last().unwrap().0.data(),
        Some(json!({"repeat":"2"}))
    );

    let form: Value = factory
        .pending_request()
        .as_form()
        .before_sending(|request| {
            *request.body_mut() = Some("replacement=yes".into());
            Ok(())
        })
        .post(&url, &data)
        .await
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(data.0.load(Ordering::Relaxed), 2);
    assert_eq!(form["body"], "replacement=yes");
    assert_eq!(
        factory.recorded().last().unwrap().0.diagnostic_data(),
        json!({"replacement":"yes"})
    );

    let patched = factory
        .pending_request()
        .before_sending(|request| {
            request
                .headers_mut()
                .insert(header::ACCEPT, HeaderValue::from_static("text/plain"));
            Ok(())
        })
        .after_response(|response| {
            assert!(response.ok());
            Response::from_json(StatusCode::CREATED, &response.json::<Value>()?)
        })
        .get(&url)
        .await
        .unwrap();
    assert!(patched.created());
    assert_eq!(patched.json::<Value>().unwrap()["accept"], "text/plain");
    let raw = factory
        .pending_request()
        .with_body("plain", HeaderValue::from_static("text/plain"))
        .send(Method::PATCH, &url)
        .await
        .unwrap()
        .json::<Value>()
        .unwrap();
    assert_eq!(raw["body"], "plain");
    let multipart = factory
        .pending_request()
        .attach("file", Part::text("body").file_name("note.txt"))
        .send(Method::POST, &url)
        .await
        .unwrap()
        .json::<Value>()
        .unwrap();
    assert!(
        multipart["type"]
            .as_str()
            .unwrap()
            .starts_with("multipart/form-data;")
    );
    assert!(
        multipart["body"]
            .as_str()
            .unwrap()
            .contains("filename=\"note.txt\"")
    );

    let redirect = format!("{origin}/redirect");
    assert!(
        factory
            .pending_request()
            .without_redirecting()
            .get(&redirect)
            .await
            .unwrap()
            .found()
    );
    let error = factory
        .pending_request()
        .without_redirecting()
        .ensure_successful()
        .get(&redirect)
        .await
        .unwrap_err();
    assert!(error.response().unwrap().found());
    assert_eq!(error.response().unwrap().url(), redirect);
    assert!(!error.is_permanent());
    assert!(!error.is_timeout());
    let missing = factory.get(&redirect).await.unwrap();
    assert_eq!(missing.url(), format!("{origin}/missing"));
    let error = missing.clone().ensure_successful().unwrap_err();
    assert!(error.is_permanent());
    assert!(openrust::queue::delivery::refused(&error.into()));
    assert!(missing.not_found());
    assert!(
        matches!(missing.throw(), Err(Error::Status(response)) if response.body().unwrap().as_ref() == b"missing")
    );
    task.abort();
}

#[tokio::test]
async fn retries_status_and_times_out_real_requests() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = Router::new()
        .route(
            "/retry",
            get(|State(calls): State<Arc<AtomicUsize>>| async move {
                if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                }
            }),
        )
        .route("/failed", get(|| async { StatusCode::BAD_GATEWAY }))
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(500)).await;
                "too late"
            }),
        )
        .route("/large", get(|| async { "123456789" }))
        .with_state(calls.clone());
    let (origin, task) = serve(service).await;
    let factory = Factory::new().unwrap();
    assert!(
        factory
            .pending_request()
            .retry(3, Duration::ZERO)
            .get(&format!("{origin}/retry"))
            .await
            .unwrap()
            .ok()
    );
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert!(matches!(
        factory.pending_request().retry(2, Duration::ZERO)
            .get(&format!("{origin}/failed")).await,
        Err(Error::Status(response)) if response.server_error()
    ));
    assert!(
        factory
            .pending_request()
            .retry(2, Duration::ZERO)
            .throw_on_retry_failure(false)
            .get(&format!("{origin}/failed"))
            .await
            .unwrap()
            .server_error()
    );
    assert!(matches!(
        factory
            .pending_request()
            .timeout(Duration::from_millis(25))
            .get(&format!("{origin}/slow"))
            .await,
        Err(Error::Timeout)
    ));
    assert!(matches!(
        factory
            .pending_request()
            .max_response_bytes(8)
            .get(&format!("{origin}/large"))
            .await,
        Err(Error::BodyTooLarge)
    ));
    task.abort();
}

#[tokio::test]
async fn fake_records_retries_and_rejects_stray_requests_per_factory() {
    let left = Factory::new().unwrap();
    let right = Factory::new().unwrap();
    let calls = AtomicUsize::new(0);
    left.fake(move |request| {
        (request.url().host_str() == Some("example.test")).then(|| {
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                Err(Error::connection_failed())
            } else {
                Response::from_json(StatusCode::OK, &json!({"side": "left"}))
            }
        })
    });
    left.prevent_stray_requests(true);
    right.stub_url(
        "example.test/*",
        Response::from_json(StatusCode::OK, &json!({"side": "right"})).unwrap(),
    );
    right.prevent_stray_requests(true);
    let url = "https://example.test/resource";
    let response = left
        .pending_request()
        .retry(2, Duration::ZERO)
        .get(url)
        .await
        .unwrap();
    assert_eq!(response.json::<Value>().unwrap()["side"], "left");
    assert_eq!(
        right.get(url).await.unwrap().json::<Value>().unwrap()["side"],
        "right"
    );
    assert!(matches!(
        left.get("http://127.0.0.1:1/missing").await,
        Err(Error::StrayRequest)
    ));
    let recorded = left.recorded();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].0.url.as_str(), url);
    assert!(recorded[0].1.is_none());
    assert!(recorded[1].1.as_ref().unwrap().ok());
    right.assert_sent_count(1);
    right.assert_sent(|request, response| {
        request.url.as_str() == url && response.is_some_and(Response::ok)
    });
    right.assert_not_sent(|request, _| request.method == Method::POST);
}

async fn serve(router: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (origin, task)
}

#[tokio::test]
async fn batch_dispatches_callbacks_and_preserves_registration_order() {
    use std::{num::NonZeroUsize, sync::Mutex};

    let factory = Factory::new().unwrap();
    factory.stub_url(
        "https://batch.test/ok",
        Response::new(StatusCode::OK, HeaderMap::new(), b"ok"),
    );
    factory.stub_url(
        "https://batch.test/fail",
        Response::new(StatusCode::BAD_GATEWAY, HeaderMap::new(), b"bad"),
    );
    factory.prevent_stray_requests(true);
    let calls = Mutex::new(Vec::new());
    let results = factory
        .batch(|batch| {
            batch
                .concurrency(NonZeroUsize::MIN)
                .r#as("first", |request| request.get("https://batch.test/ok"))
                .r#as("second", |request| request.get("https://batch.test/fail"))
                .r#as("third", |request| request.get("https://batch.test/stray"))
                .before(|counts| {
                    assert_eq!(counts.pending_requests, 3);
                    calls.lock().unwrap().push("before".into());
                })
                .progress(|counts, key, _| {
                    assert_eq!(counts.processed_requests(), 1);
                    calls.lock().unwrap().push(key.to_owned());
                })
                .catch(|counts, key, _| {
                    assert!(counts.has_failures());
                    calls.lock().unwrap().push(key.to_owned());
                })
                .then(|_, _| panic!("a failed batch must skip then"))
                .finally(|counts, results| {
                    assert_eq!(counts.failed_requests, 2);
                    assert_eq!(results.len(), 3);
                    calls.lock().unwrap().push("finally".into());
                });
        })
        .send()
        .await;
    assert_eq!(
        results.keys().map(String::as_str).collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    assert_eq!(
        *calls.lock().unwrap(),
        ["before", "first", "second", "third", "finally"]
    );
}

#[tokio::test]
async fn http_factory_delivers_typed_events_to_its_own_application() {
    use openrust::{
        contracts::{container::Container as _, foundation::Application as _},
        events::Dispatcher,
        foundation::Application,
        http::client::events::{
            ConnectionFailed, ConnectionFailure, RequestSending, ResponseReceived,
        },
    };

    let (base, server) = serve(Router::new().route("/ok", get(|| async { "ok" })).route(
        "/slow",
        get(|| async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            "slow"
        }),
    ))
    .await;
    let mut application = Application::configure_at(std::env::temp_dir()).create();
    application.boot().await.unwrap();
    let container = application.container();
    let events = container.make::<Dispatcher>().unwrap().fake(&[]);
    let factory = container.make::<Factory>().unwrap();
    assert!(
        factory
            .get(&format!("{base}/ok"))
            .await
            .unwrap()
            .successful()
    );
    assert!(matches!(
        factory
            .pending_request()
            .timeout(Duration::from_millis(20))
            .get(&format!("{base}/slow"))
            .await,
        Err(Error::Timeout)
    ));
    let requests = events.dispatched(r"OpenRust\Http\Client\Events\RequestSending");
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0]
            .downcast_ref::<RequestSending>()
            .unwrap()
            .request
            .url
            .path(),
        "/ok"
    );
    let replies = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    assert_eq!(replies.len(), 1);
    assert_eq!(
        replies[0]
            .downcast_ref::<ResponseReceived>()
            .unwrap()
            .response
            .body()
            .unwrap()
            .as_ref(),
        b"ok"
    );
    let failures = events.dispatched(r"OpenRust\Http\Client\Events\ConnectionFailed");
    assert_eq!(failures.len(), 1);
    assert_eq!(
        failures[0]
            .downcast_ref::<ConnectionFailed>()
            .unwrap()
            .exception,
        ConnectionFailure::Timeout
    );
    server.abort();
}

#[test]
fn native_response_views_preserve_the_original_bytes_and_resource_cursor() {
    use std::io::{Seek, Write};

    let mut headers = HeaderMap::new();
    headers.insert("x-opaque", http::HeaderValue::from_bytes(b"\xff").unwrap());
    headers.insert("x-label", http::HeaderValue::from_static("ok"));
    let response = Response::new(StatusCode::OK, headers, b"a\xff");
    assert_eq!(response.header("x-label"), Some("ok"));
    assert_eq!(response.header("x-opaque"), None);
    assert_eq!(
        response.header_value("x-opaque").unwrap().as_bytes(),
        b"\xff"
    );
    let mut resource = response.resource().unwrap();
    resource.write_all(b"b").unwrap();
    assert_eq!(response.text(), "a\u{fffd}");
    assert_eq!(response.bytes().as_ref(), b"a\xff");
    assert_eq!(resource.stream_position().unwrap(), 1);
    assert_eq!(response.body().unwrap().as_ref(), b"b\xff");
}

#[tokio::test]
async fn native_connection_errors_keep_only_the_safe_address_and_timeout_flag() {
    use openrust::{foundation::Application, http::client};
    let (origin, task) = serve(Router::new().route(
        "/slow",
        get(|| async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            "late"
        }),
    ))
    .await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        {
            let _fake = client::fake().with("*", client::failed_connection());
            let error = client::get("https://example.test/path?secret=value#fragment")
                .await
                .unwrap_err();
            let Error::Connection(reason) = error else {
                panic!("缺少连接错误")
            };
            assert_eq!(reason.url(), "https://example.test/path");
            assert!(!reason.is_timeout());
        }
        let error = client::get(format!("{origin}/slow?secret=value"))
            .redact_url()
            .timeout(Duration::from_millis(50))
            .await
            .unwrap_err();
        assert!(error.is_timeout());
        let Error::Connection(reason) = error else {
            panic!("缺少连接超时")
        };
        assert_eq!(reason.url(), origin);
        assert!(reason.is_timeout());
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_status_error_limits_the_preview_and_preserves_the_response() {
    use openrust::{foundation::Application, http::client};
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let prefix = "错".repeat(120);
        let body = format!("{prefix}tail");
        let _fake = client::fake().with("*", client::response().status(503).body(body.clone()));
        let request = client::get("https://example.test/private?token=hidden").ensure_successful();
        let error = request.clone().await.unwrap_err();
        let message = error.to_string();
        assert!(message.contains(&prefix) && message.contains("503"));
        assert!(!message.contains("tail") && !message.contains("hidden"));
        let Error::Status(response) = error else {
            panic!("缺少 HTTP 状态错误")
        };
        assert_eq!(response.body().unwrap().as_ref(), body.as_bytes());
        let error = request.redact_url().redact_payload().await.unwrap_err();
        let message = error.to_string();
        assert!(!message.contains("private") && !message.contains(&prefix));
        assert_eq!(
            error.response().unwrap().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    })
    .await;
}

#[tokio::test]
async fn native_decode_errors_keep_status_and_source_without_exposing_secrets() {
    use openrust::{foundation::Application, http::client};
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let _fake =
            client::fake().with("*", client::response().status(422).body("broken-response"));
        let request = client::get("https://example.test/private?token=hidden");
        let error = request.clone().await.unwrap().json::<u32>().unwrap_err();
        let Error::Decode(decode) = error else {
            panic!("缺少响应解码错误")
        };
        assert_eq!(decode.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            std::error::Error::source(&decode)
                .unwrap()
                .is::<serde_json::Error>()
        );
        let message = decode.to_string();
        assert!(message.contains("broken-response") && message.contains("u32"));
        assert!(!message.contains("hidden"));
        let response = request.redact_url().redact_payload().await.unwrap();
        let error = response.json::<u32>().unwrap_err();
        let message = format!("{error} {error:?}");
        assert!(message.contains("example.test"));
        assert!(!message.contains("private") && !message.contains("broken-response"));
    })
    .await;
}

#[tokio::test]
async fn native_fake_redacts_recordings_without_consuming_a_live_stream() {
    use openrust::{foundation::Application, http::client};
    let (origin, task) = serve(Router::new().route("/live", get(|| async { "live-body" }))).await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let live = format!("{origin}/live");
        let fake = client::fake()
            .prevent_stray_requests()
            .allow_stray_requests([live.clone()])
            .with(
                "example.test/private?key=value",
                |request: &client::Request| {
                    assert!(request.has_header("authorization", "Bearer example"));
                    assert_eq!(request.data()["private"], true);
                    "private-reply"
                },
            );
        let reply = client::post("https://example.test/private?key=value")
            .token("example")
            .json(json!({"private": true}))
            .redact_url()
            .redact_payload()
            .await
            .unwrap();
        assert_eq!(reply.body().unwrap(), "private-reply");
        let stream = client::get(&live).stream().await.unwrap();
        let records = fake.recorded();
        assert_eq!(records.len(), 2);
        let (request, recorded) = &records[0];
        assert_eq!(request.url(), "https://example.test/");
        assert_eq!(recorded.url(), request.url());
        assert!(request.body().is_empty() && recorded.body().unwrap().is_empty());
        assert!(request.header("authorization").is_none());
        assert!(records[1].1.body().unwrap().is_empty());
        let buffered = stream.into_response().await.unwrap();
        assert_eq!(buffered.text(), "live-body");
        assert_eq!(buffered.body().unwrap(), "live-body");
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_fake_restores_outer_sequence_and_records_uploads() {
    use openrust::{foundation::Application, http::client};
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let url = "https://example.test/upload";
        let outer = client::fake()
            .with(
                "example.test/*",
                client::sequence()
                    .push(client::failed_connection())
                    .push(client::response().status(201).json(json!({"id": 1}))),
            )
            .prevent_stray_requests();
        {
            let inner = client::fake().with("*", 204);
            assert_eq!(
                client::get(url).await.unwrap().status(),
                StatusCode::NO_CONTENT
            );
            inner.assert_sent_count(1);
        }
        outer.assert_nothing_sent();
        let response = client::post(url)
            .form([("name", "report")])
            .attach("file", client::Attachment::from_data("abc", "report.txt"))
            .retry(2, Duration::ZERO)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        assert!(
            client::get("https://blocked.test")
                .await
                .unwrap_err()
                .is_stray()
        );
        outer.assert_sent_count(2).assert_sent(|request| {
            request.data()["name"] == "report"
                && request.has_file("file", "report.txt")
                && request.files()[0].contents() == b"abc"
        });
        assert_eq!(outer.recorded().len(), 1);
    })
    .await;
}

#[tokio::test]
async fn native_client_runs_hooks_on_fakes_and_shares_only_client_transports() {
    use openrust::{foundation::Application, http::client::Client, support::facades::App};
    let (origin, task) = serve(Router::new().route("/", get(|| async { "ok" }))).await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let factory = App::make::<Factory>().await.unwrap();
        let url = "https://hooks.test/status";
        let sequence = factory.fake_sequence(url);
        sequence
            .push(Ok(Response::new(
                StatusCode::SERVICE_UNAVAILABLE,
                HeaderMap::new(),
                b"busy",
            )))
            .push(Ok(Response::new(
                StatusCode::OK,
                HeaderMap::new(),
                b"ready",
            )));
        let builds = Arc::new(AtomicUsize::new(0));
        let before = Arc::new(AtomicUsize::new(0));
        let after = Arc::new(AtomicUsize::new(0));
        let built = builds.clone();
        let sent = before.clone();
        let replies = after.clone();
        let client = Client::new()
            .user_agent("hooks-test")
            .configure_transport(move |builder| {
                built.fetch_add(1, Ordering::Relaxed);
                builder
            })
            .before_sending(move |request| {
                assert!(request.header_value("user-agent").is_none());
                sent.fetch_add(1, Ordering::Relaxed);
                request.header("x-hook", "present")
            })
            .after_response(move |_| {
                replies.fetch_add(1, Ordering::Relaxed);
            });
        client.get(url).retry(2, Duration::ZERO).await.unwrap();
        assert_eq!(before.load(Ordering::Relaxed), 1);
        assert_eq!(after.load(Ordering::Relaxed), 2);
        assert_eq!(builds.load(Ordering::Relaxed), 0);
        factory.assert_sent(|request, _| {
            request.headers["user-agent"] == "hooks-test" && request.headers["x-hook"] == "present"
        });
        client.get(&origin).await.unwrap();
        client.clone().get(&origin).await.unwrap();
        assert_eq!(builds.load(Ordering::Relaxed), 1);
        client
            .get(&origin)
            .configure_transport(|builder| builder)
            .await
            .unwrap();
        client.get(&origin).await.unwrap();
        assert_eq!(builds.load(Ordering::Relaxed), 2);
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_transport_configuration_keeps_the_builder_error() {
    use openrust::{foundation::Application, http::client};
    use std::error::Error as _;

    let (origin, task) = serve(Router::new().route("/", get(|| async { "ok" }))).await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let builds = Arc::new(AtomicUsize::new(0));
        let built = builds.clone();
        let invalid = client::Client::new().configure_transport(move |builder| {
            built.fetch_add(1, Ordering::Relaxed);
            builder.no_proxy().user_agent("invalid\nagent")
        });
        {
            let fake = client::fake().with("*", 204);
            assert_eq!(
                invalid.get(&origin).await.unwrap().status(),
                StatusCode::NO_CONTENT
            );
            fake.assert_sent_count(1);
        }
        assert_eq!(builds.load(Ordering::Relaxed), 0);

        let valid = client::Client::new().configure_transport(|builder| builder.no_proxy());
        for request in [
            invalid.get(&origin),
            invalid.clone().get(&origin),
            valid
                .get(&origin)
                .configure_transport(|builder| builder.user_agent("invalid\nagent")),
        ] {
            let Err(Error::Invalid(reason)) = request.await else {
                panic!("未返回传输构建错误")
            };
            assert!(!reason.is_stray());
            assert!(
                reason.source().is_some_and(|cause| {
                    cause
                        .downcast_ref::<reqwest::Error>()
                        .is_some_and(reqwest::Error::is_builder)
                }),
                "{reason:?}"
            );
        }
        assert_eq!(builds.load(Ordering::Relaxed), 1);
        assert_eq!(valid.get(&origin).await.unwrap().text(), "ok");
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_attachment_keeps_the_media_type_error() {
    use openrust::{foundation::Application, http::client};
    use std::error::Error as _;

    let received = Arc::new(AtomicUsize::new(0));
    let (origin, task) = serve(
        Router::new()
            .route(
                "/",
                axum::routing::post(|State(received): State<Arc<AtomicUsize>>| async move {
                    received.fetch_add(1, Ordering::Relaxed);
                    StatusCode::NO_CONTENT
                }),
            )
            .with_state(received.clone()),
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let client = client::Client::new().configure_transport(|builder| builder.no_proxy());
        let result = client
            .post(&origin)
            .attach(
                "report",
                client::Attachment::from_data("data", "report.txt").mime("not-a-media-type"),
            )
            .await;
        let Err(Error::Invalid(reason)) = result else {
            panic!("未返回附件媒体类型错误")
        };
        assert!(
            reason.source().is_some_and(|cause| {
                cause
                    .downcast_ref::<reqwest::Error>()
                    .is_some_and(reqwest::Error::is_builder)
            }),
            "{reason:?}"
        );
        assert!(reason.to_string().contains("媒体类型"), "{reason:?}");
        assert_eq!(received.load(Ordering::Relaxed), 0);
        let response = client
            .post(&origin)
            .attach(
                "report",
                client::Attachment::from_data("data", "report.txt").mime("text/plain"),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(received.load(Ordering::Relaxed), 1);
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_replaced_clients_and_stray_allowlists_are_isolated_between_applications() {
    use openrust::{foundation::Application, http::client};

    let (origin, task) = serve(Router::new().route(
        "/agent",
        get(|headers: HeaderMap| async move { headers["user-agent"].to_str().unwrap().to_owned() }),
    ))
    .await;
    let endpoint = format!("{origin}/agent");
    let make_app = |agent: &'static str| {
        let root = tempfile::tempdir().unwrap();
        let app = Application::configure_at(root.path().to_owned())
            .with_services(move |services| {
                services.instance(client::Client::new().user_agent(agent));
            })
            .create();
        (root, app)
    };
    let (_left_root, mut left) = make_app("left-agent");
    let (_right_root, mut right) = make_app("right-agent");
    left.boot().await.unwrap();
    right.boot().await.unwrap();
    let url = "https://fixture.test/state";
    tokio::join!(
        left.scope(async {
            let fake = client::fake()
                .with("fixture.test/*", 204)
                .prevent_stray_requests()
                .allow_stray_requests([endpoint.clone()]);
            assert_eq!(
                client::get(url).await.unwrap().status(),
                StatusCode::NO_CONTENT
            );
            assert_eq!(
                client::get(&endpoint)
                    .header("user-agent", "request-agent")
                    .await
                    .unwrap()
                    .body()
                    .unwrap(),
                "request-agent"
            );
            assert_eq!(
                client::get(&endpoint).await.unwrap().body().unwrap(),
                "left-agent"
            );
            fake.assert_sent(|request| {
                request.url() == url && request.header("user-agent") == Some("left-agent")
            });
        }),
        right.scope(async {
            let fake = client::fake()
                .with("fixture.test/*", 201)
                .prevent_stray_requests();
            assert_eq!(
                client::get(url).await.unwrap().status(),
                StatusCode::CREATED
            );
            assert!(client::get(&endpoint).await.unwrap_err().is_stray());
            fake.assert_sent(|request| {
                request.url() == url && request.header("user-agent") == Some("right-agent")
            });
        })
    );
    task.abort();
}

#[tokio::test]
async fn native_upload_fakes_read_relative_files_and_provider_redirects_stop_at_the_first_hop() {
    use openrust::{foundation::Application, http::client};
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("q3.pdf"), b"%PDF\0\xff").unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let received = hits.clone();
    let (origin, task) = serve(
        Router::new()
            .route(
                "/upload",
                any(|headers: HeaderMap, body: axum::body::Bytes| async move {
                    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
                    assert_eq!(body.as_ref(), b"%PDF\0\xff");
                    (
                        StatusCode::TEMPORARY_REDIRECT,
                        [(header::LOCATION, "/sink")],
                    )
                }),
            )
            .route(
                "/sink",
                any(move || async move {
                    received.fetch_add(1, Ordering::Relaxed);
                    StatusCode::OK
                }),
            ),
    )
    .await;
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let client = client::Client::for_provider();
        let url = format!("{origin}/upload");
        let raw = || client.post(&url).body_file("q3.pdf", "application/pdf");
        {
            let fake = client::fake();
            client
                .post(&url)
                .attach("report", client::Attachment::from_path("q3.pdf"))
                .form([("quarter", "3")])
                .await
                .unwrap();
            raw().await.unwrap();
            let sent = fake.sent();
            assert_eq!(sent.len(), 2);
            assert!(sent[0].has_file("report", "q3.pdf"));
            assert_eq!(sent[0].files()[0].contents(), b"%PDF\0\xff");
            assert_eq!(sent[0].files()[0].content_type(), "application/pdf");
            assert_eq!(sent[0].data()["quarter"], "3");
            assert_eq!(sent[1].body(), b"%PDF\0\xff");
            assert!(sent[1].has_header("content-type", "application/pdf"));
        }
        let response = raw().await.unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(response.url(), url);
        assert_eq!(hits.load(Ordering::Relaxed), 0);
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_upload_replays_files_and_reuses_the_configured_transport() {
    use openrust::{foundation::Application, http::client};
    let attempts = Arc::new(AtomicUsize::new(0));
    let calls = attempts.clone();
    let (origin, task) = serve(Router::new().route(
        "/",
        any(move |headers: HeaderMap, body: String| {
            let call = calls.fetch_add(1, Ordering::Relaxed);
            async move {
                if headers[http::header::CONTENT_TYPE] == "text/plain"
                    && headers
                        .get(http::header::CONTENT_LENGTH)
                        .and_then(|length| length.to_str().ok()?.parse::<usize>().ok())
                        != Some(body.len())
                {
                    return (StatusCode::LENGTH_REQUIRED, body);
                }
                let status = if call.is_multiple_of(2) {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                };
                (status, body)
            }
        }),
    ))
    .await;
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("report.txt"), b"upload-data").unwrap();
    std::fs::write(root.path().join("empty.txt"), b"").unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let builds = Arc::new(AtomicUsize::new(0));
        let count = builds.clone();
        let base = client::base_url(&origin)
            .retry(2, Duration::ZERO)
            .configure_transport(move |builder| {
                count.fetch_add(1, Ordering::Relaxed);
                builder
            });
        let raw = base.post("/").body_file("report.txt", "text/plain");
        assert!(raw.body_bytes().is_none());
        assert_eq!(raw.await.unwrap().body().unwrap(), "upload-data");
        let empty = base.post("/").body_file("empty.txt", "text/plain");
        assert!(empty.await.unwrap().body().unwrap().is_empty());
        let upload = base
            .post("/")
            .form([("title", "sample")])
            .attach("report", client::Attachment::from_path("report.txt"));
        assert!(upload.body_bytes().is_none());
        let body = upload.await.unwrap().body().unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert!(
            text.contains("sample") && text.contains("report.txt") && text.contains("upload-data")
        );
        let invalid = base
            .post("/")
            .json(json!({}))
            .attach("file", client::Attachment::fake("a", 1));
        assert!(matches!(invalid.await, Err(Error::Invalid(_))));
        assert_eq!(attempts.load(Ordering::Relaxed), 6);
        assert_eq!(builds.load(Ordering::Relaxed), 3);
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn received_uploads_can_be_forwarded_after_the_original_request_ends() {
    use std::{io, path::PathBuf, sync::Mutex};

    use openrust::{
        contracts::{container::Container as _, foundation::Application as _},
        foundation::configuration::Routing,
        http::{HttpError, HttpFuture, Request, Response, UploadedFile, client},
        support::facades::App,
        testing::{MakesHttpRequests, TestApp},
    };

    #[derive(Default)]
    struct CapturedUpload(Mutex<Option<(client::Attachment, PathBuf)>>);

    fn capture(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let file = request
                .file("original")
                .await?
                .ok_or(HttpError::InvalidRequest)?;
            assert_eq!(file.get_client_mime_type(), Some("text/plain"));
            let path = file.path().await.unwrap().to_owned();
            let capture = App::make::<CapturedUpload>().await.unwrap();
            *capture.0.lock().unwrap() = Some((client::Attachment::from(&file), path));
            Ok(Response::empty(StatusCode::NO_CONTENT))
        })
    }

    let fixture = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(
            |router: &mut openrust::routing::Router| {
                router.post("/receive", capture);
                Ok(())
            },
        ))
    })
    .unwrap();
    let capture = Arc::new(CapturedUpload::default());
    fixture.app().container().instance(capture.clone()).unwrap();
    fixture
        .app()
        .post("/api/receive")
        .attach(
            "original",
            client::Attachment::fake_image("photo.png", 2, 3)
                .named("received.dat")
                .mime("text/plain"),
        )
        .await
        .assert_status(StatusCode::NO_CONTENT);
    let (staged, path) = capture.0.lock().unwrap().take().unwrap();
    let original = tokio::fs::read(&path).await.unwrap();
    assert!(original.starts_with(b"\x89PNG\r\n\x1a\n"));

    let fallback = UploadedFile::from_bytes(
        "folder/note.txt".to_owned(),
        Some("image/png".to_owned()),
        axum::body::Bytes::from_static(b"\0unknown"),
    );
    let attempts = Arc::new(AtomicUsize::new(0));
    let counted = attempts.clone();
    let expected = original.clone();
    let (origin, task) = serve(Router::new().route(
        "/upload",
        any(move |headers: HeaderMap, body: axum::body::Bytes| {
            let attempt = counted.fetch_add(1, Ordering::Relaxed);
            let expected = expected.clone();
            async move {
                let boundary =
                    multer::parse_boundary(headers[header::CONTENT_TYPE].to_str().unwrap())
                        .unwrap();
                let mut form = multer::Multipart::new(
                    futures_util::stream::once(async move { Ok::<_, io::Error>(body) }),
                    boundary,
                );
                for (name, filename, mime, bytes) in [
                    ("photo", "received.dat", "image/png", expected.as_slice()),
                    ("note", "note.txt", "text/plain", b"\0unknown".as_slice()),
                ] {
                    let field = form.next_field().await.unwrap().unwrap();
                    assert_eq!(field.name(), Some(name));
                    assert_eq!(field.file_name(), Some(filename));
                    assert_eq!(
                        field.content_type().map(|mime| mime.essence_str()),
                        Some(mime)
                    );
                    assert_eq!(field.bytes().await.unwrap().as_ref(), bytes);
                }
                assert!(form.next_field().await.unwrap().is_none());
                if attempt == 0 {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                }
            }
        }),
    ))
    .await;

    fixture
        .app()
        .scope(async {
            let request = client::post(format!("{origin}/upload"))
                .attach("photo", staged)
                .attach("note", &fallback)
                .configure_transport(|builder| builder.no_proxy())
                .retry(2, Duration::ZERO);
            drop(fallback);
            {
                let fake = client::fake();
                request.clone().await.unwrap();
                let sent = fake.sent();
                assert_eq!(sent.len(), 1);
                assert_eq!(sent[0].files()[0].contents(), original);
                assert_eq!(sent[0].files()[0].content_type(), "image/png");
                assert_eq!(sent[0].files()[1].contents(), b"\0unknown");
            }
            request.await.unwrap().ensure_successful().unwrap();
        })
        .await;
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    assert!(!path.exists(), "转发完成后应释放原上传暂存文件");
    task.abort();
}

#[tokio::test]
async fn native_recorded_raw_upload_replays_the_recorded_bytes() {
    assert_native_recorded_upload_replays_the_recorded_bytes(false).await;
}

#[tokio::test]
async fn native_recorded_multipart_upload_replays_the_recorded_bytes() {
    assert_native_recorded_upload_replays_the_recorded_bytes(true).await;
}

async fn assert_native_recorded_upload_replays_the_recorded_bytes(multipart: bool) {
    use openrust::{foundation::Application, http::client};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("report.txt");
    std::fs::write(&path, "first copy").unwrap();
    let (origin, task) = serve(Router::new().route(
        "/upload",
        any(move |headers: HeaderMap, body: String| {
            let path = path.clone();
            async move {
                if !multipart {
                    assert_eq!(headers[header::CONTENT_LENGTH], "10");
                }
                let status = if tokio::fs::read_to_string(&path).await.unwrap() == "first copy" {
                    tokio::fs::write(&path, "other copy").await.unwrap();
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                };
                (status, body)
            }
        }),
    ))
    .await;
    let url = format!("{origin}/upload");
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let fake = client::fake()
            .prevent_stray_requests()
            .allow_stray_requests([url.clone()]);
        let pending = client::post(&url).retry(2, Duration::ZERO);
        let pending = if multipart {
            pending
                .form([("title", "quarterly")])
                .attach("report", client::Attachment::from_path("report.txt"))
        } else {
            pending.body_file("report.txt", "text/plain")
        };
        assert_eq!(pending.await.unwrap().status(), StatusCode::OK);
        let recorded = fake.recorded();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].1.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(recorded[1].1.status(), StatusCode::OK);
        for (request, echo) in &recorded {
            let body = echo.body().unwrap();
            if multipart {
                assert!(request.has_file("report", "report.txt"));
                assert_eq!(request.data()["title"], "quarterly");
                assert_eq!(request.files()[0].contents(), b"first copy");
                let text = std::str::from_utf8(&body).unwrap();
                assert!(text.contains("filename=\"report.txt\""));
                assert!(text.contains("quarterly"));
                assert!(text.contains("first copy"), "{text}");
            } else {
                assert_eq!(request.body(), b"first copy");
                assert_eq!(body.as_ref(), request.body());
            }
        }
        assert_eq!(recorded[0].1.body().unwrap(), recorded[1].1.body().unwrap());
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_empty_write_requests_send_a_zero_content_length() {
    use openrust::{foundation::Application, http::client};

    let (origin, task) = serve(Router::new().route(
        "/",
        any(
            |method: Method, headers: HeaderMap, body: String| async move {
                let length = headers
                    .get(header::CONTENT_LENGTH)
                    .and_then(|value| value.to_str().ok());
                if matches!(method, Method::POST | Method::PUT | Method::PATCH)
                    && body.is_empty()
                    && length != Some("0")
                {
                    return Err(StatusCode::LENGTH_REQUIRED);
                }
                Ok(axum::Json(json!({
                    "length": length,
                    "type": headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()),
                    "body": body,
                })))
            },
        ),
    ))
    .await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        for (request, content_type) in [
            (client::post(&origin), None),
            (
                client::put(&origin).body("", "text/plain"),
                Some("text/plain"),
            ),
            (
                client::patch(&origin).form(Vec::<(&str, &str)>::new()),
                Some("application/x-www-form-urlencoded"),
            ),
        ] {
            let method = request.method().clone();
            let response = request.await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{method}");
            assert_eq!(
                response.json::<Value>().unwrap(),
                json!({"length":"0", "type":content_type, "body":""})
            );
        }
        for request in [client::get(&origin), client::delete(&origin)] {
            let response = request.await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.json::<Value>().unwrap(),
                json!({"length":null, "type":null, "body":""})
            );
        }
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_client_reuses_base_settings_and_sends_the_inspected_request() {
    use openrust::{foundation::Application, http::client};
    let (origin, task) = serve(Router::new().route(
        "/v1/users",
        any(
            |uri: http::Uri, headers: HeaderMap, body: String| async move {
                axum::Json(json!([
                    uri.query(),
                    headers["accept"].to_str().unwrap(),
                    body
                ]))
            },
        ),
    ))
    .await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let base = client::base_url(format!("{origin}/v1")).accept_json();
        let pending = base
            .post("users?a=1")
            .query([("page", 2)])
            .form([("name", "A B")]);
        assert_eq!(pending.body_bytes().unwrap(), "name=A+B");
        let url = pending.url().unwrap();
        let response = pending.await.unwrap();
        assert_eq!(response.url(), url.as_str());
        assert_eq!(
            response.json::<Value>().unwrap(),
            json!(["a=1&page=2", "application/json", "name=A+B"])
        );
        assert!(matches!(
            base.get("users").header("bad name", "x").await,
            Err(Error::Invalid(_))
        ));
        assert!(base.get("users").await.unwrap().successful());
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn native_invalid_requests_preserve_first_cause_and_classify_stray_requests() {
    use openrust::{foundation::Application, http::client};
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let url = "https://example.test/empty";
        let fake = client::fake()
            .with(url, client::sequence())
            .prevent_stray_requests();
        let invalid = client::get(url)
            .header("bad name", "x")
            .query(json!({"bad": []}));
        let Err(Error::Invalid(reason)) = invalid.await else {
            panic!("未返回请求构造错误")
        };
        assert!(
            std::error::Error::source(&reason)
                .unwrap()
                .is::<http::header::InvalidHeaderName>()
        );
        assert!(!reason.is_stray());
        assert!(matches!(client::get("https://blocked.test/").await,
            Err(Error::Invalid(error)) if error.is_stray()));
        fake.assert_nothing_sent();
        assert!(matches!(client::get(url).await,
            Err(Error::Invalid(error)) if !error.is_stray()));
        fake.assert_sent_count(1);
    })
    .await;
}

#[tokio::test]
async fn native_rejected_stream_keeps_a_bounded_diagnostic_and_its_status() {
    use axum::body::{Body, Bytes};
    use openrust::{foundation::Application, http::client};

    let service = Router::new()
        .route(
            "/large",
            get(|| async {
                let body = Body::from_stream(async_stream::stream! {
                    yield Ok::<_, std::io::Error>(Bytes::from(vec![b'a'; 4096]));
                    yield Ok(Bytes::from(vec![b'b'; 4608]));
                    std::future::pending::<()>().await;
                });
                (StatusCode::SERVICE_UNAVAILABLE, body)
            }),
        )
        .route(
            "/idle",
            get(|| async {
                let body = Body::from_stream(async_stream::stream! {
                    yield Ok::<_, std::io::Error>(Bytes::from_static(b"provider is busy"));
                    std::future::pending::<()>().await;
                });
                (StatusCode::TOO_MANY_REQUESTS, body)
            }),
        )
        .route("/success", get(|| async { "streamed payload" }));
    let (origin, task) = serve(service).await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let fake_url = "https://provider.test/unavailable";
        let fake = client::fake()
            .with(
                fake_url,
                client::response().status(503).body(vec![b'c'; 8193]),
            )
            .prevent_stray_requests()
            .allow_stray_requests([format!("{origin}/*")]);
        let read_rejection = |request: client::PendingRequest| async move {
            let error =
                tokio::time::timeout(Duration::from_secs(5), request.ensure_successful().stream())
                    .await
                    .expect("拒绝响应的正文诊断应有读取上限")
                    .unwrap_err();
            let Error::Status(response) = error else {
                panic!("缺少原始 HTTP 状态：{error}");
            };
            response
        };

        let large = read_rejection(client::get(format!("{origin}/large"))).await;
        assert_eq!(large.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(large.bytes().len(), 8192);
        assert!(large.bytes()[..4096].iter().all(|byte| *byte == b'a'));
        assert!(large.bytes()[4096..].iter().all(|byte| *byte == b'b'));
        assert_eq!(&large.body().unwrap(), large.bytes());

        let idle = read_rejection(
            client::get(format!("{origin}/idle")).total_timeout(Duration::from_secs(1)),
        )
        .await;
        assert_eq!(idle.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(idle.bytes(), "provider is busy");

        let success = client::get(format!("{origin}/success"))
            .ensure_successful()
            .stream()
            .await
            .unwrap();
        assert!(success.bytes().is_empty());
        assert_eq!(
            success.into_response().await.unwrap().bytes(),
            "streamed payload"
        );

        let mocked = read_rejection(client::get(fake_url)).await;
        assert_eq!(mocked.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(mocked.bytes().len(), 8192);

        let recorded = fake.recorded();
        assert_eq!(recorded.len(), 4);
        for (index, rejected) in [(0, large), (1, idle), (3, mocked)] {
            assert_eq!(recorded[index].1.status(), rejected.status());
            assert_eq!(recorded[index].1.bytes().len(), rejected.bytes().len());
            assert!(
                recorded[index].1.bytes() == rejected.bytes(),
                "录制的响应正文与返回的诊断片段应一致"
            );
        }
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn streamed_events_enforce_idle_time_and_cumulative_bytes_on_the_wire() {
    use axum::body::Body;
    use futures_util::StreamExt;
    let (origin, task) = serve(Router::new().route(
        "/events",
        get(|| async {
            Body::from_stream(async_stream::stream! {
                yield Ok::<_, std::io::Error>("data: one\n\n");
                yield Ok("data: two\n\n");
                std::future::pending::<()>().await;
            })
        }),
    ))
    .await;
    let factory = Factory::new().unwrap();
    let url = format!("{origin}/events");
    for limit in [11, 22] {
        let mut events = factory
            .pending_request()
            .stream()
            .max_response_bytes(limit)
            .timeout(Duration::from_millis(500))
            .get(&url)
            .await
            .unwrap()
            .events();
        assert_eq!(events.next().await.unwrap().unwrap().data(), "one");
        if limit == 11 {
            assert!(matches!(
                events.next().await,
                Some(Err(Error::BodyTooLarge))
            ));
        } else {
            assert_eq!(events.next().await.unwrap().unwrap().data(), "two");
            assert!(matches!(
                tokio::time::timeout(Duration::from_secs(3), events.next())
                    .await
                    .unwrap(),
                Some(Err(Error::Timeout))
            ));
        }
        assert!(events.next().await.is_none());
    }
    task.abort();
}

#[tokio::test]
async fn client_events_preserve_fields_across_chunks_and_stop_after_errors() {
    use futures_util::{StreamExt, stream};
    let chunks = stream::iter([
        Ok(": comment\r\nid: 7\revent: update\r".into()),
        Ok("\ndata: first\ndata: second\r\n\r".into()),
        Ok("\ndata: 42\n\ndata: unfinished".into()),
    ]);
    let response = Response::new_stream(StatusCode::OK, HeaderMap::new(), Box::pin(chunks));
    let mut events = response.events();
    let first = events.next().await.unwrap().unwrap();
    assert_eq!(first.name(), Some("update"));
    assert_eq!(first.data(), "first\nsecond");
    let second = events.next().await.unwrap().unwrap();
    assert_eq!(second.id(), Some("7"));
    assert_eq!(second.name(), None);
    assert_eq!(second.json::<u32>().unwrap(), 42);
    assert!(events.next().await.is_none());

    let broken = stream::iter([Err(Error::Timeout), Ok("data: ignored\n\n".into())]);
    let mut events =
        Response::new_stream(StatusCode::OK, HeaderMap::new(), Box::pin(broken)).events();
    assert!(matches!(events.next().await, Some(Err(Error::Timeout))));
    assert!(events.next().await.is_none());
}

#[tokio::test]
async fn retry_after_beyond_the_deadline_keeps_the_first_network_response() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = Router::new()
        .route(
            "/",
            get(
                |State(calls): State<Arc<AtomicUsize>>, headers: HeaderMap| async move {
                    calls.fetch_add(1, Ordering::Relaxed);
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        [(header::RETRY_AFTER, headers["x-delay"].clone())],
                        "limited",
                    )
                },
            ),
        )
        .with_state(calls.clone());
    let (origin, task) = serve(service).await;
    let factory = Factory::new().unwrap();
    let future = httpdate::fmt_http_date(std::time::SystemTime::now() + Duration::from_secs(60));
    for delay in ["60", &future] {
        let mut headers = HeaderMap::new();
        headers.insert("x-delay", HeaderValue::from_str(delay).unwrap());
        let error = factory
            .pending_request()
            .with_headers(headers)
            .retry(2, Duration::ZERO)
            .total_timeout(Duration::from_secs(2))
            .get(&origin)
            .await
            .unwrap_err();
        let response = error.response().unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.body().unwrap(), "limited");
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    task.abort();
}

#[tokio::test]
async fn native_retry_after_respects_attempt_timeout_and_backoff() {
    use openrust::{foundation::Application, http::client};

    let calls = Arc::new(AtomicUsize::new(0));
    let service = Router::new()
        .route(
            "/",
            get(
                |State(calls): State<Arc<AtomicUsize>>, headers: HeaderMap| async move {
                    calls.fetch_add(1, Ordering::Relaxed);
                    (
                        StatusCode::TOO_MANY_REQUESTS,
                        [(header::RETRY_AFTER, headers["x-delay"].clone())],
                        "limited",
                    )
                },
            ),
        )
        .with_state(calls.clone());
    let (origin, task) = serve(service).await;
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    app.scope(async {
        let request = client::get(&origin).retry(2, Duration::ZERO);
        for (attempt_timeout, delay, expected_calls) in [
            (Duration::ZERO, "60", 1),
            (Duration::ZERO, "0", 3),
            (Duration::from_secs(3), "1", 5),
        ] {
            let error = tokio::time::timeout(
                Duration::from_secs(5),
                request
                    .clone()
                    .timeout(attempt_timeout)
                    .header("x-delay", delay)
                    .send(),
            )
            .await
            .expect("等待应符合仍可用的请求或退避时间")
            .unwrap_err();
            let response = error.response().unwrap();
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(response.body().unwrap(), "limited");
            assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
        }
    })
    .await;
    task.abort();
}

#[tokio::test]
async fn retry_budget_counts_fake_retry_after_and_exponential_backoff() {
    use openrust::{http::client::Backoff, time::ToSpan};
    let factory = Factory::new().unwrap();
    let url = "https://budget.test/status";
    let sequence = factory.fake_sequence(url);
    let mut headers = HeaderMap::new();
    headers.insert(header::RETRY_AFTER, HeaderValue::from_static("3"));
    sequence
        .push(Ok(Response::new(
            StatusCode::TOO_MANY_REQUESTS,
            headers,
            b"limit",
        )))
        .push(Ok(Response::new(
            StatusCode::SERVICE_UNAVAILABLE,
            HeaderMap::new(),
            b"busy",
        )))
        .push(Ok(Response::new(
            StatusCode::OK,
            HeaderMap::new(),
            b"ready",
        )));
    let error = factory
        .pending_request()
        .retry(3, Backoff::exponential(1.seconds()))
        .total_timeout(5.seconds())
        .get(url)
        .await
        .unwrap_err();
    assert_eq!(
        error.response().unwrap().status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert!(factory.get(url).await.unwrap().successful());
}

#[tokio::test]
async fn named_pool_keeps_order_and_per_request_results() {
    let factory = Factory::new().unwrap();
    let sequence = factory.fake_sequence("https://pool.test/slow");
    sequence
        .push(Err(Error::connection_failed()))
        .push(Ok(Response::new(
            StatusCode::OK,
            HeaderMap::new(),
            b"retried",
        )));
    factory.stub_url(
        "https://pool.test/fast",
        Response::new(StatusCode::NOT_FOUND, HeaderMap::new(), b"missing"),
    );
    factory.prevent_stray_requests(true);
    let results = factory
        .pool_ordered(|pool| {
            pool.r#as("slow", |request| {
                request
                    .retry(2, Duration::ZERO)
                    .get("https://pool.test/slow")
            })
            .r#as("fast", |request| request.get("https://pool.test/fast"))
            .r#as("unknown", |request| {
                request.get("https://pool.test/unknown")
            });
        })
        .await;
    assert_eq!(
        results.keys().map(String::as_str).collect::<Vec<_>>(),
        ["slow", "fast", "unknown"]
    );
    assert_eq!(
        results["slow"].as_ref().unwrap().body().unwrap().as_ref(),
        b"retried"
    );
    assert!(results["fast"].as_ref().unwrap().not_found());
    assert!(matches!(results["unknown"], Err(Error::StrayRequest)));
    assert!(sequence.is_empty());
    assert!(matches!(
        factory.get("https://pool.test/slow").await,
        Err(Error::SequenceExhausted)
    ));
}

#[tokio::test]
async fn facade_resolves_the_factory_for_each_serving_application() {
    use openrust::{
        container::ServiceKey,
        contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
        foundation::{Application, configuration::Routing, http::Kernel},
        http::{HttpError, HttpFuture, Request, Response as InboundResponse},
        support::facades::{Http, Route},
    };

    async fn transport(
        State(kernel): State<Arc<Kernel>>,
        incoming: axum::extract::Request,
    ) -> axum::response::Response {
        let (parts, body) = incoming.into_parts();
        let (parts, body) = kernel
            .handle(&mut Request::from_parts(parts, body))
            .await
            .into_parts();
        axum::response::Response::from_parts(parts, body)
    }

    fn upstream(_request: &mut Request) -> HttpFuture<'_, Result<InboundResponse, HttpError>> {
        Box::pin(async {
            let response = Http::get("https://upstream.test/config")
                .await
                .map_err(|error| HttpError::Internal {
                    source: Box::new(error),
                })?;
            InboundResponse::json(response.status(), response.json::<Value>().unwrap())
        })
    }

    async fn start(side: &str) -> (String, tokio::task::JoinHandle<()>) {
        let root = tempfile::tempdir().unwrap();
        let application = Application::configure_at(root.path().to_owned())
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"locale": "en", "key": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
                    ),
                    ("session".into(), json!({"driver": "array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/upstream", upstream)?;
                Ok(())
            }))
            .create();
        let mut kernel = Kernel::new(application);
        kernel.bootstrap().await.unwrap();
        let factory = kernel
            .get_application()
            .container()
            .get::<Factory>(ServiceKey::typed::<Factory>())
            .unwrap();
        factory.stub_url(
            "https://upstream.test/*",
            Response::from_json(StatusCode::OK, &json!({"side": side})).unwrap(),
        );
        factory.prevent_stray_requests(true);
        serve(
            Router::new()
                .fallback(transport)
                .layer(axum::Extension(Arc::new(root)))
                .with_state(Arc::new(kernel)),
        )
        .await
    }

    let ((left, left_task), (right, right_task)) = tokio::join!(start("left"), start("right"));
    let client = Factory::new().unwrap();
    let left = format!("{left}/upstream");
    let right = format!("{right}/upstream");
    let (left, right) = tokio::join!(client.get(&left), client.get(&right));
    for (result, side) in [(left, "left"), (right, "right")] {
        let reply = result.unwrap();
        assert_eq!(
            reply.status(),
            StatusCode::OK,
            "{side}: {}",
            String::from_utf8_lossy(&reply.body().unwrap())
        );
        assert_eq!(reply.json::<Value>().unwrap()["side"], side);
    }
    left_task.abort();
    right_task.abort();
}

#[tokio::test]
async fn bounded_pool_releases_slots_and_yields_results_in_completion_order() {
    use std::num::NonZeroUsize;
    use tokio::sync::Notify;

    let slow_started = Arc::new(Notify::new());
    let release_slow = Arc::new(Notify::new());
    let (base, server) = serve(
        Router::new()
            .route(
                "/slow",
                get({
                    let slow_started = slow_started.clone();
                    let release_slow = release_slow.clone();
                    move || async move {
                        slow_started.notify_one();
                        release_slow.notified().await;
                        "slow"
                    }
                }),
            )
            .route(
                "/fast",
                get(move || async move {
                    slow_started.notified().await;
                    "fast"
                }),
            )
            .route("/next", get(|| async { "next" })),
    )
    .await;
    let url = |suffix| format!("{base}/{suffix}");
    let (slow, fast, next) = (url("slow"), url("fast"), url("next"));
    let pending = Factory::new().unwrap().pending_request();
    let results = pending.pool(NonZeroUsize::new(2).unwrap(), |pool| {
        pool.r#as("4", |request| request.get(&slow))
            .r#as("fast", |request| request.get(&fast))
            .new_request(|request| {
                request
                    .after_response(move |response| {
                        release_slow.notify_one();
                        Ok(response)
                    })
                    .get(&next)
            });
    });
    let results = tokio::time::timeout(Duration::from_secs(5), results)
        .await
        .unwrap();
    assert_eq!(
        results.keys().map(String::as_str).collect::<Vec<_>>(),
        ["fast", "5", "4"]
    );
    assert!(results.values().all(Result::is_ok));
    server.abort();
}

#[tokio::test]
async fn batch_empty_redirect_and_conditional_http_errors_preserve_callback_boundaries() {
    use std::sync::Mutex;

    let (base, server) = serve(
        Router::new()
            .route("/redirect", get(|| async { StatusCode::FOUND }))
            .route("/error", get(|| async { StatusCode::BAD_REQUEST })),
    )
    .await;
    let redirect = format!("{base}/redirect");
    let error = format!("{base}/error");
    let factory = Factory::new().unwrap();
    let phases = Mutex::new(Vec::new());
    let results = factory
        .batch(|batch| {
            batch
                .new_request(|request| request.without_redirecting().get(&redirect))
                .new_request(|request| {
                    request
                        .throw_if(|response| response.bad_request())
                        .get(&error)
                })
                .progress(|_, _, _| panic!("neither response is successful"))
                .catch(|counts, key, result| {
                    assert_eq!(key, "1");
                    assert_eq!(counts.failed_requests, 1);
                    assert!(
                        matches!(result, Err(Error::Status(response)) if response.bad_request())
                    );
                })
                .then(|_, _| panic!("failed batch must skip then"))
                .finally(|counts, results| {
                    assert_eq!(counts.processed_requests(), 2);
                    assert_eq!(
                        results.keys().map(String::as_str).collect::<Vec<_>>(),
                        ["0", "1"]
                    );
                });
        })
        .send()
        .await;
    assert!(results["0"].as_ref().unwrap().redirect());
    assert!(
        factory
            .pending_request()
            .throw_if(|_| false)
            .get(&error)
            .await
            .unwrap()
            .bad_request()
    );
    factory
        .batch(|batch| {
            batch
                .before(|counts| {
                    assert_eq!(counts.total_requests, 0);
                    phases.lock().unwrap().push("before");
                })
                .then(|_, results| {
                    assert!(results.is_empty());
                    phases.lock().unwrap().push("then");
                })
                .finally(|_, results| {
                    assert!(results.is_empty());
                    phases.lock().unwrap().push("finally");
                });
        })
        .send()
        .await;
    assert_eq!(*phases.lock().unwrap(), ["before", "then", "finally"]);
    assert!(matches!(
        factory.batch(|_| {}).defer(),
        Err(Error::OutsideLifecycle)
    ));
    server.abort();
}

#[tokio::test]
async fn events_cover_redirect_hops_retries_and_the_wire_request_on_failure() {
    use openrust::events::Dispatcher;
    use openrust::http::client::events::{
        ConnectionFailed, ConnectionFailure, RequestSending, ResponseReceived,
    };

    let (target, target_server) = serve(Router::new().route(
        "/target",
        get(|headers: HeaderMap| async move {
            assert!(!headers.contains_key(header::AUTHORIZATION));
            assert_eq!(headers["x-wire"], "sent");
            (StatusCode::SERVICE_UNAVAILABLE, "needs retry")
        }),
    ))
    .await;
    let broken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let broken_uri = format!("http://{}/disconnected", broken.local_addr().unwrap());
    let broken_server = tokio::spawn(async move {
        while let Ok((stream, _)) = broken.accept().await {
            drop(stream);
        }
    });
    let (base, server) = serve(
        Router::new()
            .route(
                "/redirect",
                get(move || async move {
                    (
                        StatusCode::FOUND,
                        [(
                            header::LOCATION,
                            format!("{target}/target?destination=value"),
                        )],
                        "redirect body larger than the final body",
                    )
                }),
            )
            .route(
                "/broken",
                get(move || async move { (StatusCode::FOUND, [(header::LOCATION, broken_uri)]) }),
            )
            .route(
                "/loop",
                get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/loop")]) }),
            )
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    "slow"
                }),
            ),
    )
    .await;

    let dispatcher = Arc::new(Dispatcher::new());
    let events = dispatcher.fake(&[]);
    let factory = Factory::new().unwrap().with_dispatcher(dispatcher);
    factory.fake(|_| None);
    let attrs: serde_json::Map<String, Value> =
        serde_json::from_value(json!({"trace": "local"})).unwrap();
    let pending = || {
        factory
            .pending_request()
            .with_token("local-test-token")
            .with_attributes(attrs.clone())
            .before_sending(|request| {
                let path = HeaderValue::from_str(request.url().path()).unwrap();
                request.headers_mut().insert("x-callback-path", path);
                request
                    .headers_mut()
                    .insert("x-wire", HeaderValue::from_static("sent"));
                Ok(())
            })
    };

    let response = pending()
        .max_response_bytes(16)
        .retry(2, Duration::ZERO)
        .throw_on_retry_failure(false)
        .after_response(|response| {
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            Ok(Response::new(
                StatusCode::BAD_GATEWAY,
                HeaderMap::new(),
                b"rewritten",
            ))
        })
        .get(&format!("{base}/redirect?initial=value"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert!(matches!(
        pending().get(&format!("{base}/broken?ignored=value")).await,
        Err(Error::Connection(_))
    ));
    assert!(matches!(
        factory.get(&format!("{base}/loop")).await,
        Err(Error::RedirectLimit)
    ));
    assert!(matches!(
        factory
            .pending_request()
            .timeout(Duration::from_millis(15))
            .get(&format!("{base}/slow"))
            .await,
        Err(Error::Timeout)
    ));

    let sending = events.dispatched(r"OpenRust\Http\Client\Events\RequestSending");
    let replies = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    let failures = events.dispatched(r"OpenRust\Http\Client\Events\ConnectionFailed");
    let paths = sending
        .iter()
        .map(|entry| {
            entry
                .downcast_ref::<RequestSending>()
                .unwrap()
                .request
                .url
                .path()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        &paths[..6],
        [
            "/redirect",
            "/target",
            "/redirect",
            "/target",
            "/broken",
            "/disconnected"
        ]
    );
    assert_eq!(paths.iter().filter(|&&path| path == "/loop").count(), 6);
    assert_eq!(paths.last(), Some(&"/slow"));

    let first = sending[0].downcast_ref::<RequestSending>().unwrap();
    assert_eq!(first.request.attributes["trace"], "local");
    assert!(!first.request.headers.contains_key("x-wire"));
    let cross_origin = sending[1].downcast_ref::<RequestSending>().unwrap();
    assert_eq!(cross_origin.request.url.query(), Some("destination=value"));
    assert_eq!(
        cross_origin.request.diagnostic_data(),
        json!({"initial":"value"})
    );
    assert!(
        !cross_origin
            .request
            .headers
            .contains_key(header::AUTHORIZATION)
    );
    assert_eq!(replies.len(), 2);
    for reply in replies {
        let reply = reply.downcast_ref::<ResponseReceived>().unwrap();
        assert_eq!(reply.request.url.path(), "/target");
        assert_eq!(reply.request.diagnostic_data(), json!({"initial":"value"}));
        assert_eq!(reply.request.headers["x-callback-path"], "/redirect");
        assert_eq!(reply.response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
    assert_eq!(failures.len(), 2);
    let failure = failures[0].downcast_ref::<ConnectionFailed>().unwrap();
    assert_eq!(failure.exception, ConnectionFailure::Connection);
    assert_eq!(failure.request.url.path(), "/disconnected");
    assert_eq!(failure.request.headers["x-wire"], "sent");
    assert_eq!(failure.request.headers["x-callback-path"], "/disconnected");
    assert_eq!(failure.request.attributes["trace"], "local");
    assert_eq!(failure.request.diagnostic_data(), json!([]));
    let timed_out = failures[1].downcast_ref::<ConnectionFailed>().unwrap();
    assert_eq!(timed_out.exception, ConnectionFailure::Timeout);
    assert_eq!(timed_out.request.url.path(), "/slow");
    assert!(factory.recorded().last().unwrap().1.is_none());

    for server in [server, target_server, broken_server] {
        server.abort();
    }
}

#[tokio::test]
async fn redirect_events_keep_structured_input_and_apply_request_middleware_before_callbacks() {
    use openrust::events::Dispatcher;
    use openrust::http::client::events::ResponseReceived;

    let (base, server) = serve(
        Router::new()
            .route(
                "/preserve",
                any(|| async {
                    (
                        StatusCode::TEMPORARY_REDIRECT,
                        [(header::LOCATION, "/final")],
                    )
                }),
            )
            .route(
                "/drop",
                any(|| async { (StatusCode::FOUND, [(header::LOCATION, "/final?next=yes")]) }),
            )
            .route(
                "/final",
                any(|request: axum::extract::Request| async {
                    assert_eq!(request.headers()["x-global"], "global");
                    assert_eq!(request.headers()["x-local"], "local");
                    let (parts, body) = request.into_parts();
                    let body = axum::body::to_bytes(body, 512).await.unwrap();
                    if parts.method == Method::POST {
                        assert_eq!(&body[..], b"flag=false&count=2");
                    } else {
                        assert_eq!(parts.method, Method::GET);
                        assert!(body.is_empty());
                    }
                    StatusCode::OK
                }),
            ),
    )
    .await;
    let dispatcher = Arc::new(Dispatcher::new());
    let events = dispatcher.fake(&[]);
    let factory = Factory::new().unwrap().with_dispatcher(dispatcher);
    factory.global_request_middleware(|request| {
        request
            .headers_mut()
            .insert("x-global", HeaderValue::from_static("global"));
        Ok(())
    });
    let pending = || {
        factory.pending_request().before_sending(|request| {
            request
                .headers_mut()
                .insert("x-local", HeaderValue::from_static("local"));
            Ok(())
        })
    };
    assert!(
        pending()
            .as_form()
            .post(
                &format!("{base}/preserve"),
                &[("flag", json!(false)), ("count", json!(2))]
            )
            .await
            .unwrap()
            .ok()
    );
    assert!(
        pending()
            .with_body(
                r#"{"raw":true}"#,
                HeaderValue::from_static("application/json")
            )
            .send(Method::POST, &format!("{base}/drop"))
            .await
            .unwrap()
            .ok()
    );
    let replies = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    assert_eq!(replies.len(), 2);
    let form = replies[0].downcast_ref::<ResponseReceived>().unwrap();
    assert_eq!(form.request.method, Method::POST);
    assert_eq!(
        form.request.diagnostic_data(),
        json!({"flag":false,"count":2})
    );
    let raw = replies[1].downcast_ref::<ResponseReceived>().unwrap();
    assert_eq!(raw.request.method, Method::GET);
    assert_eq!(raw.request.url.query(), Some("next=yes"));
    assert_eq!(raw.request.diagnostic_data(), json!([]));
    assert_eq!(raw.request.headers["x-global"], "global");
    // Guzzle 在重定向创建的新请求中沿用上一跳实际发送的头部。
    assert_eq!(raw.request.headers["x-local"], "local");
    server.abort();
}

#[tokio::test]
async fn redirects_select_methods_and_bodies_like_the_fixed_guzzle_client() {
    use axum::extract::Path;
    use openrust::events::Dispatcher;
    use openrust::http::client::events::ResponseReceived;

    let (base, task) = serve(
        Router::new()
            .route(
                "/redirect/{code}",
                any(
                    |Path(code): Path<u16>, request: axum::extract::Request| async move {
                        assert!(request.headers().contains_key(header::REFERER));
                        assert_eq!(request.headers()[header::HOST], "custom.test");
                        assert_eq!(request.headers()[header::CONTENT_TYPE], "text/plain");
                        let body = axum::body::to_bytes(request.into_body(), 512)
                            .await
                            .unwrap();
                        assert_eq!(&body[..], b"payload");
                        (
                            StatusCode::from_u16(code).unwrap(),
                            [(header::LOCATION, "/target")],
                        )
                    },
                ),
            )
            .route(
                "/target",
                any(|request: axum::extract::Request| async {
                    assert!(!request.headers().contains_key(header::REFERER));
                    assert_eq!(request.headers()[header::CONTENT_TYPE], "text/plain");
                    let (parts, body) = request.into_parts();
                    let body = axum::body::to_bytes(body, 512).await.unwrap();
                    let body = if body.is_empty() {
                        assert!(!parts.headers.contains_key(header::TRANSFER_ENCODING));
                        assert!(
                            parts
                                .headers
                                .get(header::CONTENT_LENGTH)
                                .is_none_or(|value| value == "0")
                        );
                        "empty"
                    } else {
                        assert_eq!(&body[..], b"payload");
                        "preserved"
                    };
                    (
                        StatusCode::OK,
                        [
                            ("x-method", parts.method.as_str().to_owned()),
                            ("x-body", body.to_owned()),
                            (
                                "x-host",
                                parts.headers[header::HOST].to_str().unwrap().to_owned(),
                            ),
                        ],
                    )
                }),
            ),
    )
    .await;
    let dispatcher = Arc::new(Dispatcher::new());
    let events = dispatcher.fake(&[]);
    let factory = Factory::new().unwrap().with_dispatcher(dispatcher);
    let authority = base.trim_start_matches("http://");
    let mut expected_methods = Vec::new();
    for (code, drop_body) in [
        (300, true),
        (301, true),
        (302, true),
        (303, true),
        (304, false),
        (305, false),
        (307, false),
        (308, false),
        (399, false),
    ] {
        for method in [
            Method::GET,
            Method::HEAD,
            Method::OPTIONS,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            let expected =
                if drop_body && !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
                    Method::GET
                } else {
                    method.clone()
                };
            let response = factory
                .pending_request()
                .with_header(
                    header::REFERER,
                    HeaderValue::from_static("http://example.test/source"),
                )
                .with_header(header::HOST, HeaderValue::from_static("custom.test"))
                .with_body("payload", HeaderValue::from_static("text/plain"))
                .send(method, &format!("{base}/redirect/{code}"))
                .await
                .unwrap();
            assert!(response.ok());
            assert_eq!(response.header("x-host").unwrap(), authority);
            assert_eq!(response.header("x-method").unwrap(), expected.as_str());
            assert_eq!(
                response.header("x-body").unwrap(),
                if drop_body { "empty" } else { "preserved" }
            );
            expected_methods.push(expected);
        }
    }
    let replies = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    assert_eq!(replies.len(), expected_methods.len());
    for (reply, expected) in replies.iter().zip(expected_methods) {
        let reply = reply.downcast_ref::<ResponseReceived>().unwrap();
        assert_eq!(reply.request.url.path(), "/target");
        assert_eq!(reply.request.method, expected);
        assert_eq!(reply.request.headers[header::HOST], authority);
    }
    task.abort();
}

#[tokio::test]
async fn digest_auth_replays_the_body_and_never_uses_credentials_on_another_origin() {
    use digest_auth::{AlgorithmType, AuthorizationHeader, Qop};

    async fn authenticated(request: axum::extract::Request) -> axum::response::Response {
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, 1024).await.unwrap();
        assert_eq!(body, r#"{"value":"body"}"#);
        let challenge = |nonce, stale| {
            let h = format!(
                "Basic realm=\"basic\", Digest realm=\"local, zone\", nonce=\"{nonce}\", algorithm=SHA-256, qop=\"auth-int\", stale={stale}"
            );
            (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, h)]).into_response()
        };
        let Some(auth) = parts.headers.get(header::AUTHORIZATION) else {
            return challenge("first", false);
        };
        let auth = AuthorizationHeader::parse(auth.to_str().unwrap()).unwrap();
        assert_eq!(auth.algorithm.algo, AlgorithmType::SHA2_256);
        assert_eq!(auth.username, "local-user");
        assert_eq!(auth.realm, "local, zone");
        assert_eq!(auth.qop, Some(Qop::AUTH_INT));
        assert_eq!(auth.uri, parts.uri.path_and_query().unwrap().as_str());
        assert_eq!(auth.nc, 1);

        let hash = |bytes: &[u8]| {
            use std::fmt::Write as _;
            let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
            let mut hex = String::with_capacity(64);
            for byte in digest.as_ref() {
                write!(hex, "{byte:02x}").unwrap();
            }
            hex
        };
        let entity = hash(&body);
        let h1 = hash(b"local-user:local, zone:local-key");
        let h2 = hash(format!("POST:{}:{entity}", auth.uri).as_bytes());
        let nonce = &auth.nonce;
        let cnonce = auth.cnonce.unwrap();
        let expected = hash(format!("{h1}:{nonce}:00000001:{cnonce}:auth-int:{h2}").as_bytes());
        assert_eq!(auth.response, expected);
        match nonce.as_str() {
            "first" => challenge("fresh", true),
            "fresh" => (StatusCode::OK, "validated").into_response(),
            _ => panic!("unexpected nonce"),
        }
    }

    let (other_origin, other_server) = serve(Router::new().route(
        "/challenge",
        get(|headers: HeaderMap| async move {
            assert!(!headers.contains_key(header::AUTHORIZATION));
            (
                StatusCode::UNAUTHORIZED,
                [(
                    header::WWW_AUTHENTICATE,
                    r#"Digest realm="other", nonce="fresh", qop="auth""#,
                )],
            )
        }),
    ))
    .await;
    let (base, server) = serve(Router::new().route("/digest", any(authenticated)).route(
        "/redirect",
        get(move || async move {
            (
                StatusCode::FOUND,
                [(header::LOCATION, format!("{other_origin}/challenge"))],
            )
        }),
    ))
    .await;
    let factory = Factory::new().unwrap();
    factory.fake(|_| None);
    let request = || {
        factory
            .pending_request()
            .with_digest_auth("local-user", "local-key")
    };
    let response = request()
        .max_response_bytes(32)
        .post(
            &format!("{base}/digest?key=a%20b"),
            &json!({"value": "body"}),
        )
        .await
        .unwrap();
    assert_eq!(response.body().unwrap().as_ref(), b"validated");
    let recorded = factory.recorded();
    assert_eq!(recorded.len(), 3);
    assert!(!recorded[0].0.headers.contains_key(header::AUTHORIZATION));
    assert!(recorded[1].0.headers[header::AUTHORIZATION].is_sensitive());
    assert!(recorded[2].0.headers[header::AUTHORIZATION].is_sensitive());
    assert!(
        request()
            .get(&format!("{base}/redirect"))
            .await
            .unwrap()
            .unauthorized()
    );
    factory.assert_sent_count(5);
    for task in [server, other_server] {
        task.abort();
    }
}

#[tokio::test]
async fn expands_uri_templates_before_parsing_the_outgoing_url() {
    let (origin, server) = serve(Router::new().route(
        "/{*path}",
        get(|request: axum::extract::Request| async move { request.uri().to_string() }),
    ))
    .await;
    let factory = Factory::new().unwrap();
    let parameters =
        |value| serde_json::from_value::<serde_json::Map<String, Value>>(value).unwrap();
    let request = factory.with_url_parameters(parameters(json!({
        "endpoint": origin, "path": "a/b", "search": "中文", "tags": ["a b", "c"],
        "filters": {"empty":"", "sort":"a:b"}, "absent": null, "unused": {"nested": ["valid JSON"]},
    })));
    let response = request
        .get("{+endpoint}/files/{path}{?search,tags*,filters*,absent}")
        .await
        .unwrap();
    assert_eq!(
        response.body().unwrap().as_ref(),
        b"/files/a%2Fb?search=%E4%B8%AD%E6%96%87&tags=a%20b&tags=c&empty=&sort=a%3Ab"
    );

    let nested = factory
        .pending_request()
        .base_url(&origin)
        .with_url_parameters(parameters(json!({
            "filters": {"range": {"from": 1, "to": 5}, "flags": [true, false]},
        })))
        .get("/files{?filters*}")
        .await
        .unwrap();
    assert_eq!(
        nested.body().unwrap().as_ref(),
        b"/files?range%5Bfrom%5D=1&range%5Bto%5D=5&flags%5B0%5D=1&flags%5B1%5D=0"
    );

    let relative = factory
        .pending_request()
        .base_url("{+endpoint}/api/{version}")
        .with_url_parameters(parameters(json!({"endpoint":origin,"version":"old"})))
        .with_url_parameters(parameters(json!({"version":"v2","search":"ignored"})))
        .with_query_parameters([("actual".to_owned(), "x y".to_owned())])
        .get("/folders{?search}")
        .await
        .unwrap();
    assert_eq!(
        relative.body().unwrap().as_ref(),
        b"/api/v2/folders?actual=x%20y"
    );

    let literal = factory
        .get(&format!(
            r#"{origin}/files/{{draft}}.txt?where={{"status":"open"}}"#
        ))
        .await
        .unwrap();
    assert_eq!(
        literal.body().unwrap().as_ref(),
        b"/files/%7Bdraft%7D.txt?where=%7B%22status%22:%22open%22%7D"
    );

    let malformed = factory
        .with_url_parameters(parameters(json!({"endpoint":origin})))
        .get("{+endpoint}/broken/{page")
        .await;
    assert!(matches!(malformed, Err(Error::InvalidUriTemplate)));
    server.abort();
}

#[tokio::test]
async fn selective_stray_allowance_checks_redirects_and_keeps_fake_priority() {
    let (origin, server) = serve(
        Router::new()
            .route("/allowed/live", get(|| async { "local upstream" }))
            .route(
                "/allowed/fake",
                get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "fake should win") }),
            )
            .route(
                "/allowed/redirect",
                get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/blocked")]) }),
            )
            .route(
                "/blocked",
                get(|| async { "only reached after prevention is disabled" }),
            ),
    )
    .await;
    let factory = Factory::new().unwrap();
    factory.prevent_stray_requests(true);
    assert!(factory.preventing_stray_requests());
    factory.allow_stray_requests([format!("{origin}/allowed/*")]);
    factory.stub_url(
        format!("{origin}/allowed/fake"),
        Response::new(StatusCode::OK, HeaderMap::new(), b"fake"),
    );

    assert!(factory.is_allowed_request_url(&format!("{origin}/allowed/live")));
    assert!(!factory.is_allowed_request_url(&format!("{origin}/blocked")));
    assert_eq!(
        factory
            .get(&format!("{origin}/allowed/live"))
            .await
            .unwrap()
            .body()
            .unwrap()
            .as_ref(),
        b"local upstream"
    );
    assert_eq!(
        factory
            .get(&format!("{origin}/allowed/fake"))
            .await
            .unwrap()
            .body()
            .unwrap()
            .as_ref(),
        b"fake"
    );
    assert!(matches!(
        factory.get(&format!("{origin}/allowed/redirect")).await,
        Err(Error::StrayRequest)
    ));
    factory.assert_sent_count(3);
    assert!(!Factory::new().unwrap().preventing_stray_requests());

    factory.allow_stray_requests([format!("{origin}/blocked")]);
    assert!(matches!(
        factory.get(&format!("{origin}/allowed/live")).await,
        Err(Error::StrayRequest)
    ));
    assert!(
        factory
            .get(&format!("{origin}/blocked"))
            .await
            .unwrap()
            .ok()
    );
    factory.prevent_stray_requests(false);
    assert!(
        factory
            .get(&format!("{origin}/allowed/live"))
            .await
            .unwrap()
            .ok()
    );
    server.abort();
}

#[tokio::test]
async fn retry_condition_runs_only_when_an_attempt_remains() {
    use openrust::{foundation::Application, http::client};

    let requests = Arc::new(AtomicUsize::new(0));
    let (origin, server) = serve(
        Router::new()
            .route(
                "/",
                get(|State(requests): State<Arc<AtomicUsize>>| async move {
                    requests.fetch_add(1, Ordering::Relaxed);
                    (StatusCode::SERVICE_UNAVAILABLE, "try later")
                }),
            )
            .with_state(requests.clone()),
    )
    .await;
    let factory = Factory::new().unwrap();

    for attempts in [0_usize, 1, 2] {
        requests.store(0, Ordering::Relaxed);
        let conditions = Arc::new(AtomicUsize::new(0));
        let observed = conditions.clone();
        let mut request = factory
            .pending_request()
            .ensure_successful()
            .retry_when(move |error| {
                assert!(matches!(error, Error::Status(response) if response.status() == StatusCode::SERVICE_UNAVAILABLE));
                observed.fetch_add(1, Ordering::Relaxed);
                true
            });
        if attempts > 0 {
            request = request.retry(attempts, Duration::ZERO);
        }
        let result = request.get(&origin).await;
        assert!(matches!(result, Err(Error::Status(response))
            if response.status() == StatusCode::SERVICE_UNAVAILABLE
                && response.text() == "try later"));
        assert_eq!(requests.load(Ordering::Relaxed), attempts.max(1));
        assert_eq!(
            conditions.load(Ordering::Relaxed),
            attempts.saturating_sub(1)
        );
    }

    requests.store(0, Ordering::Relaxed);
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_owned()).create();
    let result = app
        .scope(async {
            client::get(&origin)
                .retry(2, Duration::ZERO)
                .retry_when(|error, attempt| {
                    assert_eq!(attempt, 1);
                    assert_eq!(
                        error.response().unwrap().status(),
                        StatusCode::SERVICE_UNAVAILABLE
                    );
                    true
                })
                .await
        })
        .await;
    assert!(matches!(result, Err(Error::Status(response))
        if response.status() == StatusCode::SERVICE_UNAVAILABLE));
    assert_eq!(requests.load(Ordering::Relaxed), 2);
    server.abort();
}

#[tokio::test]
async fn retry_callback_modifies_the_next_request_and_preserves_changes_on_later_attempts() {
    use std::num::NonZeroUsize;

    let (origin, server) = serve(Router::new().route(
        "/retry",
        any(|request: axum::extract::Request| async move {
            let (parts, body) = request.into_parts();
            assert_eq!(parts.method, Method::POST);
            assert_eq!(
                axum::body::to_bytes(body, 1024).await.unwrap(),
                r#"{"preserve":"body"}"#
            );
            match parts
                .headers
                .get("x-phase")
                .and_then(|value| value.to_str().ok())
            {
                None => StatusCode::UNAUTHORIZED,
                Some("renewed") if !parts.headers.contains_key("x-later") => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
                Some("renewed") => StatusCode::OK,
                _ => StatusCode::BAD_REQUEST,
            }
        }),
    ))
    .await;
    let factory = Factory::new().unwrap();
    factory.fake(|_| None);
    let url = format!("{origin}/retry");
    let body = json!({"preserve":"body"});
    let results = factory
        .pool(NonZeroUsize::MIN, |pool| {
            pool.new_request(|request| {
                request
                    .retry_delays(vec![Duration::ZERO; 2])
                    .retry_when_request(|error, next| {
                        let Error::Status(response) = error else {
                            return Ok(false);
                        };
                        assert_eq!(next.method(), Method::POST);
                        if response.unauthorized() {
                            next.headers_mut()
                                .insert("x-phase", HeaderValue::from_static("renewed"));
                        } else {
                            assert_eq!(next.headers()["x-phase"], "renewed");
                            next.headers_mut()
                                .insert("x-later", HeaderValue::from_static("true"));
                        }
                        Ok(true)
                    })
                    .post(&url, &body)
            });
        })
        .await;
    assert!(results["0"].as_ref().unwrap().ok());
    factory.assert_sent_count(3);

    let denied = factory
        .pending_request()
        .retry(3, Duration::ZERO)
        .retry_when_request(|_, _| Ok(false))
        .post(&url, &body)
        .await;
    assert!(matches!(denied, Err(Error::Status(response)) if response.unauthorized()));
    factory.assert_sent_count(4);

    let failed = factory
        .pending_request()
        .retry(3, Duration::ZERO)
        .retry_when_request(|_, _| Err(Error::Configuration))
        .post(&url, &body)
        .await;
    assert!(matches!(failed, Err(Error::Configuration)));
    factory.assert_sent_count(5);
    server.abort();
}

#[tokio::test]
async fn global_middleware_wraps_each_redirect_and_retry_with_network_transfer_stats() {
    use std::sync::Mutex;
    let calls = Arc::new(AtomicUsize::new(0));
    let pending = calls.clone();
    let (base, server) = serve(
        Router::new()
            .route(
                "/redirect",
                get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/measured")]) }),
            )
            .route(
                "/measured",
                get(move |headers: HeaderMap| {
                    let calls = pending.clone();
                    async move {
                        assert_eq!(headers["x-global"], "present");
                        tokio::time::sleep(Duration::from_millis(8)).await;
                        let status = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            StatusCode::SERVICE_UNAVAILABLE
                        } else {
                            StatusCode::OK
                        };
                        (status, "measured")
                    }
                }),
            ),
    )
    .await;
    let factory = Factory::new().unwrap();
    let phases = Arc::new(Mutex::new(Vec::new()));
    let observed = phases.clone();
    factory.global_middleware(move |request, next| {
        let observed = observed.clone();
        let path = request.url().path().to_owned();
        Box::pin(async move {
            observed.lock().unwrap().push(format!("enter:{path}"));
            let response = next.run(request).await?;
            assert!(response.handler_stats()["total_time"] > 0.0);
            observed.lock().unwrap().push(format!("leave:{path}"));
            Ok(response)
        })
    });
    factory.global_request_middleware(|request| {
        request
            .headers_mut()
            .insert("x-global", HeaderValue::from_static("present"));
        Ok(())
    });
    factory.global_response_middleware(|response| {
        assert!(response.handler_stats()["total_time"] > 0.0);
        Ok(response)
    });
    let observed = phases.clone();
    let response = factory
        .pending_request()
        .with_middleware(move |request, next| {
            let observed = observed.clone();
            Box::pin(async move {
                observed.lock().unwrap().push("local:enter".into());
                let response = next.run(request).await?;
                observed.lock().unwrap().push("local:leave".into());
                Ok(response)
            })
        })
        .with_response_middleware(|response| {
            Ok(Response::new(
                response.status(),
                response.headers().clone(),
                response.body().unwrap().as_ref().to_vec(),
            ))
        })
        .retry(2, Duration::ZERO)
        .get(&format!("{base}/redirect"))
        .await
        .unwrap();
    assert_eq!(response.body().unwrap().as_ref(), b"measured");
    assert!(response.handler_stats()["total_time"] >= 0.008);
    assert_eq!(
        response.handler_stats()["total_time"],
        response
            .transfer_stats
            .as_ref()
            .unwrap()
            .get_transfer_time()
    );
    let expected: Vec<String> = ["/redirect", "/measured", "/redirect", "/measured"]
        .into_iter()
        .flat_map(|path| {
            [
                format!("enter:{path}"),
                "local:enter".into(),
                "local:leave".into(),
                format!("leave:{path}"),
            ]
        })
        .collect();
    assert_eq!(*phases.lock().unwrap(), expected);
    server.abort();
}

#[tokio::test]
async fn global_middleware_is_factory_local_snapshotted_and_runs_on_fakes_and_short_circuits() {
    let factory = Factory::new().unwrap();
    factory.fake(|request| {
        Some(Ok(Response::from_json(
            StatusCode::OK,
            &json!({"header":request.headers().contains_key("x-global")}),
        )
        .unwrap()))
    });
    let before = factory.pending_request();
    factory.global_request_middleware(|request| {
        request
            .headers_mut()
            .insert("x-global", HeaderValue::from_static("present"));
        Ok(())
    });
    let response = before.get("https://fixture.test/before").await.unwrap();
    assert_eq!(response.json::<Value>().unwrap()["header"], false);
    let response = factory
        .clone()
        .get("https://fixture.test/after")
        .await
        .unwrap();
    assert_eq!(response.json::<Value>().unwrap()["header"], true);
    assert_eq!(response.transfer_stats.unwrap().get_transfer_time(), 0.0);
    let response = factory.get("https://fixture.test/fake").await.unwrap();
    assert!(response.handler_stats().is_empty());
    let isolated = Factory::new().unwrap();
    isolated.fake(|request| {
        assert!(!request.headers().contains_key("x-global"));
        Some(Ok(Response::new(
            StatusCode::OK,
            HeaderMap::new(),
            Vec::new(),
        )))
    });
    isolated.get("https://fixture.test/isolated").await.unwrap();
    let short = Factory::new().unwrap();
    short.prevent_stray_requests(true);
    short.global_middleware(|_, _| {
        Box::pin(async {
            Ok(Response::new(
                StatusCode::ACCEPTED,
                HeaderMap::new(),
                b"intercepted",
            ))
        })
    });
    assert_eq!(
        short
            .get("https://fixture.test/no-network")
            .await
            .unwrap()
            .status(),
        StatusCode::ACCEPTED
    );
    assert!(short.recorded().is_empty());
}

#[tokio::test]
async fn global_middleware_observes_failures_and_redacted_events_keep_measured_duration() {
    use openrust::http::client::events::ResponseReceived;
    use std::sync::Mutex;
    let (base, server) = serve(Router::new().route(
        "/slow",
        get(|| async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            "private response"
        }),
    ))
    .await;
    let dispatcher = Arc::new(openrust::events::Dispatcher::new());
    let events = dispatcher.fake(&[]);
    let factory = Factory::new().unwrap().with_dispatcher(dispatcher);
    let failures = Arc::new(Mutex::new(Vec::new()));
    let observed = failures.clone();
    factory.global_middleware(move |request, next| {
        let observed = observed.clone();
        Box::pin(async move {
            let result = next.run(request).await;
            if let Err(error) = &result {
                observed.lock().unwrap().push(error.to_string());
            }
            result
        })
    });
    let response = factory
        .pending_request()
        .redact_payload()
        .get(&format!("{base}/slow?secret=hidden"))
        .await
        .unwrap();
    assert!(response.handler_stats()["total_time"] >= 0.03);
    let events = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    let event = events[0].downcast_ref::<ResponseReceived>().unwrap();
    assert!(event.request.url.query().is_none());
    assert!(event.response.body().unwrap().as_ref().is_empty());
    assert_eq!(
        event.response.handler_stats()["total_time"],
        response.handler_stats()["total_time"]
    );
    assert!(matches!(
        factory
            .pending_request()
            .timeout(Duration::from_millis(1))
            .get(&format!("{base}/slow"))
            .await,
        Err(Error::Timeout)
    ));
    // Transport timeout and connection failures both return through the middleware continuation.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let broken = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        drop(stream);
    });
    assert!(matches!(
        factory.get(&format!("http://{address}/broken")).await,
        Err(Error::Connection(_))
    ));
    assert_eq!(failures.lock().unwrap().len(), 2);
    broken.await.unwrap();
    server.abort();
}

#[tokio::test]
async fn redacted_urls_preserve_network_and_fake_targets_and_hide_diagnostics() {
    use openrust::http::client::events::{ConnectionFailed, RequestSending, ResponseReceived};

    let (base, server) = serve(
        Router::new()
            .route(
                "/hidden-start",
                get(|| async {
                    axum::response::Redirect::temporary("/hidden-final?hidden-query=second")
                }),
            )
            .route(
                "/hidden-final",
                get(|uri: http::Uri| async move {
                    assert_eq!(uri.query(), Some("hidden-query=second"));
                    (StatusCode::BAD_REQUEST, "fixture response")
                }),
            ),
    )
    .await;
    let dispatcher = Arc::new(openrust::events::Dispatcher::new());
    let events = dispatcher.fake(&[]);
    let factory = Factory::new().unwrap().with_dispatcher(dispatcher);
    factory.fake(|_| None);
    let pending = factory
        .pending_request()
        .base_url(format!("{base}/hidden-base"))
        .redact_url();
    assert!(format!("{pending:?}").contains(&base));
    assert!(!format!("{pending:?}").contains("hidden-base"));
    let response = pending
        .get(&format!(
            "{base}/hidden-start?hidden-query=first#hidden-fragment"
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let origin = format!("{base}/");
    assert_ne!(response.url(), origin);
    assert!(response.url().starts_with(&origin));
    let sending = events.dispatched(r"OpenRust\Http\Client\Events\RequestSending");
    assert_eq!(sending.len(), 2);
    for event in sending {
        let event = event.downcast_ref::<RequestSending>().unwrap();
        assert_eq!(event.request.url.as_str(), origin);
        assert_eq!(event.request.diagnostic_data(), json!([]));
    }
    let received = events.dispatched(r"OpenRust\Http\Client\Events\ResponseReceived");
    assert_eq!(received.len(), 1);
    let event = received[0].downcast_ref::<ResponseReceived>().unwrap();
    assert_eq!(event.request.url.as_str(), origin);
    assert_eq!(event.response.url(), origin);
    assert!(
        event
            .response
            .transfer_stats
            .as_ref()
            .unwrap()
            .network_duration()
            .is_some()
    );
    assert!(factory.recorded().iter().all(|(request, response)| {
        request.url.as_str() == origin
            && response
                .as_ref()
                .is_some_and(|response| response.url() == origin)
    }));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let broken = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        drop(stream);
    });
    let error = factory
        .pending_request()
        .redact_url()
        .get(&format!("http://{address}/hidden-error"))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Connection(_)));
    let failed = events.dispatched(r"OpenRust\Http\Client\Events\ConnectionFailed");
    let event = failed[0].downcast_ref::<ConnectionFailed>().unwrap();
    assert_eq!(event.request.url.as_str(), format!("http://{address}/"));
    broken.await.unwrap();

    factory.fake(|request| {
        assert_eq!(request.url().path(), "/hidden-fake");
        assert_eq!(request.url().query(), Some("hidden-query=fake"));
        Some(Ok(Response::new(
            StatusCode::OK,
            HeaderMap::new(),
            Vec::new(),
        )))
    });
    factory
        .pending_request()
        .redact_url()
        .get("https://fixture.test/hidden-fake?hidden-query=fake")
        .await
        .unwrap();
    assert_eq!(
        factory.recorded().last().unwrap().0.url.as_str(),
        "https://fixture.test/"
    );
    server.abort();
}

#[tokio::test]
async fn handler_stats_include_network_response_body_reads() {
    let (base, server) = serve(Router::new().route(
        "/body",
        get(|| async {
            axum::body::Body::from_stream(futures_util::stream::unfold(0, |index| async move {
                if index == 2 {
                    return None;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
                Some((
                    Ok::<_, std::io::Error>(axum::body::Bytes::from_static(b"a")),
                    index + 1,
                ))
            }))
        }),
    ))
    .await;
    let response = Factory::new()
        .unwrap()
        .get(&format!("{base}/body"))
        .await
        .unwrap();
    assert_eq!(response.body().unwrap().as_ref(), b"aa");
    assert!(response.handler_stats()["total_time"] >= 0.02);
    server.abort();
}

#[tokio::test]
async fn reference_header_replacement_preserves_other_keys_multi_values_and_sink_failures() {
    async fn echo(headers: HeaderMap) -> String {
        serde_json::json!({
            "keep": headers.get("x-keep").unwrap().to_str().unwrap(),
            "replace": headers.get_all("x-replace").iter().map(|v| v.to_str().unwrap()).collect::<Vec<_>>(),
            "type": headers.get("content-type").map(|v| v.to_str().unwrap())
        }).to_string()
    }
    let (origin, task) = serve(Router::new().route("/", any(echo))).await;
    let factory = Factory::new().unwrap();
    let mut initial = HeaderMap::new();
    initial.insert("x-keep", HeaderValue::from_static("keep"));
    initial.append("x-replace", HeaderValue::from_static("old"));
    let mut replacement = HeaderMap::new();
    replacement.append("x-replace", HeaderValue::from_static("one"));
    replacement.append("x-replace", HeaderValue::from_static("two"));
    let output = tempfile::tempdir().unwrap();
    let file = output.path().join("response.json");
    let response = factory
        .pending_request()
        .with_headers(initial)
        .replace_headers(replacement)
        .content_type(HeaderValue::from_static("text/plain"))
        .sink(&file)
        .get(&origin)
        .await
        .unwrap();
    let body: Value = response.json().unwrap();
    assert_eq!(body["keep"], "keep");
    assert_eq!(body["replace"], json!(["one", "two"]));
    assert_eq!(body["type"], "text/plain");
    assert_eq!(
        std::fs::read(file).unwrap(),
        response.body().unwrap().as_ref()
    );
    assert!(matches!(
        factory
            .pending_request()
            .with_header(
                http::HeaderName::from_static("x-keep"),
                HeaderValue::from_static("keep")
            )
            .sink(output.path().join("missing/out"))
            .get(&origin)
            .await,
        Err(Error::Sink(_))
    ));
    task.abort();
}

#[tokio::test]
async fn multipart_accepts_ordered_descriptors_and_rejects_invalid_values() {
    use openrust::http::client::{RecordedMultipartField, RecordedRequestDataSource};

    async fn echo(body: axum::body::Bytes) -> axum::body::Bytes {
        body
    }
    let (url, task) = serve(Router::new().route("/", any(echo))).await;
    let factory = Factory::new().unwrap();
    factory.fake(|_| None);
    let data = json!([
        {"name": "dup", "contents": "first"},
        {"name": "dup", "contents": "last"},
        {"name": "file", "contents": "ascii", "filename": "input/sample.txt", "headers": {"X-Part": "observed"}},
        {"name": "logical", "contents": true, "headers": {"Content-Disposition": "form-data; name=\"wire\""}},
        {"name": "number", "contents": 42},
        {"name": "false", "contents": false}
    ]);
    let response = factory
        .pending_request()
        .as_multipart()
        .post(&url, &data)
        .await
        .unwrap();
    let body = String::from_utf8(response.body().unwrap().to_vec()).unwrap();
    assert!(body.find("\r\n\r\nfirst\r\n").unwrap() < body.find("\r\n\r\nlast\r\n").unwrap());
    assert!(body.contains("name=\"file\"; filename=\"sample.txt\""));
    assert!(body.contains("content-length: 5\r\n"));
    assert!(body.contains("content-type: text/plain\r\n"));
    assert!(body.contains("x-part: observed\r\n"));
    assert!(body.contains("name=\"wire\""));
    assert!(!body.contains("name=\"logical\""));
    let recorded = factory.recorded();
    let Some(RecordedRequestDataSource::Multipart(order)) = &recorded[0].0.diagnostic_source else {
        panic!("multipart 快照缺少字段顺序");
    };
    assert_eq!(
        order.as_ref(),
        ["dup", "file", "logical", "number", "false"]
    );
    let fields = recorded[0].0.multipart.as_ref().unwrap();
    for (name, expected) in [
        ("dup", json!("last")),
        ("logical", json!(true)),
        ("number", json!(42)),
        ("false", json!(false)),
    ] {
        assert!(
            matches!(&fields[name], RecordedMultipartField::Value(value) if value == &expected)
        );
    }

    let mixed =
        json!({"zeta": "first", "outer": {"name": "renamed", "contents": 2}, "alpha": null});
    let response = factory
        .pending_request()
        .as_multipart()
        .post(&url, &mixed)
        .await
        .unwrap();
    let body = String::from_utf8(response.body().unwrap().to_vec()).unwrap();
    let order =
        ["zeta", "renamed", "alpha"].map(|name| body.find(&format!("name=\"{name}\"")).unwrap());
    assert!(order[0] < order[1] && order[1] < order[2]);
    assert!(body.contains("name=\"alpha\"\r\n\r\n\r\n"));

    let response = factory
        .pending_request()
        .as_multipart()
        .post(&url, &json!([]))
        .await
        .unwrap();
    let recorded = factory.recorded();
    let boundary = recorded[2].0.headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .split_once("boundary=")
        .unwrap()
        .1;
    assert_eq!(
        response.body().unwrap().as_ref(),
        format!("--{boundary}--\r\n").as_bytes()
    );

    for invalid in [
        json!([{"name": "null", "contents": null}]),
        json!([{"name": 0, "contents": "body"}]),
        json!([{"name": "file", "contents": "body", "filename": 42}]),
        json!(["unlabelled"]),
        json!([{"name": "list", "contents": [1, 2]}]),
        json!({"object": {"contents": "missing name"}}),
        json!([{"name": "bad", "contents": "body", "headers": {"x-test": "line\n"}}]),
    ] {
        assert!(matches!(
            factory
                .pending_request()
                .as_multipart()
                .post(&url, &invalid)
                .await,
            Err(Error::InvalidRequest)
        ));
    }
    assert_eq!(factory.recorded().len(), 3);
    task.abort();
}

#[tokio::test]
async fn multipart_sends_php_float_spelling_and_records_the_original_values() {
    use openrust::http::client::RecordedMultipartField;

    async fn echo(body: axum::body::Bytes) -> axum::body::Bytes {
        body
    }
    let (url, task) = serve(Router::new().route("/", any(echo))).await;
    let factory = Factory::new().unwrap();
    factory.fake(|_| None);
    let cases = [
        ("zero", 0.0, "0"),
        ("negative-zero", -0.0, "-0"),
        ("whole", 1.0, "1"),
        ("fixed-small", 1e-4, "0.0001"),
        ("scientific-small", 1e-5, "1.0E-5"),
        ("fixed-large", 1e13, "10000000000000"),
        ("scientific-large", 1e14, "1.0E+14"),
        ("rounded-large", 9.999_999_999_999_999e13, "1.0E+14"),
        ("rounded-small", 9.999_999_999_999_999e-5, "0.0001"),
        ("rounded", 1.234_567_890_123_456_7, "1.2345678901235"),
        ("max", f64::MAX, "1.7976931348623E+308"),
        ("subnormal", f64::from_bits(1), "4.9406564584125E-324"),
    ];
    let ordinary = Value::Object(
        cases
            .iter()
            .map(|&(name, value, _)| (name.into(), json!(value)))
            .collect(),
    );
    let preformatted = Value::Array(
        cases
            .iter()
            .map(|&(name, value, _)| json!({"name": name, "contents": value}))
            .collect(),
    );
    for data in [ordinary, preformatted] {
        let response = factory
            .pending_request()
            .as_multipart()
            .post(&url, &data)
            .await
            .unwrap();
        let body = String::from_utf8(response.body().unwrap().to_vec()).unwrap();
        let requests = factory.recorded();
        let fields = requests.last().unwrap().0.multipart.as_ref().unwrap();
        for (name, value, wire) in cases {
            assert!(
                body.contains(&format!(
                    "name=\"{name}\"\r\ncontent-length: {}\r\n\r\n{wire}\r\n",
                    wire.len()
                )),
                "{name} 的发送内容不匹配"
            );
            assert!(matches!(
                &fields[name],
                RecordedMultipartField::Value(number)
                    if number.as_f64().map(f64::to_bits) == Some(value.to_bits())
            ));
        }
    }
    task.abort();
}

#[tokio::test]
async fn multipart_redirect_limits_and_invalid_header_state_use_the_real_transport() {
    use openrust::http::client::RecordedMultipartField;

    async fn echo(request: axum::extract::Request) -> impl IntoResponse {
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, 65536).await.unwrap();
        json!({"type":parts.headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),"body":String::from_utf8_lossy(&body)}).to_string()
    }
    let (base, task) = serve(Router::new().route("/echo", any(echo)).route(
        "/redirect",
        get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/echo")]) }),
    ))
    .await;
    let factory = Factory::new().unwrap();
    let body: Value = factory
        .pending_request()
        .as_multipart()
        .post(&format!("{base}/echo"), &json!({"title":"value"}))
        .await
        .unwrap()
        .json()
        .unwrap();
    assert!(
        body["type"]
            .as_str()
            .unwrap()
            .starts_with("multipart/form-data; boundary=")
    );
    assert!(
        body["body"]
            .as_str()
            .unwrap()
            .contains("name=\"title\"\r\ncontent-length: 5\r\n\r\nvalue")
    );
    factory.fake(|_| None);
    let polls = Arc::new(AtomicUsize::new(0));
    let stream = futures_util::stream::once({
        let polls = Arc::clone(&polls);
        async move {
            polls.fetch_add(1, Ordering::Relaxed);
            Ok::<_, std::io::Error>("stream-content")
        }
    });
    let observed_before_sending = Arc::clone(&polls);
    let body: Value = factory
        .pending_request()
        .attach("stream", Part::stream(reqwest::Body::wrap_stream(stream)))
        .before_sending(move |_| {
            assert_eq!(observed_before_sending.load(Ordering::Relaxed), 0);
            Ok(())
        })
        .send(Method::POST, &format!("{base}/echo"))
        .await
        .unwrap()
        .json()
        .unwrap();
    assert!(body["body"].as_str().unwrap().contains("stream-content"));
    assert_eq!(polls.load(Ordering::Relaxed), 1);
    let requests = factory.recorded();
    let recorded = &requests.last().unwrap().0;
    assert!(matches!(
        recorded.multipart.as_ref().unwrap()["stream"],
        RecordedMultipartField::Attachment {
            filename: None,
            length: None,
            ..
        }
    ));
    assert!(recorded.body.is_none());
    assert!(matches!(
        factory
            .pending_request()
            .max_redirects(0)
            .get(&format!("{base}/redirect"))
            .await,
        Err(Error::RedirectLimit)
    ));
    assert!(matches!(
        factory
            .pending_request()
            .with_token("invalid\nvalue")
            .replace_headers(HeaderMap::new())
            .get(&base)
            .await,
        Err(Error::InvalidRequest)
    ));
    task.abort();
}

#[tokio::test]
async fn multipart_replays_buffered_and_file_parts_on_redirect_and_retry() {
    type Upload = (Method, String, HeaderMap, axum::body::Bytes);

    async fn capture(
        State(uploads): State<Arc<std::sync::Mutex<Vec<Upload>>>>,
        request: axum::extract::Request,
    ) -> impl IntoResponse {
        let (parts, body) = request.into_parts();
        let body = axum::body::to_bytes(body, 256 * 1024).await.unwrap();
        let path = parts.uri.path().to_owned();
        let status = match path.as_str() {
            "/redirect307" => StatusCode::TEMPORARY_REDIRECT,
            "/redirect308" => StatusCode::PERMANENT_REDIRECT,
            "/retry" if !parts.headers.contains_key("x-retry") => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::OK,
        };
        uploads
            .lock()
            .unwrap()
            .push((parts.method, path, parts.headers, body));
        (status, [(header::LOCATION, "/target")])
    }

    let uploads = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (base, task) = serve(
        Router::new()
            .route("/{path}", any(capture))
            .with_state(Arc::clone(&uploads)),
    )
    .await;
    let factory = Factory::new().unwrap();
    let files = tempfile::tempdir().unwrap();
    let path = files.path().join("upload.txt");
    let contents = format!("start-{}-end", "0123456789".repeat(7000));
    std::fs::write(&path, &contents).unwrap();
    let multipart = || async {
        factory
            .pending_request()
            .attach_body(
                "document",
                "attachment",
                Some("file.txt"),
                HeaderMap::new(),
                None,
            )
            .attach("native", Part::text("native-part"))
            .attach_file("file", &path)
            .await
            .unwrap()
            .attach("native_file", Part::file(&path).await.unwrap())
    };
    assert!(matches!(
        factory.pending_request().attach_file("missing", path.with_extension("missing")).await,
        Err(Error::Attachment(error)) if error.kind() == std::io::ErrorKind::NotFound
    ));
    assert!(matches!(
        factory.pending_request().attach_file("directory", files.path()).await,
        Err(Error::Attachment(error)) if error.kind() == std::io::ErrorKind::InvalidInput
    ));
    let data = json!({"title":"original"});
    for status in [307, 308] {
        assert!(
            multipart()
                .await
                .post(&format!("{base}/redirect{status}"), &data)
                .await
                .unwrap()
                .ok()
        );
    }
    let original_path = path.clone();
    assert!(
        multipart()
            .await
            .retry(2, Duration::ZERO)
            .retry_when_request(move |error, request| {
                assert!(matches!(error, Error::Status(response) if response.status() == StatusCode::UNPROCESSABLE_ENTITY));
                std::fs::rename(&original_path, original_path.with_extension("moved")).unwrap();
                std::fs::write(&original_path, b"replacement").unwrap();
                request.headers_mut().insert("x-retry", HeaderValue::from_static("yes"));
                Ok(true)
            })
            .post(&format!("{base}/retry"), &data)
            .await
            .unwrap()
            .ok()
    );
    let stream = futures_util::stream::once(async { Ok::<_, std::io::Error>("one shot") });
    assert!(matches!(
        factory
            .pending_request()
            .attach_body(
                "stream",
                reqwest::Body::wrap_stream(stream),
                None,
                HeaderMap::new(),
                None
            )
            .retry(2, Duration::ZERO)
            .post(&format!("{base}/retry"), &data)
            .await,
        Err(Error::UnreplayableRequest)
    ));
    let uploads = uploads.lock().unwrap();
    assert_eq!(
        uploads
            .iter()
            .map(|item| item.1.as_str())
            .collect::<Vec<_>>(),
        [
            "/redirect307",
            "/target",
            "/redirect308",
            "/target",
            "/retry",
            "/retry"
        ]
    );
    for attempt in uploads.as_chunks::<2>().0.iter() {
        let first = &attempt[0];
        let second = &attempt[1];
        assert_eq!(first.0, Method::POST);
        assert_eq!(second.0, Method::POST);
        assert_eq!(
            first.2[header::CONTENT_TYPE],
            second.2[header::CONTENT_TYPE]
        );
        assert_eq!(
            first.2[header::CONTENT_LENGTH],
            second.2[header::CONTENT_LENGTH]
        );
        assert_eq!(first.3, second.3);
        let body = std::str::from_utf8(&first.3).unwrap();
        assert!(body.contains("name=\"title\"\r\ncontent-length: 8\r\n\r\noriginal"));
        assert!(body.contains("filename=\"file.txt\"\r\n\r\nattachment"));
        assert!(body.contains("name=\"native\"\r\n\r\nnative-part"));
        assert!(body.contains("name=\"file\"; filename=\"upload.txt\""));
        assert!(body.contains("name=\"native_file\"; filename=\"upload.txt\""));
        assert_eq!(body.matches(&contents).count(), 2);
    }
    assert!(!uploads[4].2.contains_key("x-retry"));
    assert_eq!(uploads[5].2["x-retry"], "yes");
    task.abort();
}
