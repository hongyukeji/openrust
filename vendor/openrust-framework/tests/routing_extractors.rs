use std::{path::Path, sync::Arc};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{FromRequest, FromRequestParts, HttpError, Json, Request, RequestParts, StatusCode},
    routing::{Params, Router, RoutingError, debug_handler},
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

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router
        .post("/messages/{id}", store)?
        .middleware_name("precognitive");
    router.post("/messages-json", store_json)?;
    Ok(())
}

fn app(root: &Path) -> Application {
    Application::configure(root.to_path_buf())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale":"en", "request_body_limit": 32}),
            )]
            .into())
        })
        .with_routing(Routing::default().api(routes))
        .create()
        .unwrap()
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
    server.abort();
}
