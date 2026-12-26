use std::net::SocketAddr;

use axum::extract::{
    ConnectInfo, Extension, FromRequest, FromRequestParts, OriginalUri, Path, RawPathParams,
};
use openrust::{
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
    },
    http::{
        AxumBody, AxumParts, Body, BorrowedNext, HttpError, Json, Next, Request, RequestId,
        Response, StatusCode, abort_response, middleware,
    },
    routing::{Params, Router, RoutingError, debug_handler},
    testing::TestApp,
};
use serde_json::{Value, json};

#[derive(Clone)]
struct TransportLabel(&'static str);

#[derive(Clone)]
struct TransportHint(&'static str);

#[debug_handler]
async fn transport_metadata(
    OriginalUri(original): OriginalUri,
    Extension(label): Extension<TransportLabel>,
    hint: Option<Extension<TransportHint>>,
) -> Json<Value> {
    Json(json!({
        "uri": original.to_string(),
        "label": label.0,
        "hint": hint.map(|Extension(hint)| hint.0),
    }))
}

#[tokio::test]
async fn direct_axum_metadata_preserves_nested_uri_and_required_extensions() {
    fn configured(builder: ApplicationBuilder) -> ApplicationBuilder {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.get("/metadata", transport_metadata);
            Ok(())
        }))
    }

    let mut fixture = TestApp::create(configured).unwrap();
    let local = http::Request::get("http://localhost/api/metadata?mode=direct")
        .extension(TransportLabel("local"))
        .body(Body::empty())
        .unwrap();
    fixture
        .call(local)
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({
            "uri":"http://localhost/api/metadata?mode=direct", "label":"local", "hint":null
        }));
    let missing = fixture.get("/api/metadata").await.unwrap();
    missing.assert_status(500);
    assert!(missing.text().contains("Missing request extension"));

    let app = configured(Application::configure_at(fixture.root().to_owned())).create();
    let outer = axum::Router::new()
        .nest("/mounted", app.into_router())
        .layer(Extension(TransportLabel("edge")))
        .layer(Extension(TransportHint("outer")));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, outer).await });
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap()
        .get(format!("http://{address}/mounted/api/metadata?mode=a%2Fb"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"uri":"/mounted/api/metadata?mode=a%2Fb","label":"edge","hint":"outer"})
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[debug_handler]
async fn transport_request_parts(
    method: http::Method,
    uri: http::Uri,
    version: http::Version,
    headers: http::HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(body): Json<Value>,
) -> Json<Value> {
    Json(json!({
        "method": method.as_str(),
        "uri": uri.to_string(),
        "version": format!("{version:?}"),
        "label": headers.get("x-transport").and_then(|value| value.to_str().ok()),
        "peer": peer,
        "body": body,
    }))
}

