use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, Request, RequestId, Response, StatusCode, request_id::HEADER},
    log::LogContext,
    routing::{Router, RoutingError},
    support::facades::Log,
    testing::TestApp,
};
use serde_json::json;

#[tokio::test]
async fn standalone_extractors_prefer_the_installed_id_over_later_headers() {
    use axum::extract::FromRequestParts;
    let (mut parts, _) = http::Request::new(()).into_parts();
    let generated = RequestId::from_request_parts(&mut parts, &())
        .await
        .unwrap();
    assert_eq!(generated.as_str().len(), 32);
    assert!(
        generated
            .as_str()
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    );
    let supplied = "a".repeat(128);
    parts.headers.insert(HEADER, supplied.parse().unwrap());
    assert_eq!(
        RequestId::from_request_parts(&mut parts, &())
            .await
            .unwrap()
            .as_str(),
        supplied
    );
    parts.extensions.insert(generated.clone());
    assert_eq!(
        RequestId::from_request_parts(&mut parts, &())
            .await
            .unwrap(),
        generated
    );
    assert_eq!(
        <RequestId as openrust::http::FromRequestParts>::from_request_parts(&mut parts)
            .await
            .unwrap(),
        generated
    );
}

async fn show(id: RequestId) -> Result<String, HttpError> {
    Log::info("路由处理器请求标识", &LogContext::new())?;
    openrust::foundation::http::after_termination(|_| async {
        Log::info("响应终止请求标识", &LogContext::new())
    })
    .map_err(|source| HttpError::Internal {
        source: Box::new(source),
    })?;
    Ok(id.to_string())
}

fn instance(request: &mut Request) -> openrust::http::HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move { Response::json(StatusCode::OK, json!({"id": request.id()})) })
}

async fn override_header() -> Response {
    let mut response = Response::empty(StatusCode::NO_CONTENT);
    response
        .parts_mut()
        .headers
        .insert(HEADER, http::HeaderValue::from_static("application-id"));
    response
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/request-id", show);
    router.get("/request-id/instance", instance);
    router.get("/request-id/override", override_header);
    Ok(())
}

#[tokio::test]
async fn request_id_is_shared_by_the_kernel_extractor_response_and_logger() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "logging".into(),
                        json!({"default":"file","channels":{"file":{"driver":"single","path":"request.log","level":"info"}}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(routes).health("/up"))
    })
    .unwrap();
    let supplied = "Proxy.1:Valid-A_B";
    let request = http::Request::get("/request-id")
        .header(HEADER, supplied)
        .body(openrust::http::Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    response
        .assert_ok()
        .assert_header(HEADER, supplied)
        .assert_content(supplied);

    let request = http::Request::get("/request-id/instance")
        .header(HEADER, supplied)
        .body(openrust::http::Body::empty())
        .unwrap();
    let response = app.call(request).await.unwrap();
    response
        .assert_ok()
        .assert_header(HEADER, supplied)
        .assert_json_path("id", json!(supplied));

    let mut generated = Vec::new();
    for bad in ["", "unsafe space", &"a".repeat(129)] {
        let request = http::Request::get("/request-id")
            .header(HEADER, bad)
            .body(openrust::http::Body::empty())
            .unwrap();
        let response = app.call(request).await.unwrap();
        response.assert_ok();
        let value = response.headers()[HEADER].to_str().unwrap();
        assert_eq!(value.len(), 32);
        assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert!(!generated.iter().any(|prior| prior == value));
        response.assert_content(value);
        generated.push(value.to_owned());
    }

    for (path, status) in [
        ("/not-found", StatusCode::NOT_FOUND),
        ("/up", StatusCode::OK),
    ] {
        let response = app.get(path).await.unwrap();
        response.assert_status(status);
        assert_eq!(response.headers()[HEADER].as_bytes().len(), 32);
    }
    app.get("/request-id/override")
        .await
        .unwrap()
        .assert_header(HEADER, "application-id");

    let logs = std::fs::read_to_string(app.root().join("request.log")).unwrap();
    for id in std::iter::once(supplied).chain(generated.iter().map(String::as_str)) {
        for message in ["路由处理器请求标识", "响应终止请求标识"] {
            assert!(logs.lines().any(|line| {
                line.contains(message) && line.contains("request_id") && line.contains(id)
            }));
        }
    }
    assert!(!logs.contains("unsafe space"));
}
