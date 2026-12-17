use std::{convert::Infallible, time::Duration};

use axum::{
    Router, extract::Request as NativeRequest, response::Response as NativeResponse, routing::post,
};
use openrust::http::{
    Around, AroundLayer, BorrowedNext, HttpError, MiddlewareConfig, MiddlewareGroup, Request,
    Response, StatusCode, call_next, middleware,
    middleware::{LimitBody, Timeout},
};
use tower::Service;

fn grouped_config() -> MiddlewareConfig {
    let mut config = MiddlewareConfig::new();
    config
        .group("reader", [inspect().into()])
        .group("nested", ["reader".into()]);
    config
}

#[tokio::test]
async fn standalone_api_expands_selected_groups_only() {
    let mut config = grouped_config();
    config
        .group("unused", ["unknown".into()])
        .group("cycle", ["cycle".into()]);
    let mut api = MiddlewareGroup::new();
    config.api(|group| {
        group.append("nested");
        api = group.clone();
    });
    let router =
        api.apply_to_router(Router::new().route("/echo", post(|text: String| async move { text })));
    let request = http::Request::post("/echo")
        .body(axum::body::Body::from("hello"))
        .unwrap();
    let response = call_next(router, request).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-read"], "5");
}

#[test]
#[should_panic(expected = "无法装配独立路由中间件")]
fn selected_recursive_groups_are_rejected() {
    grouped_config()
        .group("one", ["two".into()])
        .group("two", ["one".into()])
        .web(|group| {
            let _ = group.append("one").apply_to_router(Router::new());
        });
}

#[tokio::test]
async fn route_and_route_group_keep_web_and_api_defaults() {
    use openrust::{
        foundation::configuration::Routing,
        routing::{RouteGroup, Router as AppRouter, middleware::SubstituteBindings},
        session::middleware::StartSession,
        testing::TestApp,
    };
    let mut config = grouped_config();
    let mut groups = Vec::new();
    config
        .web(|group| groups.push(group.clone()))
        .api(|group| groups.push(group.clone()));
    let web = groups[0].clone().with("nested");
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        serde_json::json!({"locale":"en","key":"a".repeat(32)}),
                    ),
                    (
                        "session".into(),
                        serde_json::json!({"driver":"array","cookie":"group_session"}),
                    ),
                ]
                .into())
            })
            .with_middleware(|config, _| {
                config
                    .group("reader", [inspect().into()])
                    .group("nested", ["reader".into()]);
            })
            .with_route_files(Routing::default().routes(move |router: &mut AppRouter| {
                for (name, mut group) in ["web", "api"].into_iter().zip(groups.clone()) {
                    assert!(group.contains::<SubstituteBindings>());
                    assert_eq!(group.contains::<StartSession>(), name == "web");
                    group.append("nested");
                    let check = |request: Request| async move { request.has_session().to_string() };
                    router
                        .get(&format!("/{name}/single"), check)
                        .middleware(group.clone());
                    router.group_with(RouteGroup::new().middleware(group), |router| {
                        router.get(&format!("/{name}/group"), check);
                        Ok(())
                    })?;
                }
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let native =
        web.apply_to_router(Router::new().route("/web", axum::routing::get(|| async { "native" })));
    let request = http::Request::get("http://localhost/web")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = app.app().scope(call_next(native, request)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-read"], "0");
    assert!(
        response
            .headers()
            .get_all("set-cookie")
            .iter()
            .any(|cookie| cookie.as_bytes().starts_with(b"group_session="))
    );
    for target in ["single", "group"] {
        app.get(&format!("/web/{target}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_content("true")
            .assert_header("x-read", "0")
            .assert_cookie_present("group_session");
        app.get(&format!("/api/{target}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_content("false")
            .assert_header("x-read", "0")
            .assert_header_missing("set-cookie");
    }
}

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