#[tokio::test]
async fn direct_axum_transport_parts_preserve_wire_metadata() {
    fn configured(builder: ApplicationBuilder) -> ApplicationBuilder {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router.patch("/transport", transport_request_parts);
            Ok(())
        }))
    }

    let mut fixture = TestApp::create(configured).unwrap();
    let local_request = || {
        http::Request::patch("/api/transport?format=local")
            .header("content-type", "application/json")
            .header("x-transport", "local")
            .version(http::Version::HTTP_11)
    };
    let local_body = || Body::from(r#"{"value":"local"}"#);
    let missing = fixture
        .call(local_request().body(local_body()).unwrap())
        .await
        .unwrap();
    missing.assert_status(500);
    assert!(missing.text().contains("Missing request extension"));
    assert!(missing.text().contains("ConnectInfo"));

    let local_peer = SocketAddr::from(([127, 0, 0, 1], 4400));
    let mock = local_request()
        .extension(axum::extract::connect_info::MockConnectInfo(local_peer))
        .body(local_body())
        .unwrap();
    fixture
        .call(mock)
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({
            "method":"PATCH", "uri":"http://localhost/api/transport?format=local", "version":"HTTP/1.1",
            "label":"local", "peer":local_peer, "body":{"value":"local"}
        }));

    let app = configured(Application::configure_at(fixture.root().to_owned())).create();
    let outer = axum::Router::new().nest("/mounted", app.into_router());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            outer.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    });
    let response = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap()
        .patch(format!(
            "http://{address}/mounted/api/transport?format=a%2Fb"
        ))
        .header("x-transport", "wire")
        .version(http::Version::HTTP_11)
        .json(&json!({"value":7}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.json::<Value>().await.unwrap();
    let peer: SocketAddr = serde_json::from_value(body["peer"].clone()).unwrap();
    assert!(peer.ip().is_loopback());
    assert_ne!(peer.port(), 0);
    assert_eq!(
        body,
        json!({
            "method":"PATCH", "uri":"/api/transport?format=a%2Fb", "version":"HTTP/1.1",
            "label":"wire", "peer":peer, "body":{"value":7}
        })
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn direct_axum_raw_body_parameters_enforce_the_application_limit() {
    #[debug_handler]
    async fn binary(body: axum::body::Bytes) -> Json<Vec<u8>> {
        Json(body.to_vec())
    }

    #[debug_handler]
    async fn text(method: http::Method, body: String) -> Json<Value> {
        Json(json!({"method": method.as_str(), "body": body}))
    }

    let fixture = TestApp::create(|builder| builder).unwrap();
    let app = Application::configure_at(fixture.root().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale": "en", "request_body_limit": 16}),
            )]
            .into())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router.post("/raw-bytes", binary);
            router.post("/raw-text", text);
            Ok(())
        }))
        .create();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app.into_router()).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();

    let mut payload = vec![0; 16];
    payload[1] = 255;
    let bytes = client
        .post(format!("http://{address}/api/raw-bytes"))
        .body(payload.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(bytes.status(), StatusCode::OK);
    assert_eq!(bytes.json::<Vec<u8>>().await.unwrap(), payload);

    let text = client
        .post(format!("http://{address}/api/raw-text"))
        .body(" 你好 ")
        .send()
        .await
        .unwrap();
    assert_eq!(text.status(), StatusCode::OK);
    assert_eq!(
        text.json::<Value>().await.unwrap(),
        json!({"method":"POST", "body":" 你好 "})
    );

    let invalid = client
        .post(format!("http://{address}/api/raw-text"))
        .body(vec![0xff])
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert!(invalid.text().await.unwrap().contains("valid UTF-8"));

    for path in ["raw-bytes", "raw-text"] {
        let too_large = client
            .post(format!("http://{address}/api/{path}"))
            .body("x".repeat(17))
            .send()
            .await
            .unwrap();
        assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn direct_axum_transport_delivers_frames_before_upload_finishes() {
    use std::sync::Arc;

    use axum::response::IntoResponse as _;
    use futures_util::{StreamExt as _, TryStreamExt as _};
    use tokio::sync::Notify;

    #[debug_handler]
    async fn transport(
        Extension(ready): Extension<Arc<Notify>>,
        request: axum::extract::Request,
    ) -> Json<Value> {
        let (mut parts, body) = request.into_parts();
        let Path(file) = Path::<String>::from_request_parts(&mut parts, &())
            .await
            .unwrap();
        let mut stream = body.into_data_stream();
        let mut data = stream.next().await.unwrap().unwrap().to_vec();
        ready.notify_one();
        while let Some(chunk) = stream.try_next().await.unwrap() {
            data.extend_from_slice(&chunk);
        }
        Json(json!({
            "file": file,
            "method": parts.method.as_str(),
            "query": parts.uri.query(),
            "trace": parts.headers["x-trace"].to_str().unwrap(),
            "data": std::str::from_utf8(&data).unwrap(),
        }))
    }

    #[debug_handler]
    async fn body(body: Body) -> axum::response::Response {
        axum::body::Bytes::from_request(http::Request::new(body), &())
            .await
            .into_response()
    }

    #[middleware]
    async fn buffer(mut request: Request, next: Next) -> openrust::Result<Response> {
        request.body_bytes().await?;
        Ok(next.run(request).await)
    }

    let fixture = TestApp::create(|builder| builder).unwrap();
    let ready = Arc::new(Notify::new());
    let app = Application::configure_at(fixture.root().to_owned())
        .with_config(|_, _| {
            Ok([("app".into(), json!({"locale":"en", "request_body_limit":4}))].into())
        })
        .with_route_files(Routing::default().api(|router: &mut Router| {
            router
                .post("/transport/{file}", transport)
                .streaming_body(8);
            router.post("/body", body);
            router.post("/buffered", body).middleware(buffer);
            Ok(())
        }))
        .create()
        .into_router()
        .layer(Extension(ready.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();

    let upload = async_stream::stream! {
        yield Ok::<_, std::io::Error>("ab");
        ready.notified().await;
        yield Ok("cdef");
    };
    let response = client
        .post(format!("http://{address}/api/transport/a%2Fb?raw=1"))
        .header("x-trace", "provided")
        .body(reqwest::Body::wrap_stream(upload))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"file":"a/b", "method":"POST", "query":"raw=1", "trace":"provided", "data":"abcdef"})
    );

    for path in ["body", "buffered"] {
        let response = client
            .post(format!("http://{address}/api/{path}"))
            .body("abcd")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.bytes().await.unwrap(), "abcd");
    }

    let post_body = || client.post(format!("http://{address}/api/body"));
    let oversized = futures_util::stream::iter([Ok::<_, std::io::Error>("ab"), Ok("cde")]);
    for request in [
        post_body().body("abcde"),
        post_body().body(reqwest::Body::wrap_stream(oversized)),
    ] {
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn direct_axum_parts_state_and_owned_buffer_preserve_the_native_contract() {
    use axum::extract::{FromRef, NestedPath, State};

    struct HostState(&'static str);

    impl FromRef<()> for HostState {
        fn from_ref(_: &()) -> Self {
            Self("native")
        }
    }

    #[debug_handler]
    async fn inspect(
        mut parts: http::request::Parts,
        extensions: http::Extensions,
        nested: NestedPath,
        State(state): State<HostState>,
        mut payload: bytes::BytesMut,
    ) -> Json<Value> {
        let Path(file) = Path::<String>::from_request_parts(&mut parts, &())
            .await
            .unwrap();
        let TransportLabel(part_label) = parts.extensions.remove::<TransportLabel>().unwrap();
        let TransportLabel(extension_label) = extensions.get::<TransportLabel>().unwrap();
        payload.extend_from_slice(b"!");
        Json(json!({
            "file":file, "prefix":nested.as_str(), "state":state.0,
            "part_label":part_label, "extension_label":extension_label,
            "payload":payload.to_vec(),
        }))
    }

    fn configured(builder: ApplicationBuilder) -> ApplicationBuilder {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en", "request_body_limit":2}))].into())
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.post("/parts/{file}", inspect);
                Ok(())
            }))
    }

    let mut fixture = TestApp::create(configured).unwrap();
    let unnested = http::Request::post("/api/parts/simple")
        .extension(TransportLabel("local"))
        .body(Body::empty())
        .unwrap();
    let missing = fixture.call(unnested).await.unwrap();
    missing.assert_status(500);
    missing.assert_content("The matched route is not nested");

    let app = configured(Application::configure_at(fixture.root().to_owned()))
        .create()
        .into_router();
    let router = axum::Router::new()
        .nest("/mounted", app)
        .layer(Extension(TransportLabel("outer")));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap();
    let post = || client.post(format!("http://{address}/mounted/api/parts/a%2Fb"));
    let response = post().body(vec![0, 255]).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"file":"a/b", "prefix":"/mounted", "state":"native", "part_label":"outer", "extension_label":"outer", "payload":[0,255,33]})
    );
    assert_eq!(
        post().body("abc").send().await.unwrap().status(),
        StatusCode::PAYLOAD_TOO_LARGE,
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

struct Client(String);

impl FromRequestParts<()> for Client {
    type Rejection = (StatusCode, [(&'static str, &'static str); 1], &'static str);

    async fn from_request_parts(
        parts: &mut http::request::Parts,
        _: &(),
    ) -> Result<Self, Self::Rejection> {
        parts
            .headers
            .get("x-client")
            .and_then(|value| value.to_str().ok())
            .map(|value| Self(value.to_owned()))
            .ok_or((
                StatusCode::UNPROCESSABLE_ENTITY,
                [("x-extractor", "client")],
                "missing client",
            ))
    }
}

#[middleware]
async fn identify(client: Client, request: Request, next: Next, prefix: &'static str) -> Response {
    next.run(request).await.header(
        http::HeaderName::from_static("x-identity"),
        format!("{prefix}{}", client.0).parse().unwrap(),
    )
}

#[middleware]
async fn mark_response(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    next.run(request).await.header(
        http::HeaderName::from_static("x-borrowed"),
        http::HeaderValue::from_static("yes"),
    )
}

#[tokio::test]
async fn owned_middleware_keeps_rejections_and_passes_streams_to_the_handler() {
    use futures_util::TryStreamExt as _;
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|router: &mut Router| {
            router
                .post("/stream", |mut request: Request| async move {
                    let chunks: Vec<_> = request.take_streaming_body()?.try_collect().await?;
                    Ok::<_, HttpError>(Json(chunks.concat()))
                })
                .streaming_body(4)
                .middleware((mark_response(), identify("client-")));
            Ok(())
        }))
    })
    .unwrap();
    let request = |client: bool, tail: &'static str| {
        let mut builder = http::Request::post("/api/stream");
        if client {
            builder = builder.header("x-client", "web");
        }
        builder
            .body(Body::from_stream(futures_util::stream::iter([
                Ok::<_, std::io::Error>("ab"),
                Ok(tail),
            ])))
            .unwrap()
    };
    app.call(request(false, "cde"))
        .await
        .unwrap()
        .assert_status(422)
        .assert_header("x-extractor", "client")
        .assert_content("missing client")
        .assert_header("x-borrowed", "yes")
        .assert_header_missing("x-identity");
    app.call(request(true, "cd"))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(b"abcd")
        .assert_header("x-identity", "client-web")
        .assert_header("x-borrowed", "yes");
    app.call(request(true, "cde"))
        .await
        .unwrap()
        .assert_status(413)
        .assert_header("x-identity", "client-web")
        .assert_header("x-borrowed", "yes");
}

