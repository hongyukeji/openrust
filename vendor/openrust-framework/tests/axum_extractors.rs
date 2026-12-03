use axum::extract::{Extension, FromRequest, FromRequestParts};
use openrust::{
    foundation::configuration::Routing,
    http::{
        AxumBody, AxumParts, Body, HttpError, Json, RequestId, Response, StatusCode, abort_response,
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
    router.post("/bridge/{id}", store)?;
    router.get("/prepared", prepared)?;
    Ok(())
}

#[tokio::test]
async fn adapters_share_metadata_and_preserve_axum_rejections() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","request_body_limit":32}))].into())
            })
            .with_routing(Routing::default().api(routes))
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
        .assert_json_path("client", &json!("ui"))
        .assert_json_path("id", &json!(41))
        .assert_json_path("request_id", &json!("test-id"))
        .assert_json_path("body_request_id", &json!("test-id"))
        .assert_json_path("message", &json!("hello"));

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
