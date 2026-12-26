use std::{path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{
        http::{Kernel as _, Middleware},
        session::Session as _,
        support::Responsable,
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{
        Body, BorrowedNext, FromRequest, FromRequestParts, HttpError, HttpFuture, Json, Request,
        RequestParts, Response, StatusCode,
    },
    routing::{Params, Router, RoutingError, debug_handler},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::{Value, json};

#[derive(Clone)]
struct Project(String);

impl FromRequestParts for Project {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        let name = parts
            .headers
            .get("x-project")
            .and_then(|header| header.to_str().ok())
            .filter(|name| !name.is_empty())
            .ok_or(HttpError::InvalidRequest)?;
        let project = Self(name.to_owned());
        parts.extensions.insert(project.clone());
        Ok(project)
    }
}

struct ProjectPath(String);

impl FromRequestParts for ProjectPath {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        let project = parts
            .extensions
            .get::<Project>()
            .ok_or(HttpError::InvalidRequest)?;
        Ok(Self(format!("{}:{}", project.0, parts.uri.path())))
    }
}

struct Message(String);

impl FromRequest for Message {
    const VALIDATES: bool = true;

    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        if request.extensions().get::<Project>().is_none() {
            return Err(HttpError::InvalidRequest);
        }
        let body = request.body_bytes().await?;
        let message = std::str::from_utf8(&body).map_err(|_| HttpError::InvalidRequest)?;
        if message.is_empty() {
            return Err(HttpError::InvalidRequest);
        }
        Ok(Self(message.to_owned()))
    }
}

#[debug_handler]
async fn store(
    Project(project): Project,
    ProjectPath(path): ProjectPath,
    Params(id): Params<u32>,
    Message(message): Message,
) -> Json<Value> {
    Json(json!({"project": project, "path": path, "id": id, "message": message}))
}

async fn store_json(Project(project): Project, Json(data): Json<Value>) -> Json<Value> {
    Json(json!({"project": project, "data": data}))
}

#[debug_handler]
async fn own_input(
    Project(project): Project,
    Params(id): Params<u32>,
    mut request: Request,
) -> Result<Json<Value>, HttpError> {
    let extension = request.extensions().get::<Project>().unwrap().0.clone();
    let value = request.input("message").await?;
    let route = request.route_name();
    let json = Json(
        json!({"project":project, "extension":extension, "id":id, "route":route, "message":value}),
    );
    request.parts_mut().headers.remove("x-project");
    Ok(json)
}

#[debug_handler]
async fn own_stream(mut request: Request) -> Result<Json<Value>, HttpError> {
    use futures_util::TryStreamExt as _;
    let stream = request.take_streaming_body()?;
    let chunks: Vec<_> = stream.try_collect().await?;
    assert!(request.take_streaming_body().is_err());
    Ok(Json(json!(chunks.concat())))
}

