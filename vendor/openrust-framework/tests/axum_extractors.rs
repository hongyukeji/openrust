use axum::extract::{Extension, FromRequest, FromRequestParts};
use openrust::{
    foundation::configuration::Routing,
    http::{
        AxumBody, AxumParts, Body, BorrowedNext, HttpError, Json, Next, Request, RequestId,
        Response, StatusCode, abort_response, middleware,
    },
    routing::{Params, Router, RoutingError, debug_handler},
    testing::TestApp,
};
use serde_json::{Value, json};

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
    text: String,
}

impl FromRequest<()> for Message {
    type Rejection = axum::response::Response;

    async fn from_request(
        request: axum::extract::Request,
        state: &(),
    ) -> Result<Self, Self::Rejection> {
        use axum::response::IntoResponse as _;

        let id = request
            .extensions()
            .get::<RequestId>()
            .cloned()
            .ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "request metadata unavailable",
                )
                    .into_response()
            })?;
        let text = String::from_request(request, state)
            .await
            .map_err(|error| error.into_response())?;
        Ok(Self {
            request_id: id,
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
        "body_request_id": message.request_id.as_str(), "message": message.text,
    }))
}

async fn prepared() -> Result<String, HttpError> {
    Err(abort_response(Response::empty(StatusCode::CONFLICT)))
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post("/bridge/{id}", store);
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

    app.get("/api/prepared")
        .await
        .unwrap()
        .assert_status(409)
        .assert_header("x-rendered", "yes");
}