struct Message {
    request_id: RequestId,
    delivery: u32,
    text: String,
}

impl FromRequest<()> for Message {
    type Rejection = axum::response::Response;

    async fn from_request(
        request: axum::extract::Request,
        state: &(),
    ) -> Result<Self, Self::Rejection> {
        use axum::response::IntoResponse as _;

        let (mut parts, body) = request.into_parts();
        let Path(delivery) = Path::from_request_parts(&mut parts, state)
            .await
            .map_err(|error| error.into_response())?;
        let id = parts
            .extensions
            .get::<RequestId>()
            .cloned()
            .ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "request metadata unavailable",
                )
                    .into_response()
            })?;
        let text = String::from_request(http::Request::from_parts(parts, body), state)
            .await
            .map_err(|error| error.into_response())?;
        Ok(Self {
            request_id: id,
            delivery,
            text,
        })
    }
}

#[debug_handler]
async fn store(
    Params(id): Params<u32>,
    AxumParts(Client(client)): AxumParts<Client>,
    AxumParts(Extension(request_id)): AxumParts<Extension<RequestId>>,
    AxumBody(message): AxumBody<Message>,
) -> Json<Value> {
    Json(json!({
        "client": client, "id": id, "request_id": request_id.as_str(),
        "body_request_id": message.request_id.as_str(), "body_delivery": message.delivery,
        "message": message.text,
    }))
}