#[tokio::test]
async fn axum_get_form_reads_the_query_without_polling_the_body() {
    use std::sync::atomic::{AtomicBool, Ordering};

    #[derive(serde::Deserialize)]
    struct Search {
        term: String,
    }

    #[debug_handler]
    async fn search(axum::Form(search): axum::Form<Search>) -> String {
        search.term
    }

    let mut fixture = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/search-form", search);
            Ok(())
        }))
    })
    .unwrap();
    let polled = Arc::new(AtomicBool::new(false));
    let body_polled = polled.clone();
    let body = Body::from_stream(futures_util::stream::once(async move {
        body_polled.store(true, Ordering::Relaxed);
        Ok::<_, std::io::Error>("term=from-body")
    }));
    let request = http::Request::get("/api/search-form?term=hello+world")
        .body(body)
        .unwrap();
    fixture
        .call(request)
        .await
        .unwrap()
        .assert_ok()
        .assert_content("hello world");
    assert!(!polled.load(Ordering::Relaxed));

    fixture
        .get("/api/search-form?other=value")
        .await
        .unwrap()
        .assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn direct_axum_raw_form_preserves_query_and_form_encoding() {
    use axum::extract::{RawForm, RawQuery};

    #[debug_handler]
    async fn raw(RawQuery(query): RawQuery, RawForm(form): RawForm) -> Json<Value> {
        Json(json!({"query": query, "form": std::str::from_utf8(&form).unwrap()}))
    }

    let mut fixture = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/raw-form", raw);
            router.post("/raw-form", raw);
            Ok(())
        }))
    })
    .unwrap();
    let encoded = "term=a%2Bb&term=hello+world";
    let get = http::Request::get(format!("/api/raw-form?{encoded}"))
        .body(Body::from("unused"))
        .unwrap();
    fixture
        .call(get)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({
            "query": encoded,
            "form": encoded,
        }));
    fixture
        .get("/api/raw-form")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({
            "query": null,
            "form": "",
        }));

    let post = http::Request::post("/api/raw-form?other=%2B")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(encoded))
        .unwrap();
    fixture
        .call(post)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({
            "query": "other=%2B",
            "form": encoded,
        }));

    let invalid = http::Request::post("/api/raw-form")
        .header("content-type", "text/plain")
        .body(Body::from(encoded))
        .unwrap();
    fixture
        .call(invalid)
        .await
        .unwrap()
        .assert_status(StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

struct AfterOwnedRequest;

impl Middleware for AfterOwnedRequest {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let mut response = next.run(request).await;
            if response.status() == StatusCode::OK {
                assert_eq!(request.try_header("x-project")?, Some("docs"));
                assert_eq!(request.input("message").await?, Some(json!("hello")));
                response = response.header(
                    http::HeaderName::from_static("x-after-owned"),
                    http::HeaderValue::from_static("true"),
                );
            }
            Ok(response)
        })
    }
}

#[derive(serde::Deserialize)]
struct AxumCount {
    count: u32,
}

#[debug_handler]
async fn axum_query(
    Project(project): Project,
    Params(id): Params<u32>,
    axum::extract::Query(input): axum::extract::Query<AxumCount>,
) -> impl Responsable {
    Json(json!({"project": project, "id": id, "count": input.count}))
}

#[debug_handler]
async fn axum_form(
    Params(id): Params<u32>,
    axum::Form(input): axum::Form<AxumCount>,
) -> Json<Value> {
    Json(json!({"id": id, "count": input.count}))
}

#[debug_handler]
async fn axum_json(
    Params(id): Params<u32>,
    axum::Json(input): axum::Json<AxumCount>,
) -> Json<Value> {
    Json(json!({"id": id, "count": input.count}))
}

fn normalizes_on_read(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move {
        request.transform_input(|fields| {
            if let Some(Value::String(note)) = fields.get_mut("note") {
                note.push('!');
            } else {
                fields.insert("note".to_owned(), json!("default"));
            }
        });
        let first = request.input(Some("note")).await?;
        let again = request.input(Some("note")).await?;
        let query = request.query("note")?;
        request.transform_input(|fields| {
            if let Some(Value::String(note)) = fields.get_mut("note") {
                note.push('?');
            }
        });
        let last = request.input(Some("note")).await?;
        let query_last = request.query("note")?;
        let raw =
            if request.try_header("content-type")? == Some("application/x-www-form-urlencoded") {
                request.raw_form_fields().await?["note"].clone()
            } else {
                let bytes = request.body_bytes().await?;
                serde_json::from_slice::<Value>(&bytes).unwrap()["note"].clone()
            };
        Ok(Json(json!({
            "first": first, "again": again, "last": last, "query": query,
            "query_last": query_last, "raw": raw
        })))
    })
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router
        .post("/messages/{id}", store)
        .middleware_name("precognitive");
    router.post("/messages-json", store_json);
    router.get("/axum/{id}", axum_query);
    router.post("/axum/{id}/form", axum_form);
    router.post("/axum/{id}/json", axum_json);
    router.post("/ignore-input", || "untouched");
    router.post("/normalize-on-read", normalizes_on_read);
    router
        .post("/owned/{id}", own_input)
        .name("owned.input")
        .middleware(Arc::new(AfterOwnedRequest) as Arc<dyn Middleware>);
    router.post("/owned-stream", own_stream).streaming_body(15);
    Ok(())
}

