use std::sync::Arc;

use openrust::{
    contracts::http::Middleware,
    foundation::configuration::Routing,
    http::{
        Body, BorrowedNext, HttpError, HttpFuture, Method, MethodOverride, Request, Response,
        StatusCode, middleware::SpoofMethods,
    },
    routing::Router,
    testing::TestApp,
};
use serde_json::json;

#[derive(Clone)]
struct BeforeRouting(Method);

struct ObserveMethod;

impl Middleware for ObserveMethod {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let method = request.method().clone();
            request.extensions_mut().insert(BeforeRouting(method));
            Ok(next.run(request).await)
        })
    }
}

fn method(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::json(
            StatusCode::OK,
            json!({
                "effective":request.method().as_str(),
                "wire":request.get_real_method().as_str(),
                "before_routing":request.extension::<BeforeRouting>().map(|method| method.0.as_str())
            }),
        )
    })
}

fn app(policy: Option<MethodOverride>) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_middleware(move |middleware, _| {
                if let Some(policy) = policy {
                    middleware.method_override(policy);
                }
                middleware
                    .append(Arc::new(SpoofMethods))
                    .append(Arc::new(ObserveMethod));
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.r#match(
                    &[
                        Method::POST,
                        Method::PUT,
                        Method::PATCH,
                        Method::DELETE,
                        Method::OPTIONS,
                    ],
                    "/method",
                    method,
                )?;
                Ok(())
            }))
    })
    .unwrap()
}

fn form(query: &str, fields: &'static str, override_header: Option<&str>) -> http::Request<Body> {
    let mut request = http::Request::post(format!("/api/method{query}"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("content-length", fields.len().to_string());
    if let Some(value) = override_header {
        request = request.header("x-http-method-override", value);
    }
    request.body(Body::from(fields)).unwrap()
}

#[tokio::test]
async fn native_method_override_runs_before_routing_and_uses_the_fixed_method_set() {
    let mut app = app(None);
    for (query, fields, header, expected) in [
        ("", "_method=patch", None, "PATCH"),
        ("", "_method=OPTIONS", None, "POST"),
        ("", "_method=put%20", None, "POST"),
        ("", "_method=patch", Some("OPTIONS"), "POST"),
        ("", "_method=delete", Some(""), "POST"),
        ("", "_method=delete", Some("PuT"), "PUT"),
        ("?_method=delete", "_method[]=patch", None, "DELETE"),
    ] {
        app.call(form(query, fields, header))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_exact(
                json!({"effective":expected,"wire":"POST","before_routing":expected}),
            );
    }
    let mut non_text = form("", "_method=patch", None);
    non_text.headers_mut().insert(
        "x-http-method-override",
        http::HeaderValue::from_bytes(b"\xFF").unwrap(),
    );
    app.call(non_text)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({"effective":"PATCH","wire":"POST","before_routing":"PATCH"}));

    let request = http::Request::post("/api/method")
        .header("content-type", "application/x-www-form-urlencoded")
        .header("transfer-encoding", "chunked")
        .body(Body::from("_method=delete"))
        .unwrap();
    app.call(request)
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({"effective":"POST","wire":"POST","before_routing":"POST"}));
}

#[tokio::test]
async fn an_explicit_legacy_method_policy_keeps_its_allowlist_and_invalid_input_response() {
    let mut app = app(Some(MethodOverride::new(true, None).unwrap()));
    app.call(form("", "_method=options", None))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({"effective":"OPTIONS","wire":"POST","before_routing":"OPTIONS"}));
    app.call(form("", "_method=put%20", None))
        .await
        .unwrap()
        .assert_status(StatusCode::BAD_REQUEST);
}
