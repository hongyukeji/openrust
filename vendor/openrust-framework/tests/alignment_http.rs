use openrust::{
    contracts::session::Session as _,
    cookie::CookieOptions,
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Cookie, Route},
    testing::TestApp,
};
use serde_json::{Value, json};

fn inspect(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let data = json!({"ajax":request.ajax(),"pjax":request.pjax(),"prefetch":request.prefetch(),"agent":request.user_agent(),"fingerprint":request.fingerprint()?,"json":request.expects_json()});
        let session = request.session_mut()?;
        session.put("cart.total", json!(7))?;
        session.put("optional", Value::Null)?;
        session.flash_input(json!({"optional": null, "items": [7]}))?;
        Response::json(StatusCode::OK, data)?.cookie(
            &Cookie::make("token", "中文 + value", 0, &CookieOptions::default())?,
            request,
        )
    })
}
#[tokio::test]
async fn request_fingerprint_preserves_registration_order_root_uri_and_automatic_head() {
    let mut app=TestApp::create(|builder|builder.with_config(|_,_|Ok([
  ("app".into(),json!({"env":"testing","locale":"en","key":"12345678901234567890123456789012","cipher":"AES-256-CBC"})),
  ("session".into(),json!({"driver":"array","cookie":"alignment-session","lifetime":120}))
 ].into())).with_route_files(Routing::default().web(|| {
  Route::r#match(&[http::Method::POST,http::Method::GET],"/items/{id}",inspect)?;
  Route::get("/",inspect)?;
  Ok(())
 }))).unwrap();
    let response = app
        .call(
            http::Request::builder()
                .uri("http://example.test/items/7")
                .header("x-requested-with", "XMLHttpRequest")
                .header("x-pjax", "1")
                .header("sec-purpose", "PREFETCH")
                .header("user-agent", "Alignment/1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_path("ajax", json!(true))
        .assert_json_path("pjax", json!(true))
        .assert_json_path("prefetch", json!(true))
        .assert_json_path("agent", json!("Alignment/1"))
        .assert_session_has("cart.total", 7)
        .assert_session_has("optional", Value::Null)
        .assert_session_missing("optional")
        .assert_session_missing("absent")
        .assert_session_has_input("optional", Value::Null)
        .assert_session_has_input("items.0", 7)
        .assert_session_missing_input("absent")
        .assert_encrypted_cookie("token", Some("中文 + value"));
    let data: Value = response.try_json().unwrap();
    let expected = aws_lc_rs::digest::digest(
        &aws_lc_rs::digest::SHA1_FOR_LEGACY_USE_ONLY,
        b"POST|GET|HEAD||items/{id}|",
    );
    let expected: String = expected
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(data["fingerprint"], expected);
    let response = app.get("http://example.test/").await.unwrap();
    response
        .assert_json_path("ajax", json!(false))
        .assert_json_path("pjax", json!(false))
        .assert_json_path("prefetch", json!(false));
    let expected = aws_lc_rs::digest::digest(
        &aws_lc_rs::digest::SHA1_FOR_LEGACY_USE_ONLY,
        b"GET|HEAD||/|",
    );
    let expected: String = expected
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    response.assert_json_path("fingerprint", json!(expected));
    let request = Request::from_parts(http::Request::new(()).into_parts().0, Body::empty());
    assert!(request.fingerprint().is_err());
    for failure in [
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_encrypted_cookie("token", Some("wrong"));
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_session_present("missing");
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_session_has("cart.total", "7");
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_session_has("missing", Value::Null);
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_session_missing_input("optional");
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_json_structure(json!(["missing"]));
        })),
    ] {
        assert!(failure.is_err());
    }
}