fn app(root: &Path) -> Application {
    Application::configure_at(root.to_path_buf())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale":"en", "request_body_limit": 32}),
            )]
            .into())
        })
        .with_route_files(Routing::default().api(routes))
        .create()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

#[tokio::test]
async fn custom_extractors_run_in_order_on_real_http_requests() {
    let root = tempfile::tempdir().unwrap();
    let mut kernel = Kernel::new(app(root.path()));
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::new();
    let post = || client.post(format!("{origin}/api/messages/42"));

    let first = post().header("x-project", "docs").body("hello").send();
    let second = post().header("x-project", "tests").body("world").send();
    let (first, second) = tokio::join!(first, second);
    for (result, project, message) in [(first, "docs", "hello"), (second, "tests", "world")] {
        let response = result.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"project": project, "path": format!("{project}:/api/messages/42"),
                "id": 42, "message": message}),
        );
    }

    let ignored = client
        .post(format!("{origin}/api/ignore-input"))
        .header("content-type", "application/json")
        .body(r#"{"broken":"#)
        .send()
        .await
        .unwrap();
    assert_eq!(ignored.status(), StatusCode::OK);
    assert_eq!(ignored.text().await.unwrap(), "untouched");

    for (content_type, body) in [
        ("application/json", r#"{"note":"  Body  "}"#),
        ("application/x-www-form-urlencoded", "note=++Body++"),
    ] {
        let response = client
            .post(format!("{origin}/api/normalize-on-read?note=++Query++"))
            .header("content-type", content_type)
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({
                "first": "Body!", "again": "Body!", "last": "Body!?", "query": "Query!",
                "query_last": "Query!?", "raw": "  Body  "
            })
        );
    }

    let empty = client
        .post(format!("{origin}/api/normalize-on-read"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body("")
        .send()
        .await
        .unwrap();
    assert_eq!(empty.status(), StatusCode::OK);
    assert_eq!(
        empty.json::<Value>().await.unwrap(),
        json!({
            "first": "default", "again": "default", "last": "default?", "query": "default",
            "query_last": "default?", "raw": null
        })
    );

    let axum_route = format!("{origin}/api/axum/42");
    let response = client
        .get(format!("{axum_route}?count=7"))
        .header("x-project", "external")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"id": 42, "count": 7, "project": "external"})
    );
    let response = client
        .get(format!("{axum_route}?count=bad"))
        .header("x-project", "external")
        .header("accept", "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        response.headers()["content-type"],
        "text/plain; charset=utf-8"
    );
    assert!(
        response
            .text()
            .await
            .unwrap()
            .starts_with("Failed to deserialize query string:")
    );

    for (suffix, media_type, body, status) in [
        (
            "form",
            "application/x-www-form-urlencoded",
            "count=8",
            StatusCode::OK,
        ),
        (
            "form",
            "application/x-www-form-urlencoded",
            "count=bad",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "form",
            "text/plain",
            "count=8",
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        ("json", "application/json", r#"{"count":8}"#, StatusCode::OK),
        (
            "json",
            "application/json",
            r#"{"count":"bad"}"#,
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            "json",
            "application/json",
            r#"{"count":"#,
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = client
            .post(format!("{axum_route}/{suffix}"))
            .header("accept", "application/json")
            .header("content-type", media_type)
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status, "{suffix} {body}");
        if status == StatusCode::OK {
            assert_eq!(
                response.json::<Value>().await.unwrap(),
                json!({"id": 42, "count": 8})
            );
        } else {
            assert_eq!(
                response.headers()["content-type"],
                "text/plain; charset=utf-8",
                "{suffix} {body}"
            );
        }
    }
    let response = client
        .post(format!("{axum_route}/form"))
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("count={}", "8".repeat(33)))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(response.headers()["content-type"], "application/json");

    let response = post().body("missing header").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = post()
        .header("x-project", "docs")
        .body(vec![0xff])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = post()
        .header("x-project", "docs")
        .body("x".repeat(33))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let response = post()
        .header("x-project", "docs")
        .header("precognition", "true")
        .body("hello")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.headers()["precognition-success"], "true");
    let response = post()
        .header("x-project", "docs")
        .header("precognition", "true")
        .body(vec![0xff])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(!response.headers().contains_key("precognition-success"));
    let response = client
        .post(format!("{origin}/api/messages-json"))
        .header("x-project", "docs")
        .json(&json!({"message": "hello"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"project":"docs","data":{"message":"hello"}}),
    );
    let post_owned = || {
        client
            .post(format!("{origin}/api/owned/42"))
            .header("x-project", "docs")
            .header("content-type", "application/json")
    };
    let response = post_owned()
        .body(r#"{"message":"hello"}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-after-owned"], "true");
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"project":"docs","extension":"docs","id":42,"route":"owned.input","message":"hello"})
    );
    assert_eq!(
        post_owned()
            .body(r#"{"message":"#)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post_owned()
            .body("x".repeat(33))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let response = client
        .post(format!("{origin}/api/owned/42"))
        .header("x-project", "docs")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("message=hello")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.json::<Value>().await.unwrap()["message"], "hello");
    let stream = || client.post(format!("{origin}/api/owned-stream"));
    let received = stream().body("raw").send().await.unwrap();
    assert_eq!(received.status(), StatusCode::OK);
    assert_eq!(
        received.json::<Value>().await.unwrap(),
        json!([114, 97, 119])
    );
    assert_eq!(
        stream().body("x".repeat(16)).send().await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    server.abort();
}

async fn change_owned_session(mut request: Request) -> Result<Json<Value>, HttpError> {
    let prior = request
        .session()?
        .get("visits")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    request.session_mut()?.put("visits", json!(prior + 1))?;
    Ok(Json(json!({"visits":prior + 1})))
}

async fn error_with_owned_session(mut request: Request) -> Result<Json<Value>, HttpError> {
    request.session_mut()?.put("owned_error", json!(true))?;
    Err(HttpError::AuthorizationDenied("拒绝".into()))
}

#[tokio::test]
async fn owned_request_returns_the_web_session_before_response_storage() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"a".repeat(32)}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"owned-request","lottery":[0,100]}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/owned-session", change_owned_session)?;
                Route::get("/owned-error", error_with_owned_session)?;
                Ok(())
            }))
    })
    .unwrap();
    let response = app.get("/owned-session").await.unwrap();
    response
        .assert_ok()
        .assert_json_exact(json!({"visits":1}))
        .assert_session_has("visits", json!(1));
    let cookie = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|header| header.to_str().ok())
        .find(|cookie| cookie.starts_with("owned-request="))
        .unwrap();
    let header = cookie.split_once(';').unwrap().0;
    let response = app
        .call(
            http::Request::get("/owned-session")
                .header("cookie", header)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_exact(json!({"visits":2}))
        .assert_session_has("visits", json!(2));
    app.get("/owned-error")
        .await
        .unwrap()
        .assert_status(StatusCode::FORBIDDEN)
        .assert_session_has("owned_error", json!(true));
}

#[tokio::test]
async fn owned_request_retains_multipart_fields_and_files() {
    async fn upload(mut request: Request) -> Result<Json<Value>, HttpError> {
        let name = request.input("name").await?;
        let file = request
            .file("file")
            .await?
            .ok_or(HttpError::InvalidRequest)?;
        Ok(Json(json!({
            "name": name,
            "file": file.get_client_original_name(),
            "size": file.get_size(),
        })))
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::post("/owned-upload", upload)?;
            Ok(())
        }))
    })
    .unwrap();
    let body = concat!(
        "--owned\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nexample\r\n",
        "--owned\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\n",
        "Content-Type: text/plain\r\n\r\ntext\r\n--owned--\r\n",
    );
    let response = app
        .call(
            http::Request::post("/api/owned-upload")
                .header("content-type", "multipart/form-data; boundary=owned")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_exact(json!({"name":"example", "file":"a.txt", "size":4}));
}
