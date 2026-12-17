use openrust::{
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, Method, Request, Response, StatusCode},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

fn observe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = if request.try_header("content-type")? == Some("application/octet-stream") {
            serde_json::Value::Null
        } else {
            request.get_payload().await?
        };
        let body = request.body_bytes().await?;
        Response::json(
            StatusCode::OK,
            json!({
                "method": request.method().as_str(),
                "url": request.normalized_full_url()?,
                "uri": request.get_request_uri(),
                "host": request.try_header("host")?,
                "ip": request.ip().to_string(),
                "client_ip": request.get_client_ip(),
                "origin": request.try_header("sec-fetch-site")?,
                "referer": request.try_header("referer")?,
                "token": request.try_bearer_token()?,
                "media": request.try_header("content-type")?,
                "accept": request.try_header("accept")?,
                "data": data,
                "bytes": body.as_ref(),
            }),
        )
    })
}

fn back(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let response =
        openrust::support::facades::Redirect::back(request, Some("/fallback"), Default::default());
    Box::pin(async move { Ok(response?.into()) })
}

fn broken(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let chunks = [
            Ok(axum::body::Bytes::from_static(b"partial")),
            Err(std::io::Error::other("测试正文传输失败")),
        ];
        Ok(Response::new((
            StatusCode::OK,
            Body::from_stream(futures_util::stream::iter(chunks)),
        )))
    })
}

fn app() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({
                            "locale":"en","url":"https://example.test:8843","key":"a".repeat(32)
                        }),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.any("/request-info", observe);
                router.get("/broken", broken);
                router.get("/back", back);
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn last_referer_setting_controls_same_origin_back_redirects() {
    let fixture = app();
    let app = fixture.app();
    app.get("/back")
        .header("referer", "http://example.test:8843/old")
        .from("/saved?q=1")
        .await
        .assert_redirect_back()
        .assert_redirect_to("https://example.test:8843/saved?q=1");
    app.get("/back")
        .from("/saved")
        .header("referer", "http://example.test:8843/old")
        .await
        .assert_redirect_to("https://example.test:8843/fallback");
    app.get("http://example.test:8843/back")
        .from("/saved")
        .await
        .assert_redirect_to("http://example.test:8843/fallback");
    app.get("http://example.test:8843/back")
        .from("http://example.test:8843/saved")
        .await
        .assert_redirect_back()
        .assert_redirect_to("http://example.test:8843/saved");
}

#[tokio::test]
async fn request_builder_uses_the_app_origin_and_preserves_explicit_transport_values() {
    let mut fixture = app();
    let app = fixture.app();
    app.get("request-info?query=yes")
        .header("x-forwarded-for", "198.51.100.19")
        .await
        .assert_ok()
        .assert_json_path("host", json!("example.test:8843"))
        .assert_json_path(
            "url",
            json!("https://example.test:8843/request-info?query=yes"),
        )
        .assert_json_path("origin", json!("same-origin"))
        .assert_json_path("ip", json!("127.0.0.1"));
    app.get("/request-info")
        .header("host", "other.example.test:9443")
        .with_ip([203, 0, 113, 7])
        .from("/earlier")
        .token("test-token")
        .await
        .assert_ok()
        .assert_json_path("url", json!("https://other.example.test:9443/request-info"))
        .assert_json_path("referer", json!("https://other.example.test:9443/earlier"))
        .assert_json_path("ip", json!("203.0.113.7"))
        .assert_json_path("token", json!("test-token"));
    app.get("http://outside.example.test:8080/request-info")
        .from("/earlier")
        .header("referer", "https://elsewhere.example.test/path")
        .await
        .assert_ok()
        .assert_json_path("host", json!("outside.example.test:8080"))
        .assert_json_path("referer", json!("https://elsewhere.example.test/path"));
    app.get("/request-info")
        .from("/earlier")
        .header("host", "later.example.test:9443")
        .await
        .assert_ok()
        .assert_json_path("host", json!("later.example.test:9443"))
        .assert_json_path("referer", json!("https://example.test:8843/earlier"));
    app.get("http://outside.example.test:8080/request-info")
        .from("/earlier")
        .await
        .assert_ok()
        .assert_json_path(
            "referer",
            json!("https://outside.example.test:8080/earlier"),
        );
    app.get("/request-info")
        .from("https://EXAMPLE.test:443/earlier")
        .await
        .assert_ok()
        .assert_json_path("referer", json!("https://EXAMPLE.test:443/earlier"));
    app.get("/request-info?old=1")
        .from("?new=2")
        .await
        .assert_json_path("referer", json!("https://example.test:8843/?new=2"));
    app.get("/request-info?prefix=one/&next=/")
        .await
        .assert_json_path("uri", json!("/request-info?prefix=one/&next=/"));
    app.head("/request-info")
        .await
        .assert_ok()
        .assert_content("");

    let left = app
        .get("/request-info?probe=1")
        .with_ip([203, 0, 113, 8])
        .from("/original")
        .token("original");
    let right = left
        .clone()
        .with_ip([203, 0, 113, 9])
        .from("/variant")
        .token("variant");
    let (left, right) = tokio::join!(left.send(), right.send());
    for (response, ip, name) in [
        (left, "203.0.113.8", "original"),
        (right, "203.0.113.9", "variant"),
    ] {
        response
            .unwrap()
            .assert_json_path("ip", json!(ip))
            .assert_json_path(
                "referer",
                json!(format!("https://example.test:8843/{name}")),
            )
            .assert_json_path("uri", json!("/request-info?probe=1"))
            .assert_json_path("token", json!(name));
    }
    fixture
        .get("/request-info")
        .await
        .unwrap()
        .assert_json_path("ip", json!("0.0.0.0"))
        .assert_json_path("client_ip", &json!(null));
}

#[tokio::test]
async fn verbs_inputs_and_same_origin_behavior_pass_the_real_web_middleware() {
    let fixture = app();
    let app = fixture.app();
    app.post("/request-info")
        .form([("message", "Ada & Lin")])
        .await
        .assert_ok()
        .assert_json_path("method", json!("POST"))
        .assert_json_path("media", json!("application/x-www-form-urlencoded"))
        .assert_json_path("data.message", json!("Ada & Lin"));
    app.put("/request-info")
        .json(json!({"message":true}))
        .await
        .assert_ok()
        .assert_json_path("method", json!("PUT"))
        .assert_json_path("accept", json!("application/json"))
        .assert_json_path("data.message", json!(true));
    let bytes: &[u8] = b"utf8\0&binary";
    app.patch("/request-info")
        .header("content-type", "application/octet-stream")
        .body(bytes)
        .await
        .assert_ok()
        .assert_json_path("method", json!("PATCH"))
        .assert_json_path("bytes", json!(bytes));
    app.delete("/request-info")
        .await
        .assert_ok()
        .assert_json_path("method", json!("DELETE"));
    app.request(Method::OPTIONS, "/request-info")
        .await
        .assert_ok()
        .assert_json_path("method", json!("OPTIONS"));
    app.post("/request-info")
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_status(403);
}

#[tokio::test]
async fn native_requests_capture_body_errors_without_changing_legacy_calls() {
    let mut fixture = app();
    let response = fixture.app().get("/broken").await;
    let failure =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| response.json())).unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("partial"), "{message}");
    assert!(
        message.contains("响应正文流中途失败，测试正文传输失败"),
        "{message}"
    );
    response.assert_body_failed().assert_content("partial");
    assert!(fixture.get("/broken").await.is_err());
}
