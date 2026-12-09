use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::{Date, DateTimezone, facades::Cookie},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

fn observe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let bytes = request.body_bytes().await?;
        let method = request.method().as_str();
        Ok(Response::json(
            StatusCode::OK,
            json!({
                "theme":request.cookie_input(Some("theme"))?,
                "brief":request.cookie_input(Some("brief"))?,
                "late":request.cookie_input(Some("late"))?,
                "method":method,
                "bytes":bytes.as_ref(),
            }),
        )?
        .header(
            http::HeaderName::from_static("x-method"),
            method.parse().unwrap(),
        ))
    })
}

fn issue(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Cookie::queue(Cookie::make("theme", "stored", 0, &Default::default())?)?;
        Cookie::queue(Cookie::make("brief", "short", 1, &Default::default())?)?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn expire(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::empty(StatusCode::NO_CONTENT).without_cookies(["theme"], None, None, request)
    })
}

fn start_redirect(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Cookie::queue(Cookie::make("theme", "first", 0, &Default::default())?)?;
        Ok(Response::empty(StatusCode::FOUND)
            .header(http::header::LOCATION, "stage".parse().unwrap()))
    })
}

fn stage(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        assert_eq!(request.cookie_input(Some("theme"))?, Some(json!("first")));
        Cookie::queue(Cookie::make("late", "second", 0, &Default::default())?)?;
        Ok(Response::empty(StatusCode::TEMPORARY_REDIRECT)
            .header(http::header::LOCATION, "/cookies/current".parse().unwrap()))
    })
}

fn endpoint(status: StatusCode, location: &'static str) -> Response {
    Response::empty(status).header(http::header::LOCATION, location.parse().unwrap())
}

fn app() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"locale":"en","key":"a".repeat(32), "url":"https://example.test"}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_routing(
                Routing::default()
                    .web(|router: &mut Router| {
                        router.any("/cookies/current", observe)?;
                        router.get("/cookies/issue", issue)?;
                        router.get("/cookies/delete", expire)?;
                        router.get("/cookies/native/empty", || {
                            Response::new("ok").with_cookie(("theme", ""))
                        })?;
                        router.get("/cookies/native/zero", || {
                            Response::new("ok").with_cookie(
                                openrust::cookie::Cookie::new("theme", "old")
                                    .max_age(jiff::SignedDuration::ZERO),
                            )
                        })?;
                        router.get("/cookies/native/past", || {
                            let at: jiff::Timestamp = "1969-11-24T12:30:00Z".parse().unwrap();
                            Response::new("ok").with_cookie(
                                openrust::cookie::Cookie::new("theme", "old").expires(at),
                            )
                        })?;
                        router.get("/cookies/native/redirect-delete", || {
                            openrust::http::Redirect::to("/cookies/current").without_cookie("theme")
                        })?;
                        router.get("/cookies/epoch", || {
                            Response::empty(StatusCode::NO_CONTENT).header(
                                http::header::SET_COOKIE,
                                "theme=old; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT"
                                    .parse()
                                    .unwrap(),
                            )
                        })?;

                        router.any("/cookies/start", start_redirect)?;
                        router.any("/cookies/stage", stage)?;
                        router.post("/cookies/keep", || {
                            endpoint(StatusCode::PERMANENT_REDIRECT, "/cookies/current")
                        })?;
                        router.get("/cookies/external", || {
                            endpoint(
                                StatusCode::FOUND,
                                "https://outside.example.test/cookies/current",
                            )
                        })?;
                        router.get("/cookies/loop", || {
                            endpoint(StatusCode::FOUND, "/cookies/loop")
                        })?;
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.get("/cookies/current", observe)?;
                        Ok(())
                    }),
            )
    })
    .unwrap()
}

