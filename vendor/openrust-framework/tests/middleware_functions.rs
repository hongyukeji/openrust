use std::sync::{Arc, Mutex};

use http::{HeaderName, HeaderValue};
use openrust::{
    config::Section,
    container::Inject,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{configuration::Routing, http::Kernel},
    http::{BorrowedNext, HttpError, Request, Response, StatusCode, abort, middleware},
    routing::{Params, Router},
    testing::TestApp,
};

#[derive(Default)]
struct Visits(Mutex<Vec<String>>);

#[middleware]
async fn record_visits(
    visits: Inject<Visits>,
    request: &mut Request,
    next: BorrowedNext<'_>,
) -> Response {
    (*visits)
        .0
        .lock()
        .unwrap()
        .push(format!("before {}", request.trimmed_path()));
    let response = next.run(request).await;
    (*visits)
        .0
        .lock()
        .unwrap()
        .push(format!("after {}", response.status().as_u16()));
    response
}

#[derive(serde::Deserialize)]
struct Post {
    id: u64,
}

#[derive(serde::Deserialize, serde::Serialize, Section)]
#[section(key = "access_policy")]
struct AccessPolicy {
    role_header: String,
}

#[middleware]
async fn require_role(
    policy: Section<AccessPolicy>,
    Params(post): Params<Post>,
    request: &mut Request,
    next: BorrowedNext<'_>,
    required: &'static str,
    label: String,
) -> Result<Response, HttpError> {
    if post.id % 2 == 1 {
        return Err(abort(
            StatusCode::NOT_FOUND,
            "该内容不可访问",
            Default::default(),
        ));
    }
    if request
        .headers()
        .get(policy.role_header.as_str())
        .and_then(|value| value.to_str().ok())
        != Some(required)
    {
        return Err(abort(StatusCode::FORBIDDEN, "权限不足", Default::default()));
    }
    Ok(next.run(request).await.header(
        HeaderName::from_static("x-label"),
        HeaderValue::try_from(label).unwrap(),
    ))
}

struct Missing;

#[middleware]
async fn needs_missing(
    _: Inject<Missing>,
    request: &mut Request,
    next: BorrowedNext<'_>,
) -> Result<Response, HttpError> {
    Ok(next.run(request).await)
}

async fn transport(
    axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

#[tokio::test]
async fn typed_function_middleware_runs_in_the_http_pipeline() {
    let fixture = TestApp::create(|builder| {
        builder
            .registered(|app| {
                app.container().instance(Arc::new(Visits::default()))?;
                app.config()?
                    .set("access_policy", serde_json::json!({"role_header":"x-role"}))?;
                Ok(())
            })
            .with_middleware(|middleware, _| {
                middleware.append(Arc::new(record_visits()));
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router
                    .get("/posts/{id}", || "post")
                    .middleware(require_role("editor", "approved".into()));
                router
                    .get("/preview/{id}", || "preview")
                    .middleware(require_role("editor", "preview".into()))
                    .without_middleware_type::<RequireRole>();
                router
                    .get("/missing-service", || "unreachable")
                    .middleware(needs_missing());
                Ok(())
            }))
    })
    .unwrap();
    let mut kernel = fixture.http_kernel();
    use openrust::contracts::http::Kernel as _;
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let service = axum::Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::new();
    let accepted = client
        .get(format!("{origin}/posts/2"))
        .header("x-role", "editor")
        .send()
        .await
        .unwrap();
    assert_eq!(accepted.status(), StatusCode::OK);
    assert_eq!(accepted.headers()["x-label"], "approved");
    assert_eq!(accepted.text().await.unwrap(), "post");
    for (uri, status) in [
        ("/posts/2", StatusCode::FORBIDDEN),
        ("/posts/3", StatusCode::NOT_FOUND),
        ("/posts/invalid", StatusCode::NOT_FOUND),
        ("/preview/3", StatusCode::OK),
        ("/missing-service", StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let response = client.get(format!("{origin}{uri}")).send().await.unwrap();
        assert_eq!(response.status(), status, "{uri}");
        assert!(!response.headers().contains_key("x-label"), "{uri}");
    }
    let visits = fixture.app().container().make::<Visits>().unwrap();
    {
        let visits = visits.0.lock().unwrap();
        assert_eq!(visits.len(), 12);
        assert_eq!(&visits[..2], ["before posts/2", "after 200"]);
        assert_eq!(&visits[10..], ["before missing-service", "after 500"]);
    }
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