fn seeded(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        request
            .session_mut()?
            .set_previous_url("http://seed.test/old")?;
        request.session_mut()?.set_previous_route(Some("old"))?;
        Response::json(
            StatusCode::OK,
            json!({"prefetch":request.prefetch(),"json":request.expects_json(),"original":request.headers().get("x-original-accept").and_then(|v|v.to_str().ok())}),
        )
    })
}
#[tokio::test]
async fn prefetch_filters_previous_url_and_route_including_prerender() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"12345678901234567890123456789012"}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"alignment-session"}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::group(openrust::routing::RouteGroup::new(), |router| {
                    router
                        .r#match(&[http::Method::GET], "/check", seeded)?
                        .name("check");
                    Ok(())
                })
            }))
    })
    .unwrap();
    for (header, value, prefetch) in [
        ("x-moz", "prefetch", true),
        ("purpose", "PREFETCH", true),
        ("sec-purpose", "Prefetch;prerender", true),
        ("purpose", "prefetch;prerender", false),
        ("sec-purpose", "not-prefetch", false),
        ("x-purpose", "prefetch", false),
    ] {
        let response = app
            .call(
                http::Request::get("http://example.test/check")
                    .header(header, value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        response
            .assert_ok()
            .assert_json_path("prefetch", json!(prefetch))
            .assert_session_has(
                "_previous.url",
                json!(if prefetch {
                    "http://seed.test/old"
                } else {
                    "http://example.test/check"
                }),
            )
            .assert_session_has(
                "_previous.route",
                json!(if prefetch { "old" } else { "check" }),
            );
    }
}
fn assertions(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        match request.route("kind") {
            Some("redirect") => Ok(Response::new((StatusCode::FOUND, Body::empty())).header(
                http::header::LOCATION,
                http::HeaderValue::from_static("/destination"),
            )),
            Some("download") => Ok(Response::from("file").header(
                http::header::CONTENT_DISPOSITION,
                http::HeaderValue::from_static("attachment; filename=\"report.txt\""),
            )),
            _ => Response::json(
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"errors":{"email":["invalid"]},"rows":[{"id":1},{"id":2}]}),
            ),
        }
    })
}
#[tokio::test]
async fn response_assertions_check_real_redirect_download_and_validation_responses() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(
            Routing::default().api(|| Route::get("/{kind}", assertions).map(|_| ())),
        )
    })
    .unwrap();
    let redirect = app.get("/api/redirect").await.unwrap();
    redirect.assert_redirect_to("/destination");
    let download = app.get("/api/download").await.unwrap();
    download.assert_download_php(Some("report.txt"));
    let errors = app.get("/api/errors").await.unwrap();
    errors
        .assert_json_validation_errors(&["email"])
        .assert_json_structure(json!({"rows":{"*":["id"]}}))
        .assert_json_path("rows.1.id", json!(2));
    for result in [
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            redirect.assert_redirect_to("/wrong");
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            download.assert_download_php(Some("wrong.txt"));
        })),
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            errors.assert_json_validation_errors(&["missing"]);
        })),
    ] {
        assert!(result.is_err());
    }
}
#[tokio::test]
async fn broad_accept_prefers_json_and_preserves_explicit_media_types() {
    let mut app = TestApp::create(|builder| {
        builder
            .prefers_json_responses(true)
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"env":"testing","locale":"en","key":"12345678901234567890123456789012"}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"alignment-session"}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| Route::get("/check", seeded).map(|_| ())))
    })
    .unwrap();
    for (accept, expected) in [
        ("", true),
        ("*/*", true),
        ("application/*;q=0.5, */*", true),
        ("text/html", false),
        ("application/json", true),
        ("text/html, */*", false),
    ] {
        app.call(
            http::Request::get("http://example.test/check")
                .header("accept", accept)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("json", json!(expected));
    }
}

fn excluded_upload(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::contracts::validation::Validator as _;
    Box::pin(async move {
        let data = openrust::validation::Data::from_request(request).await?;
        assert!(data.file("attachment").is_some());
        let rules = openrust::validation::RuleSet::parse([
            ("mode", "required"),
            ("attachment", "exclude_if:mode,skip|file"),
        ])?;
        let mut validator = openrust::support::facades::Validator::make(data, rules)?;
        for _ in 0..2 {
            let validated = validator.validate().await?;
            assert!(validated.file("attachment").is_none());
            assert!(validated.get("attachment").is_none());
        }
        Response::json(StatusCode::OK, validator.safe()?.into_value())
    })
}
#[tokio::test]
async fn excluded_multipart_file_is_removed_from_both_validated_data_and_file_projection() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::r#match(&[http::Method::POST], "/upload", excluded_upload)?;
            Ok(())
        }))
    })
    .unwrap();
    let body = "--upload\r\nContent-Disposition: form-data; name=\"mode\"\r\n\r\nskip\r\n--upload\r\nContent-Disposition: form-data; name=\"attachment\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\nfile bytes\r\n--upload--\r\n";
    app.call(
        http::Request::post("http://example.test/api/upload")
            .header("accept", "application/json")
            .header("content-type", "multipart/form-data; boundary=upload")
            .body(Body::from(body))
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_ok()
    .assert_exact_json(json!({"mode":"skip"}));
}