async fn prepared() -> Result<String, HttpError> {
    Err(abort_response(Response::empty(StatusCode::CONFLICT)))
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post("/bridge/{id}", store);
    router.post(
        "/body-path/{id}",
        |AxumBody(message): AxumBody<Message>| async move {
            format!("{}:{}", message.delivery, message.text)
        },
    );
    router.get("/prepared", prepared);
    Ok(())
}

#[tokio::test]
async fn adapters_share_metadata_and_preserve_axum_rejections() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","request_body_limit":32}))].into())
            })
            .with_route_files(Routing::default().api(routes))
            .with_exceptions(|exceptions| {
                exceptions.respond(|response, _, _| {
                    response.header(
                        http::HeaderName::from_static("x-rendered"),
                        http::HeaderValue::from_static("yes"),
                    )
                });
            })
    })
    .unwrap();

    let request = |client: Option<&str>, body: Body| {
        let mut builder = http::Request::post("/api/bridge/41")
            .header("x-request-id", "test-id")
            .header("accept", "application/json");
        if let Some(client) = client {
            builder = builder.header("x-client", client);
        }
        builder.body(body).unwrap()
    };

    let response = app
        .call(request(Some("ui"), Body::from("hello")))
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_path("client", json!("ui"))
        .assert_json_path("id", json!(41))
        .assert_json_path("request_id", json!("test-id"))
        .assert_json_path("body_request_id", json!("test-id"))
        .assert_json_path("body_delivery", json!(41))
        .assert_json_path("message", json!("hello"));

    let response = app.call(request(None, Body::from("hello"))).await.unwrap();
    response
        .assert_status(422)
        .assert_header("x-extractor", "client")
        .assert_header_missing("x-rendered")
        .assert_content("missing client");

    let response = app
        .call(request(Some("ui"), Body::from(vec![0xff])))
        .await
        .unwrap();
    response
        .assert_status(400)
        .assert_header("content-type", "text/plain; charset=utf-8")
        .assert_header_missing("x-rendered");

    let response = app
        .call(request(Some("ui"), Body::from("x".repeat(33))))
        .await
        .unwrap();
    response
        .assert_status(413)
        .assert_header("x-rendered", "yes");

    app.call(
        http::Request::post("/api/body-path/17")
            .body(Body::from("standalone"))
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_ok()
    .assert_content("17:standalone");

    app.get("/api/prepared")
        .await
        .unwrap()
        .assert_status(409)
        .assert_header("x-rendered", "yes");
}

