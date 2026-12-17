use std::{convert::Infallible, time::Duration};

use axum::{
    Router, extract::Request as NativeRequest, response::Response as NativeResponse, routing::post,
};
use openrust::http::{
    Around, AroundLayer, BorrowedNext, HttpError, MiddlewareGroup, Request, Response, StatusCode,
    call_next, middleware,
    middleware::{LimitBody, Timeout},
};
use tower::Service;

#[derive(Clone)]
struct Mark;

impl Around for Mark {
    async fn around<S>(self, request: NativeRequest, next: S) -> NativeResponse
    where
        S: Service<NativeRequest, Response = NativeResponse, Error = Infallible> + Send + 'static,
        S::Future: Send,
    {
        let mut response = call_next(next, request).await;
        response
            .headers_mut()
            .insert("x-around", "yes".parse().unwrap());
        response
    }
}

#[middleware]
async fn inspect(request: &mut Request, next: BorrowedNext<'_>) -> Result<Response, HttpError> {
    if request.headers().contains_key("x-stop") {
        return Ok(Response::empty(StatusCode::FORBIDDEN));
    }
    let size = request.body_bytes().await?.len();
    Ok(next
        .run(request)
        .await
        .header(http::HeaderName::from_static("x-read"), size.into()))
}

#[tokio::test]
async fn standalone_group_wraps_unmatched_paths_and_replays_the_bounded_body() {
    let native = Router::new()
        .route("/echo", post(|text: String| async move { text }))
        .route("/slow", post(std::future::pending::<String>));
    let router = MiddlewareGroup::new()
        .with((
            LimitBody::bytes(4),
            inspect(),
            Timeout::after(Duration::from_millis(50)),
        ))
        .apply_to_router(native)
        .layer(AroundLayer(Mark));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(axum::serve(listener, router).into_future());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for (path, stop, body, expected, read) in [
        ("/echo", false, "abcd", 200, true),
        ("/missing", false, "x", 404, true),
        ("/missing", true, "x", 403, false),
        ("/echo", true, "abcde", 413, false),
        ("/slow", false, "x", 503, true),
    ] {
        let mut request = client.post(format!("{base}{path}")).body(body);
        if stop {
            request = request.header("x-stop", "yes");
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), expected, "{path}");
        assert_eq!(response.headers()["x-around"], "yes");
        assert_eq!(response.headers().contains_key("x-read"), read);
        if read {
            assert_eq!(response.headers()["x-read"], body.len().to_string());
        }
        if expected == 200 {
            assert_eq!(response.text().await.unwrap(), body);
        }
    }
    server.abort();
}

#[test]
#[should_panic(expected = "无法装配独立路由中间件")]
fn unresolved_alias_is_rejected_before_serving_requests() {
    let _ = MiddlewareGroup::new()
        .with("missing-alias")
        .apply_to_router(Router::new());
}

#[cfg(feature = "sanctum")]
#[test]
#[should_panic(expected = "有状态 API 中间件必须由应用启动流程初始化")]
fn standalone_stateful_api_requires_application_bootstrap() {
    openrust::http::MiddlewareConfig::new()
        .stateful_api()
        .api(|group| {
            let _ = group.apply_to_router(Router::new());
        });
}