#[tokio::test]
async fn explicit_exception_policy_overrides_json_preference_after_middleware_replacement() {
    let mut app = TestApp::create(|builder| {
        builder
            .prefers_json_responses(true)
            .with_middleware(|middleware, _| {
                *middleware = Default::default();
            })
            .with_exceptions(|exceptions| {
                exceptions.should_render_json_when(|_, _| false);
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/fail", reject_request)?;
                Ok(())
            }))
    })
    .unwrap();
    let response = app.get("http://example.test/api/fail").await.unwrap();
    response.assert_status(StatusCode::FORBIDDEN);
    assert!(response.try_json::<serde_json::Value>().is_err());
}

fn reject_request(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Err(HttpError::AuthorizationDenied("拒绝".into())) })
}

fn streaming_input(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use futures_util::StreamExt as _;

    Box::pin(async move {
        let input = request.take_streaming_body()?;
        futures_util::pin_mut!(input);
        let mut bytes = Vec::new();
        while let Some(chunk) = input.next().await {
            bytes.extend_from_slice(&chunk?);
        }
        assert!(request.take_streaming_body().is_err());
        Response::json(
            StatusCode::OK,
            json!({"body": String::from_utf8(bytes).unwrap()}),
        )
    })
}

#[tokio::test]
async fn streaming_body_is_opt_in_bounded_and_skips_form_method_override() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::group(openrust::routing::RouteGroup::new(), |router| {
                router
                    .post("/streaming-input", streaming_input)
                    .streaming_body(20);
                router.delete("/ordinary-input", || async {
                    Response::empty(StatusCode::NO_CONTENT)
                });
                Ok(())
            })
        }))
    })
    .unwrap();
    let form = "_method=DELETE&k=+a+";
    for path in ["streaming-input", "ordinary-input"] {
        let response = app
            .call(
                http::Request::post(format!("http://example.test/api/{path}"))
                    .header("content-type", "application/x-www-form-urlencoded")
                    .header("content-length", form.len())
                    .body(Body::from(form))
                    .unwrap(),
            )
            .await
            .unwrap();
        if path == "streaming-input" {
            response.assert_ok().assert_json_path("body", json!(form));
        } else {
            response.assert_status(StatusCode::NO_CONTENT);
        }
    }
    let content = "123456789012345678901";
    for declared in [false, true] {
        let mut request = http::Request::post("http://example.test/api/streaming-input");
        if declared {
            request = request.header("content-length", content.len());
        }
        app.call(request.body(Body::from(content)).unwrap())
            .await
            .unwrap()
            .assert_status(StatusCode::PAYLOAD_TOO_LARGE);
    }
}

fn scoped_view() -> openrust::view::View {
    openrust::support::facades::View::share("shared", "request").unwrap();
    openrust::view::view("row", ())
}
fn default_view() -> openrust::view::View {
    openrust::view::view("row", ())
}

struct SharedViewDefaults(&'static str);

impl openrust::support::ServiceProvider for SharedViewDefaults {
    fn boot<'a>(
        &'a mut self,
        _: &'a openrust::foundation::Application,
    ) -> HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            openrust::support::facades::View::share("shared", self.0)?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn shared_view_data_preserves_provider_defaults_and_request_isolation() {
    let fixture = |label| {
        let app = TestApp::create(|builder| {
            builder
                .with_providers(vec![Box::new(SharedViewDefaults(label))])
                .with_route_files(Routing::default().api(|| {
                    Route::get("/one", scoped_view)?;
                    Route::get("/default", default_view)?;
                    Ok(())
                }))
        })
        .unwrap();
        let views = app.root().join("resources/views");
        std::fs::create_dir_all(&views).unwrap();
        std::fs::write(views.join("row.blade.html"), "{{ $shared }}").unwrap();
        app
    };
    let mut app = fixture("boot");
    app.boot().await.unwrap();
    let mut another = fixture("other application");
    another
        .get("http://example.test/api/default")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("other application");
    app.get("http://example.test/api/one")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("request");
    app.get("http://example.test/api/default")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("boot");
}