#[tokio::test]
async fn test_cookies_accept_plain_text_and_replay_actual_encrypted_headers() {
    let application = app();
    let app = application.app();
    application.travel_to(Date::from_utc(
        "2026-01-31T18:12:00Z".parse().unwrap(),
        DateTimezone::UTC,
    ));
    let response = MakesHttpRequests::get(app, "/cookies/issue").await;
    response
        .assert_status(204)
        .assert_cookie("theme", "stored")
        .assert_cookie("brief", "short");
    for route in ["/cookies/current", "/api/cookies/current"] {
        MakesHttpRequests::get(app, route)
            .cookie("theme", "A + B; 你好")
            .await
            .assert_ok()
            .assert_json_path("theme", &json!("A + B; 你好"));
    }
    MakesHttpRequests::get(app, "/cookies/current")
        .header("cookie", "theme=untrusted")
        .await
        .assert_json_path("theme", &json!(null));
    MakesHttpRequests::get(app, "/cookies/current")
        .with_cookies_from(&response)
        .await
        .assert_json_path("theme", &json!("stored"))
        .assert_json_path("brief", &json!("short"));
    let delayed = MakesHttpRequests::get(app, "/cookies/current")
        .with_cookies_from(&response)
        .cookie("theme", "override");
    application.travel_to(Date::from_utc(
        "2026-01-31T18:13:01Z".parse().unwrap(),
        DateTimezone::UTC,
    ));
    delayed
        .await
        .assert_json_path("theme", &json!("override"))
        .assert_json_path("brief", &json!(null));
    for expired_path in ["/cookies/delete", "/cookies/epoch"] {
        let deletion = MakesHttpRequests::get(app, expired_path).await;
        MakesHttpRequests::get(app, "/cookies/current")
            .with_cookies_from(&response)
            .with_cookies_from(&deletion)
            .await
            .assert_json_path("theme", &json!(null));
    }
}

#[tokio::test]
async fn redirect_following_keeps_cookies_and_methods_and_stops_at_another_origin() {
    let fixture = app();
    let app = fixture.app();
    let response = app
        .post("/cookies/start")
        .cookie("theme", "manual")
        .json(json!({"will":"be discarded"}))
        .follow_redirects()
        .await;
    response
        .assert_ok()
        .assert_json_path("method", &json!("GET"))
        .assert_json_path("theme", &json!("first"))
        .assert_json_path("late", &json!("second"))
        .assert_json_path("bytes", &json!([]));
    MakesHttpRequests::get(app, "/cookies/current")
        .with_cookies_from(&response)
        .await
        .assert_json_path("theme", &json!("first"))
        .assert_json_path("late", &json!("second"));
    let raw = b"A\0B";
    app.post("/cookies/keep")
        .header("content-type", "application/octet-stream")
        .body(&raw[..])
        .follow_redirects()
        .await
        .assert_ok()
        .assert_json_path("method", &json!("POST"))
        .assert_json_path("bytes", &json!(raw.as_slice()));
    app.head("/cookies/start")
        .follow_redirects()
        .await
        .assert_ok()
        .assert_content("")
        .assert_header("x-method", "HEAD");
    MakesHttpRequests::get(app, "/cookies/external")
        .token("secret-for-this-origin")
        .follow_redirects()
        .await
        .assert_redirect_to("https://outside.example.test/cookies/current");
    let Err(error) = MakesHttpRequests::get(app, "/cookies/loop")
        .follow_redirects()
        .send()
        .await
    else {
        panic!("循环重定向应受限");
    };
    assert!(error.to_string().contains("十次重定向"));
    assert!(error.to_string().contains("HTTP 302"));

    use futures_util::FutureExt as _;
    use std::panic::AssertUnwindSafe;

    let line = line!() + 1;
    let request = MakesHttpRequests::get(app, "/cookies/loop");
    let panic = AssertUnwindSafe(request.clone().follow_redirects().into_future())
        .catch_unwind()
        .await;
    let Err(failure) = panic else {
        panic!("循环重定向应使直接等待的测试请求失败");
    };
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(
        message.contains(&format!("{}:{line}:", file!())),
        "{message}"
    );
    assert!(message.contains("HTTP 302"), "{message}");
}