#[tokio::test]
async fn dispatch_clears_the_prior_axum_path_when_the_request_is_reused() {
    async fn captures(raw: RawPathParams) -> String {
        raw.iter().map(|(_, value)| value).collect::<String>()
    }

    let mut parameterized = Router::new();
    parameterized.get("/path/{id}", captures);
    let mut literal = Router::new();
    literal.get("/path/37", captures);
    let mut request = Request::from(http::Request::get("/path/37").body(Body::empty()).unwrap());

    let original = parameterized.dispatch(&mut request).await.unwrap();
    assert_eq!(
        axum::body::to_bytes(original.into_parts().1, 64)
            .await
            .unwrap(),
        "37"
    );
    let reused = literal.dispatch(&mut request).await.unwrap();
    assert!(
        axum::body::to_bytes(reused.into_parts().1, 64)
            .await
            .unwrap()
            .is_empty()
    );
}

#[derive(Clone)]
struct TakeOnce;

struct WrappedPath {
    values: Vec<(String, String)>,
    original_uri: http::Uri,
}

impl FromRequestParts<()> for WrappedPath {
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut http::request::Parts,
        state: &(),
    ) -> Result<Self, Self::Rejection> {
        use axum::response::IntoResponse as _;
        let params = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|error| error.into_response())?;
        let OriginalUri(original_uri) =
            OriginalUri::from_request_parts(parts, state).await.unwrap();
        if parts.extensions.remove::<TakeOnce>().is_none() {
            return Err(StatusCode::UNPROCESSABLE_ENTITY.into_response());
        }
        Ok(Self {
            values: params
                .iter()
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            original_uri,
        })
    }
}

#[tokio::test]
async fn custom_axum_parts_use_wire_captures_and_mutate_real_request_parts() {
    async fn handler(
        AxumParts(first): AxumParts<WrappedPath>,
        AxumParts(raw): AxumParts<RawPathParams>,
        AxumParts(marker): AxumParts<Option<Extension<TakeOnce>>>,
        default: Option<Path<String>>,
    ) -> Json<Value> {
        Json(json!({
            "first": first.values,
            "second": raw.iter().collect::<Vec<_>>(),
            "original": first.original_uri.to_string(),
            "marker": marker.is_some(),
            "direct": default.map(|Path(value)| value),
        }))
    }

    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            router.domain("{site}.example.test").try_group(|router| {
                router
                    .get("/bridge/{site?}", handler)
                    .defaults("site", "")
                    .defaults("metadata", "private");
                Ok(())
            })?;
            router
                .get("/fallback/{item?}", handler)
                .defaults("item", "fallback-value");
            Ok(())
        }))
    })
    .unwrap();

    for (uri, original, expected, direct) in [
        (
            "http://tenant.example.test/bridge/a%252Fb%2Fc%20%C3%A9?x=1",
            "/mount/bridge/a%252Fb%2Fc%20%C3%A9?x=1",
            json!([["site", "a%2Fb/c é"]]),
            "a%2Fb/c é",
        ),
        ("/fallback", "/mount/fallback", json!([]), "fallback-value"),
    ] {
        app.call(
            http::Request::get(uri)
                .extension(TakeOnce)
                .extension(OriginalUri(original.parse().unwrap()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({
            "first": expected, "second": expected, "original": original,
            "marker": false, "direct": direct,
        }));
    }
}