#[tokio::test]
async fn cloned_requests_follow_redirects_with_independent_cookie_and_body_overrides() {
    let fixture = app();
    let app = fixture.app();
    let response = MakesHttpRequests::get(app, "/cookies/issue").await;
    let request = app
        .post("/cookies/keep?signature=private-query")
        .token("private-token")
        .from("/private-origin")
        .with_cookies_from(&response)
        .with_session(json!({"note": "private-session"}))
        .body("private-body")
        .follow_redirects();
    let debug = format!("{request:?}");
    assert!(debug.contains("TestRequest"));
    assert!(debug.contains("POST"));
    for value in [
        "private-query",
        "private-token",
        "private-origin",
        "private-session",
        "private-body",
        "stored",
        "authorization",
    ] {
        assert!(!debug.contains(value), "{debug}");
    }
    let modified = request
        .clone()
        .cookie("theme", "overridden")
        .body("changed");
    let (original, modified) = tokio::join!(request.send(), modified.send());
    original
        .unwrap()
        .assert_ok()
        .assert_json_path("theme", &json!("stored"))
        .assert_json_path("method", &json!("POST"))
        .assert_json_path("bytes", &json!(b"private-body".as_slice()));
    modified
        .unwrap()
        .assert_ok()
        .assert_json_path("theme", &json!("overridden"))
        .assert_json_path("method", &json!("POST"))
        .assert_json_path("bytes", &json!(b"changed".as_slice()));
}

#[tokio::test]
async fn native_cookie_replay_distinguishes_empty_values_from_removals() {
    let fixture = app();
    let app = fixture.app();
    let time =
        |date: &str| Date::from_utc(date.parse::<jiff::Timestamp>().unwrap(), DateTimezone::UTC);
    fixture.travel_to(time("2026-01-31T18:12:00Z"));

    let empty = MakesHttpRequests::get(app, "/cookies/native/empty").await;
    empty.assert_cookie("theme", "");
    MakesHttpRequests::get(app, "/cookies/current")
        .with_cookies_from(&empty)
        .await
        .assert_json_path("theme", &json!(""));

    let past = MakesHttpRequests::get(app, "/cookies/native/past").await;
    let at: jiff::Timestamp = "1969-11-24T12:30:00Z".parse().unwrap();
    assert_eq!(
        past.get_cookie("theme", true)
            .unwrap()
            .unwrap()
            .get_expires(),
        Some(at.into())
    );
    let zero = MakesHttpRequests::get(app, "/cookies/native/zero").await;
    zero.assert_cookie_expired("theme");
    fixture.travel_to(time("1969-11-24T12:30:00Z"));
    let at_expiry = MakesHttpRequests::get(app, "/cookies/native/past").await;
    at_expiry.assert_cookie("theme", "old");
    for (instant, value) in [
        ("1969-11-24T12:30:00Z", json!("old")),
        ("1969-11-24T12:30:01Z", json!(null)),
    ] {
        fixture.travel_to(time(instant));
        MakesHttpRequests::get(app, "/cookies/current")
            .with_cookies_from(&at_expiry)
            .await
            .assert_json_path("theme", &value);
    }
    fixture.travel_to(time("2026-01-31T18:12:00Z"));
    let redirect = MakesHttpRequests::get(app, "/cookies/native/redirect-delete")
        .with_cookies_from(&empty)
        .follow_redirects()
        .await;
    redirect.assert_json_path("theme", &json!(null));

    fixture.travel_to(time("2025-01-31T18:12:00Z"));
    for removed in [&zero, &past, &redirect] {
        MakesHttpRequests::get(app, "/cookies/current")
            .with_cookies_from(&empty)
            .with_cookies_from(removed)
            .await
            .assert_json_path("theme", &json!(null));
    }
}
