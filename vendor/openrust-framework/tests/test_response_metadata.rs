use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::eloquent::{Collection, Model, ModelMetadata, ModelState},
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode, StreamedJson},
    routing::{RouteGroup, RouteHandler, RouteParameter, SignatureMode},
    support::facades::{Route, Url},
    testing::{ResponseCaptureOptions, ResponseOffset, TestApp, TestResponse, ViewExpectation},
    url::RouteParams,
    view::ViewValue,
};
use serde_json::json;
use std::{
    convert::Infallible,
    panic::{AssertUnwindSafe, catch_unwind},
};

fn target(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::from("ok")) })
}
async fn handler_target() -> &'static str {
    "report"
}

async fn ambiguous_target() -> &'static str {
    "ambiguous"
}

async fn missing_target() -> &'static str {
    "missing"
}

fn redirect(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mode = request.route("mode").unwrap();
        if mode == "opaque-location" {
            return Ok(Response::new((StatusCode::FOUND, Body::empty())).header(
                http::header::LOCATION,
                http::HeaderValue::from_bytes(b"/\xff").unwrap(),
            ));
        }
        if mode == "utf8-location" {
            return Ok(Response::new((StatusCode::FOUND, Body::empty())).header(
                http::header::LOCATION,
                http::HeaderValue::from_bytes("/api/target/中文".as_bytes()).unwrap(),
            ));
        }
        if mode == "missing-location" {
            return Ok(Response::new((StatusCode::FOUND, Body::empty())));
        }
        let status = match mode {
            "multiple-choices" => StatusCode::MULTIPLE_CHOICES,
            "created" => StatusCode::CREATED,
            _ => StatusCode::FOUND,
        };
        let params = [RouteParameter::named("id", "a b")];
        let location = match mode {
            "back" => Url::previous(request, None)?,
            "route" => Url::route("target", &params, true)?,
            "action" => Url::action("TargetController@show", &params, true)?,
            "signed" => Url::signed_route("target", &params, None, SignatureMode::Absolute)?,
            "relative" => Url::signed_route("target", &params, None, SignatureMode::Relative)?,
            "handler" => openrust::url::route(handler_target, "a b")?,
            "handler-relative" => "../handler-target/a%20b".into(),
            "handler-signed" => openrust::url::signed_route(handler_target, "a b")?,
            "handler-signed-duplicate" => {
                let signed = openrust::url::signed_route(handler_target, "a b")?;
                signed.replacen("signature=", "signature=invalid&signature=", 1)
            }
            "handler-signed-relative" => {
                let signed = openrust::url::signed_route(
                    handler_target,
                    [("id", "a b"), ("filter", "a+b"), ("filter", "c d")],
                )?;
                let signed = url::Url::parse(&signed).unwrap();
                format!("../handler-target/a%20b?{}", signed.query().unwrap())
            }
            "handler-temporary" => openrust::url::temporary_signed_route(
                handler_target,
                std::time::Duration::from_secs(60),
                "a b",
            )?,
            "invalid-location" => "/path with spaces".into(),
            "relative-location" => "details?q=1".into(),
            "cross-origin" => "https://elsewhere.example/api/target/details".into(),
            "tampered" => format!(
                "{}&changed=1",
                Url::signed_route("target", &params, None, SignatureMode::Absolute)?
            ),
            _ => "/api/target/other".into(),
        };
        Ok(Response::new((status, Body::empty()))
            .header(http::header::LOCATION, location.parse().unwrap()))
    })
}
fn stream(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        match request.route("mode").unwrap() {
            "plain" => Ok(Response::stream(
                StatusCode::OK,
                futures_util::stream::iter([Ok::<_, Infallible>("first"), Ok("second")]),
            )),
            "json" => Ok(Response::stream_json(
                StatusCode::OK,
                StreamedJson::value(json!({"name":"中文/路径","n":1.0}))?,
            )),
            "error" => Ok(Response::stream(
                StatusCode::OK,
                futures_util::stream::iter([Ok("first"), Err(std::io::Error::other("流读取失败"))]),
            )),
            "replaced" => {
                let mut response = Response::stream(
                    StatusCode::OK,
                    futures_util::stream::iter([Ok::<_, Infallible>("old")]),
                );
                response.set_content("new");
                Ok(response)
            }
            _ => Ok(Response::from("firstsecond")),
        }
    })
}
fn cookie_response(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let mut response = Response::from("cookies");
        for value in [
            "old=x; expires=Sat, 01 Jan 2000 00:00:00 GMT; Path=/",
            "future=x; expires=Fri, 01 Jan 2100 00:00:00 GMT; Path=/",
            "session=x; Path=/",
            "short=x; Max-Age=120; Path=/",
            "gone=x; Max-Age=-10; Path=/",
            "at-receipt=x; Expires=Sun, 22 Nov 2026 01:00:00 GMT; Path=/",
            "deleted=x; Max-Age=0; Expires=Sat, 01 Jan 2000 00:00:00 GMT; Path=/",
            "overridden=x; Expires=Fri, 01 Jan 2100 00:00:00 GMT; Max-Age=0; Path=/",
            "renewed=x; Max-Age=120; Expires=Sat, 01 Jan 2000 00:00:00 GMT; Path=/",
            "quoted=x; Expires = \"Sat, 01 Jan 2000 00:00:00 GMT\"; Path=/",
            "spaced=x; Max-Age = 120; Path=/",
            "preferences=Ada%20Lovelace; Path=/team; Domain=example.test; Secure; HttpOnly; SameSite=Strict; Partitioned",
            "quoted-name = \"Ada%20Lovelace\" ; Path=/team",
        ] {
            response
                .parts_mut()
                .headers
                .append(http::header::SET_COOKIE, value.parse().unwrap());
        }
        let encrypter = openrust::support::facades::App::make::<
            dyn openrust::contracts::encryption::Encrypter,
        >()
        .await
        .unwrap();
        let mut clear =
            openrust::cookie::CookieValuePrefix::create("protected", encrypter.get_key()).to_vec();
        clear.extend(b"private");
        let ciphertext = encrypter.encrypt_string(&clear).unwrap();
        response.parts_mut().headers.append(
            http::header::SET_COOKIE,
            format!("protected={ciphertext}; Path=/team; HttpOnly")
                .parse()
                .unwrap(),
        );
        Ok(response)
    })
}
struct CardRecord(ModelState);

impl Model for CardRecord {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("card_records");
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

fn card_record(id: impl Into<openrust::database::Value>, name: &str) -> CardRecord {
    let mut record = CardRecord::new_instance(Default::default()).unwrap();
    record.set_attribute("id", id).set_attribute("name", name);
    record
}

fn page() -> openrust::view::View {
    let records = Collection::from_entries([
        ("featured", card_record(7_i64, "Ada")),
        ("3", card_record(9_i64, "Grace")),
    ]);
    openrust::view::view("card", ())
        .with("user", json!({"name":"Ada","nil":null}))
        .with(
            "record",
            ViewValue::from_model(&card_record(7_i64, "Ada")).unwrap(),
        )
        .with("record_json", json!({"id":7,"name":"Ada"}))
        .with(
            "records",
            ViewValue::from_model_collection(&records).unwrap(),
        )
        .with(
            "empty_records",
            ViewValue::from_model_collection(&Collection::<CardRecord>::new(Vec::new())).unwrap(),
        )
        .with("empty_json", json!([]))
        .with("offset", json!({"nested": "inner"}))
        .with("offset.nested", "top-level")
        .with("01", "literal")
        .with("1", ViewValue::Null)
        .with("-4", "negative")
        .with("number", f64::INFINITY)
}
fn app() -> TestApp {
    TestApp::create(|builder|builder.with_config(|_,_|Ok([
    ("app".into(),json!({"env":"testing","locale":"en","fallback_locale":"en","url":"http://example.test","key":"12345678901234567890123456789012"}))
].into())).with_routing(Routing::default().api(||Route::group(RouteGroup::new(),|router| {
    router.post("/encoding/{mode}",encoding)?;
    router.get("/file",file_response)?;
    router.get("/download/{mode}",download_response)?;
    router.get("/target/{id}",target)?.name("target").set_action("TargetController@show")?;
    router.get("/redirect/{mode}",redirect)?;
    router.get("/handler-target/{id}",handler_target)?;
    router.get("/ambiguous/a",ambiguous_target)?;
    router.get("/ambiguous/b",ambiguous_target)?;
    router.get("/stream/{mode}",stream)?;
    router.get("/cookies",cookie_response)?;
    router.get("/view",page)?;
    router.get("/offset/{kind}",offset_response)?;
    Ok(())
})))).unwrap()
}

fn offset_response(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let value = match request.route("kind").unwrap() {
            "array" => json!([false, null]),
            "string" => json!("aé"),
            "invalid" => return Ok(Response::from("{invalid")),
            _ => json!({"nested": {"key": "nested"}, "nested.key": "literal", "null": null}),
        };
        Response::json(StatusCode::OK, value)
    })
}

#[tokio::test]
async fn response_offsets_read_literal_top_level_keys_and_preserve_null() {
    let mut app = app();
    app.boot().await.unwrap();
    let views = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(views.join("card.blade.html"), "{{ $user['name'] }}").unwrap();

    let object = app.get("/api/offset/object").await.unwrap();
    assert_eq!(
        object.offset_get("nested.key"),
        Some(ResponseOffset::Json(&json!("literal")))
    );
    assert_eq!(
        object.offset_get("null"),
        Some(ResponseOffset::Json(&json!(null)))
    );
    assert!(!object.offset_exists("null"));
    assert_eq!(object.offset_get("missing"), None);

    let array = app.get("/api/offset/array").await.unwrap();
    assert_eq!(
        array.offset_get("0"),
        Some(ResponseOffset::Json(&json!(false)))
    );
    assert!(array.offset_exists("0"));
    assert!(!array.offset_exists("1"));
    assert_eq!(array.offset_get("01"), None);
    assert_eq!(array.offset_get("-1"), None);

    let string = app.get("/api/offset/string").await.unwrap();
    assert_eq!(string.offset_get(" +01 "), Some(ResponseOffset::Byte(0xc3)));
    assert_eq!(string.offset_get("-1"), Some(ResponseOffset::Byte(0xa9)));
    assert_eq!(
        string.offset_get("\u{000b}1\u{000b}"),
        Some(ResponseOffset::Byte(0xc3))
    );
    assert!(!string.offset_exists("\u{00a0}1\u{00a0}"));
    assert_eq!(string.offset_get("3"), None);
    assert_eq!(string.offset_get("text"), None);

    let view = app.get("/api/view").await.unwrap();
    assert_eq!(
        view.offset_get("offset.nested"),
        Some(ResponseOffset::View(&ViewValue::from("top-level")))
    );
    assert_eq!(
        view.offset_get("1"),
        Some(ResponseOffset::View(&ViewValue::Null))
    );
    assert!(!view.offset_exists("1"));
    assert!(view.offset_exists("01"));
    assert_eq!(view.offset_get("user.nil"), None);

    let invalid = app.get("/api/offset/invalid").await.unwrap();
    fails(&invalid, |response| {
        response.offset_exists("key");
    });
}

fn fails(response: &TestResponse, assertion: impl FnOnce(&TestResponse)) {
    assert!(catch_unwind(AssertUnwindSafe(|| assertion(response))).is_err());
}

#[tokio::test]
async fn redirect_assertions_require_redirection_status_and_readable_location() {
    let mut app = app();
    app.get("/api/redirect/multiple-choices")
        .await
        .unwrap()
        .assert_status(StatusCode::MULTIPLE_CHOICES)
        .assert_redirect()
        .assert_redirect_to("/api/target/other");
    let created = app.get("/api/redirect/created").await.unwrap();
    created
        .assert_status(StatusCode::CREATED)
        .assert_location("/api/target/other");
    fails(&created, |response| {
        response.assert_redirect();
    });
    fails(&created, |response| {
        response.assert_redirect_to("/api/target/other");
    });
    let missing = app.get("/api/redirect/missing-location").await.unwrap();
    missing.assert_status(StatusCode::FOUND);
    fails(&missing, |response| {
        response.assert_redirect();
    });
    fails(&missing, |response| {
        response.assert_redirect_to("http://example.test");
    });
    let opaque = app.get("/api/redirect/opaque-location").await.unwrap();
    fails(&opaque, |response| {
        response.assert_redirect();
    });
    let utf8 = app.get("/api/redirect/utf8-location").await.unwrap();
    utf8.assert_location("http://example.test/api/target/中文");
    fails(&utf8, |response| {
        response.assert_redirect();
    });
    fails(&utf8, |response| {
        response.assert_location("/api/target/其他");
    });
}

#[tokio::test]
async fn redirect_assertions_use_actual_route_action_parameters_and_signatures() {
    let mut app = app();
    let params = [RouteParameter::named("id", "a b")];
    let response = app
        .get("/api/redirect/route")
        .await
        .unwrap()
        .with_exceptions([openrust::contracts::debug::SharedException::new(
            std::io::Error::other("redirect-generation-diagnostic"),
        )]);
    type RedirectCheck = fn(&TestResponse);
    let checks: [(&str, RedirectCheck); 2] = [
        ("无法生成预期路由", |response| {
            response.assert_redirect_to_named_route("missing", &[]);
        }),
        ("无法生成预期动作地址", |response| {
            response.assert_redirect_to_action("MissingController@show", &[]);
        }),
    ];
    for (expected, check) in checks {
        let failure = catch_unwind(AssertUnwindSafe(|| check(&response)))
            .unwrap_err()
            .downcast::<String>()
            .unwrap();
        assert!(failure.contains(expected));
        assert!(failure.contains("redirect-generation-diagnostic"));
    }
    for mode in ["route", "action"] {
        let response = app.get(&format!("/api/redirect/{mode}")).await.unwrap();
        response
            .assert_redirect_contains("/api/target/")
            .assert_redirect_contains("")
            .assert_redirect_to_named_route("target", &params)
            .assert_redirect_to_action("TargetController@show", &params)
            .assert_location("http://example.test/api/target/a%20b");
        for uri in ["/API/target/", "wrong"] {
            fails(&response, |response| {
                response.assert_redirect_contains(uri);
            });
        }
        fails(&response, |response| {
            response
                .assert_redirect_to_named_route("target", &[RouteParameter::named("id", "wrong")]);
        });
    }
    app.get("/api/redirect/signed")
        .await
        .unwrap()
        .assert_redirect_to_named_signed_route(Some("target"), &params, true);
    app.get("/api/redirect/relative")
        .await
        .unwrap()
        .assert_redirect_to_named_signed_route(Some("target"), &params, false);
    for (mode, name, parameters, expected) in [
        ("invalid-location", None, &[][..], "签名重定向地址无效"),
        (
            "signed",
            Some("missing-route"),
            &[][..],
            "无法生成预期签名路由",
        ),
        ("tampered", None, &[][..], "重定向签名无效或已过期"),
        (
            "signed",
            Some("target"),
            &[RouteParameter::named("id", "wrong")][..],
            "签名重定向路由不匹配",
        ),
    ] {
        let response = app
            .get(&format!("/api/redirect/{mode}"))
            .await
            .unwrap()
            .with_exceptions([openrust::contracts::debug::SharedException::new(
                std::io::Error::other("signed-redirect-diagnostic"),
            )]);
        let failure = catch_unwind(AssertUnwindSafe(|| {
            response.assert_redirect_to_named_signed_route(name, parameters, true)
        }))
        .unwrap_err()
        .downcast::<String>()
        .unwrap();
        assert!(failure.contains(expected));
        assert!(failure.contains("signed-redirect-diagnostic"));
    }
    let response = app.get("/api/target/1").await.unwrap();
    fails(&response, |response| {
        response.assert_redirect_to_named_route("target", &params);
    });
}

#[tokio::test]
async fn stream_metadata_distinguishes_buffered_and_streamed_bodies_and_propagates_errors() {
    let mut app = app();
    let response = app.get("/api/stream/plain").await.unwrap();
    response
        .assert_streamed()
        .assert_streamed_content("firstsecond")
        .assert_streamed_content("firstsecond");
    fails(&response, |response| {
        response.assert_not_streamed();
    });
    fails(&response, |response| {
        response.assert_streamed_content("wrong");
    });
    for mode in ["buffered", "replaced"] {
        let response = app
            .get(&format!("/api/stream/{mode}"))
            .await
            .unwrap()
            .with_exceptions([openrust::contracts::debug::SharedException::new(
                std::io::Error::other("stream-response-diagnostic"),
            )]);
        response.assert_not_streamed();
        fails(&response, |response| {
            response.assert_streamed();
        });
        let failure = catch_unwind(AssertUnwindSafe(|| response.streamed_content())).unwrap_err();
        let message = failure.downcast::<String>().unwrap();
        assert!(message.contains("响应不是流响应或文件响应"));
        assert!(message.contains("stream-response-diagnostic"));
    }
    let streamed_json = app.get("/api/stream/json").await.unwrap();
    streamed_json
        .assert_streamed()
        .assert_streamed_json_content(&json!({"name":"中文/路径","n":1.0}));
    assert_eq!(
        streamed_json.decode_response_json().unwrap()["name"],
        "中文/路径"
    );
    assert_eq!(streamed_json.json_at(Some("name")).unwrap(), "中文/路径");
    assert_eq!(
        streamed_json.collect(Some("name")).unwrap().get(0),
        Some(&json!("中文/路径"))
    );
    assert!(app.get("/api/stream/error").await.is_err());
    app.get("/api/stream/plain")
        .await
        .unwrap()
        .assert_streamed_content("firstsecond");
}

#[tokio::test]
async fn base_response_capture_preserves_stream_metadata_and_limits() {
    let response = || {
        Response::stream(
            StatusCode::ACCEPTED,
            futures_util::stream::iter([Ok::<_, Infallible>("abc"), Ok("def")]),
        )
    };
    TestResponse::from_base_response(response(), ResponseCaptureOptions::default())
        .await
        .unwrap()
        .assert_status(StatusCode::ACCEPTED)
        .assert_streamed()
        .assert_streamed_content("abcdef");
    let limited = ResponseCaptureOptions {
        max_bytes: 5,
        ..ResponseCaptureOptions::default()
    };
    assert!(
        TestResponse::from_base_response(response(), limited)
            .await
            .is_err()
    );
    let pending = Response::stream(
        StatusCode::OK,
        futures_util::stream::pending::<Result<&str, Infallible>>(),
    );
    let deadline = ResponseCaptureOptions {
        timeout: std::time::Duration::from_millis(10),
        ..ResponseCaptureOptions::default()
    };
    assert!(
        TestResponse::from_base_response(pending, deadline)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn cookie_expiration_checks_past_future_session_and_missing_cookies() {
    let mut app = app();
    let response = app.get("/api/cookies").await.unwrap();
    let cookie = response.get_cookie("preferences", false).unwrap().unwrap();
    assert_eq!(cookie.value(), Some("Ada Lovelace"));
    assert_eq!(cookie.get_path(), "/team");
    assert_eq!(cookie.get_domain(), Some("example.test"));
    assert_eq!(cookie.get_secure(), Some(true));
    assert!(cookie.get_http_only());
    assert!(cookie.partitioned());
    assert_eq!(
        cookie.get_same_site(),
        Some(openrust::cookie::SameSite::Strict)
    );
    assert!(response.get_cookie("absent", false).unwrap().is_none());
    assert!(response.get_cookie("preferences", true).is_err());
    let protected = response.get_cookie("protected", true).unwrap().unwrap();
    assert_eq!(protected.value(), Some("private"));
    assert_eq!(protected.get_path(), "/team");
    assert_ne!(
        response
            .get_cookie("protected", false)
            .unwrap()
            .unwrap()
            .value(),
        protected.value()
    );
    assert_eq!(response.cookie("protected").as_deref(), Some("private"));
    assert_eq!(
        response.cookie("preferences").as_deref(),
        Some("Ada Lovelace")
    );
    assert_eq!(response.cookie("absent"), None);
    type CookieAssertion = for<'response, 'name, 'value> fn(
        &'response TestResponse,
        &'name str,
        &'value str,
    ) -> &'response TestResponse;
    let assert_cookie: CookieAssertion = TestResponse::assert_cookie;
    assert_cookie(&response, "protected", "private");
    response
        .assert_cookie_present("protected")
        .assert_cookie_present("session")
        .assert_cookie_present("renewed")
        .assert_cookie("protected", "private")
        .assert_cookie("preferences", "Ada Lovelace")
        .assert_cookie("quoted-name", &String::from("Ada Lovelace"))
        .assert_cookie("renewed", "x")
        .assert_encrypted_cookie("protected", Some("private"));
    for name in ["old", "gone", "deleted", "overridden", "absent"] {
        fails(&response, |response| {
            response.assert_cookie_present(name);
        });
        fails(&response, |response| {
            response.assert_cookie(name, "x");
        });
    }
    response
        .assert_plain_cookie("quoted-name", Some("Ada Lovelace"))
        .assert_cookie_expired("old")
        .assert_cookie_expired("gone")
        .assert_cookie_not_expired("future")
        .assert_cookie_not_expired("session")
        .assert_cookie_not_expired("short")
        .assert_cookie_missing("absent");
    assert_eq!(
        response
            .get_cookie("quoted-name", false)
            .unwrap()
            .unwrap()
            .value(),
        Some("Ada Lovelace")
    );
    let response = response.with_exceptions([openrust::contracts::debug::SharedException::new(
        std::io::Error::other("cookie-diagnostic"),
    )]);
    let checks: [fn(&TestResponse) -> &TestResponse; 7] = [
        |response| response.assert_encrypted_cookie("protected", Some("wrong")),
        |response| response.assert_encrypted_cookie("preferences", Some("wrong")),
        |response| response.assert_plain_cookie("preferences", Some("wrong")),
        |response| response.assert_plain_cookie("absent", None),
        |response| response.assert_cookie_expired("future"),
        |response| response.assert_cookie_not_expired("old"),
        |response| response.assert_cookie_missing("session"),
    ];
    for check in checks {
        let failure = catch_unwind(AssertUnwindSafe(|| check(&response)));
        let detail = failure.unwrap_err().downcast::<String>().unwrap();
        assert!(detail.contains("cookie-diagnostic"));
    }
    for name in ["future", "session", "short", "absent"] {
        fails(&response, |response| {
            response.assert_cookie_expired(name);
        });
    }
    for name in ["old", "gone", "absent"] {
        fails(&response, |response| {
            response.assert_cookie_not_expired(name);
        });
    }
    fails(&response, |response| {
        response.assert_cookie_missing("session");
    });
}

#[tokio::test]
async fn view_assertions_retain_actual_creator_composer_shared_and_native_values() {
    let mut app = app();
    app.boot().await.unwrap();
    let root = app.app().base_path().to_path_buf();
    std::fs::create_dir_all(root.join("resources/views")).unwrap();
    std::fs::write(
        root.join("resources/views/card.blade.html"),
        "{{ $user['name'] }} {{ $created }} {{ $composed }} {{ $shared }} {{ $record->name }} @foreach($records as $key => $item){{ $key }}={{ $item->name }};@endforeach @each('card_item', $records, 'item')",
    )
    .unwrap();
    std::fs::write(
        root.join("resources/views/card_item.blade.html"),
        "{{ $item->name }};",
    )
    .unwrap();
    let factory = app
        .app()
        .container()
        .make::<openrust::view::Factory>()
        .unwrap();
    factory.share("shared", "shared");
    factory.creator("card", |view| {
        view.data_mut().insert("created".into(), "creator".into());
        Ok(())
    });
    factory.composer("card", |view| {
        view.data_mut().insert("composed".into(), "composer".into());
        Ok(())
    });
    let response = app.get("/api/view").await.unwrap();
    response
        .assert_ok()
        .assert_view_is("card")
        .assert_content("Ada creator composer shared Ada featured=Ada;3=Grace; Ada;Grace;")
        .assert_view_has("user.name", "Ada")
        .assert_view_has("user.nil", serde_json::Value::Null)
        .assert_view_has("created", "creator")
        .assert_view_has("composed", "composer")
        .assert_view_has_php("shared", Some(&"shared".into()))
        .assert_view_has_php("number", Some(&f64::INFINITY.into()))
        .assert_view_has_where("user.name", |value| value.as_str() == Some("Ada"))
        .assert_view_has_where("user.nil", ViewValue::is_null)
        .assert_view_has_where("user.other", ViewValue::is_null)
        .assert_view_missing("user.other")
        .assert_view_missing("shared")
        .assert_view_present("user.nil")
        .assert_view_present("created")
        .assert_view_present("composed")
        .assert_view_has("user", json!({"name":"Ada", "nil":null}))
        .assert_view_has("user.nil", Option::<u64>::None)
        .assert_view_has("record.name", "Ada")
        .assert_view_where("user.name", |name: String| name == "Ada")
        .assert_view_where("user.nil", |value: Option<String>| value.is_none());
    fails(&response, |response| {
        response.assert_view_present("shared");
    });
    fails(&response, |response| {
        response.assert_view_present("user.other");
    });
    fails(&response, |response| {
        response.assert_view_has("shared", "shared");
    });
    fails(&response, |response| {
        response.assert_view_has("user.other", Option::<u64>::None);
    });
    fails(&response, |response| {
        response.assert_view_has("user.name", 0);
    });
    fails(&response, |response| {
        response.assert_view_missing_php("shared");
    });
    fails(&response, |response| {
        response.assert_view_where("user.name", |_: u64| true);
    });
    let read: for<'response, 'key> fn(
        &'response TestResponse,
        &'key str,
    ) -> Option<&'response serde_json::Value> = TestResponse::view_data;
    let present = read(&response, "user.name");
    assert_eq!(present, Some(&json!("Ada")));
    assert_eq!(
        response.view_data("user.nil"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(response.view_data("created"), Some(&json!("creator")));
    assert_eq!(response.view_data("composed"), Some(&json!("composer")));
    assert_eq!(response.view_data("record.name"), Some(&json!("Ada")));
    assert_eq!(
        response.view_data("records.featured.name"),
        Some(&json!("Ada"))
    );
    response.assert_view_where("record.name", |name: String| name == "Ada");
    assert!(response.view_snapshot(Some("record")).to_json().is_err());
    assert!(response.view_data("shared").is_none());
    assert!(response.view_data("user.other").is_none());
    let name = String::from("user.name");
    assert!(std::ptr::eq(
        present.unwrap(),
        response.view_data(&name).unwrap()
    ));
    let same_row = card_record(7_i64, "Updated");
    response
        .assert_view_has_model("record", &same_row)
        .assert_view_has_php("record", Some(&ViewValue::from_model(&same_row).unwrap()));
    let mut other_table = card_record(7_i64, "Ada");
    other_table.set_table("other_cards");
    let database = openrust::database::DatabaseManager::new(
        std::sync::Arc::new(openrust::config::Repository::new(
            [(
                "database".into(),
                json!({"default":"alternate","connections":{"alternate":{"driver":"sqlite","database":":memory:"}}}),
            )]
            .into(),
        )),
        root,
    );
    let connection = database.connection(None).unwrap();
    let mut other_connection =
        CardRecord::new_instance_on(&connection, Default::default()).unwrap();
    other_connection.set_attribute("id", 7_i64);
    for expected in [
        card_record(8_i64, "Ada"),
        card_record("7", "Ada"),
        other_table,
        other_connection,
    ] {
        fails(&response, |response| {
            response.assert_view_has_model("record", &expected);
        });
    }
    fails(&response, |response| {
        response.assert_view_has_model("record_json", &same_row);
    });
    let reordered = Collection::from_entries([
        ("3", card_record(9_i64, "Updated")),
        ("featured", card_record(7_i64, "Updated")),
    ]);
    let empty = Collection::<CardRecord>::new(Vec::new());
    let dense = Collection::new(vec![card_record(7_i64, "Ada")]);
    assert_eq!(
        ViewValue::from_model_collection(&empty)
            .unwrap()
            .to_json()
            .unwrap(),
        json!([])
    );
    assert_eq!(
        ViewValue::from_model_collection(&dense)
            .unwrap()
            .to_json()
            .unwrap(),
        json!([{"id":7,"name":"Ada"}])
    );
    assert_eq!(
        ViewValue::from_model_collection(&reordered)
            .unwrap()
            .to_json()
            .unwrap(),
        json!({"3":{"id":9,"name":"Updated"},"featured":{"id":7,"name":"Updated"}})
    );
    response
        .assert_view_has_model_collection("records", &reordered)
        .assert_view_has_php(
            "records",
            Some(&ViewValue::from_model_collection(&reordered).unwrap()),
        )
        .assert_view_has_model_collection("empty_records", &empty);
    fails(&response, |response| {
        response.assert_view_has_model_collection("empty_json", &empty);
    });
    fails(&response, |response| {
        response.assert_view_has_model_collection("records", &empty);
    });
    for wrong in [
        Collection::from_entries([
            ("featured", card_record(9_i64, "Ada")),
            ("3", card_record(7_i64, "Grace")),
        ]),
        Collection::from_entries([
            ("other", card_record(7_i64, "Ada")),
            ("3", card_record(9_i64, "Grace")),
        ]),
    ] {
        fails(&response, |response| {
            response.assert_view_has_model_collection("records", &wrong);
        });
    }
    assert_eq!(response.view_snapshot(Some("user"))["name"], "Ada");
    assert_eq!(response.view_snapshot(None)["created"], "creator");
    assert_eq!(response.view_snapshot(None)["shared"], "shared");
    fails(&response, |response| {
        response.view_snapshot(Some("absent"));
    });
    let response = response.with_exceptions([openrust::contracts::debug::SharedException::new(
        std::io::Error::other("view-diagnostic"),
    )]);
    let checks: [fn(&TestResponse); 3] = [
        |response| {
            response.assert_view_is("unexpected");
        },
        |response| {
            response.assert_view_has("user.name", "unexpected");
        },
        |response| {
            response.assert_view_missing("user.name");
        },
    ];
    for check in checks {
        let failure = catch_unwind(AssertUnwindSafe(|| check(&response)));
        assert!(
            failure
                .unwrap_err()
                .downcast::<String>()
                .unwrap()
                .contains("view-diagnostic")
        );
    }
    response
        .assert_view_has_all(&ViewValue::from(json!(["created", "shared"])))
        .assert_view_has_all(&ViewValue::from(json!([1, -4, "01"])))
        .assert_view_has_all(&ViewValue::from(json!([
            "created",
            ["shared", {"0": -4, "01": "literal"}, []]
        ])))
        .assert_view_has_all(&ViewValue::from(json!({"0": 1, "-2": -4, "01": "literal"})))
        .assert_view_has_all(&ViewValue::from(json!({"composed":"composer"})))
        .assert_view_has_all(&ViewValue::from(
            json!({"0":"created","composed":"composer","-2":"user.nil","01":"literal"}),
        ));
    fails(&response, |response| {
        response.assert_view_has_all(&ViewValue::from(json!({"0":"user.other","01":"literal"})));
    });
    let expected_name = "Ada";
    response.assert_view_has_all_with([
        ViewExpectation::Present("created"),
        ViewExpectation::Equals("composed", &ViewValue::from("composer")),
        ViewExpectation::Matches("user.name", &|value| value.as_str() == Some(expected_name)),
        ViewExpectation::Matches("user.nil", &ViewValue::is_null),
        ViewExpectation::Matches("user.other", &ViewValue::is_null),
    ]);
    let after_failure = std::cell::Cell::new(false);
    fails(&response, |response| {
        response.assert_view_has_all_with([
            ViewExpectation::Matches("user.name", &ViewValue::is_null),
            ViewExpectation::Matches("created", &|_| {
                after_failure.set(true);
                true
            }),
        ]);
    });
    assert!(!after_failure.get());
    for keys in [
        json!([2]),
        json!([1.5]),
        json!([["user.other"]]),
        json!({"0": {"composed": "wrong"}}),
    ] {
        fails(&response, |response| {
            response.assert_view_has_all(&ViewValue::from(keys));
        });
    }
    fails(&response, |response| {
        response.assert_view_is("other");
    });
    fails(&response, |response| {
        response.assert_view_has("user.name", "Bob");
    });
    fails(&response, |response| {
        response.assert_view_missing("user.nil");
    });
    response
        .assert_view_missing_any(&[])
        .assert_view_missing_any(&["user.nil", "user.other"])
        .assert_view_missing_any(&["user.other", "created"]);
    fails(&response, |response| {
        response.assert_view_missing_any(&["created", "user.nil"]);
    });
    fails(&response, |response| {
        response.assert_view_has_where("user.name", ViewValue::is_null);
    });
    let plain = app.get("/api/target/1").await.unwrap();
    plain.assert_view_missing("user.name");
    fails(&plain, |response| {
        response.assert_view_has("user.name", serde_json::Value::Null);
    });
    fails(&plain, |response| {
        response.assert_view_missing_any(&[]);
    });
    fails(&plain, |response| {
        response.assert_view_is("card");
    });
    let called = std::cell::Cell::new(false);
    fails(&plain, |response| {
        response.assert_view_has_where("user.name", |_| {
            called.set(true);
            true
        });
    });
    assert!(!called.get());
}

fn encoding(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let document: serde_json::Value =
            serde_json::from_slice(&request.body_bytes().await?).unwrap();
        if request.route("mode") == Some("stream") {
            Ok(Response::stream_json(
                StatusCode::OK,
                StreamedJson::value(document)?,
            ))
        } else {
            Response::json(StatusCode::OK, document)
        }
    })
}
fn download_response(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mode = request.route("mode").unwrap();
        if mode == "generated" {
            return Response::download(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/reference/json-schema.json"),
                Some("报告 7; \"final\".csv"),
                http::HeaderMap::new(),
                "attachment",
            )
            .await;
        }
        if mode == "absent" {
            return Ok(Response::from("report"));
        }
        let header = match mode {
            "quoted" => "attachment; filename = 'report.csv' ; size=6",
            "repeated" => {
                "attachment; filename*=UTF-8''%FF; filename=report.csv; filename*=UTF-8''other.csv"
            }
            "later" => "attachment; size=6; filename=report.csv",
            "encoded" => "attachment; filename*=UTF-8''report.csv",
            "quoted-pair" => "Attachment; filename=\"report; \\\"quoted\\\".csv\"",
            "fallback" => "attachment; filename*=ISO-8859-1''%E9.csv; filename=report.csv",
            "unicode" => "attachment; filename='报告.csv'",
            "inline" => "inline; filename=report.csv",
            _ => "attachment",
        };
        Ok(Response::from("report").header(
            http::header::CONTENT_DISPOSITION,
            http::HeaderValue::from_bytes(header.as_bytes()).unwrap(),
        ))
    })
}

#[tokio::test]
async fn download_assertions_require_the_fixed_first_filename_parameter() {
    let mut app = app();
    let response = app.get("/api/download/quoted").await.unwrap();
    let assert_download: for<'response, 'name> fn(
        &'response TestResponse,
        &'name str,
    ) -> &'response TestResponse = TestResponse::assert_download;
    assert_download(&response, "'report.csv'");
    response
        .assert_download_php(None)
        .assert_download_php(Some("report.csv"));
    app.get("/api/download/unicode")
        .await
        .unwrap()
        .assert_download_php(None)
        .assert_download_php(Some("报告.csv"));
    fails(&response, |response| {
        response.assert_download_php(Some("other.csv"));
    });
    for mode in ["later", "encoded", "missing"] {
        let response = app.get(&format!("/api/download/{mode}")).await.unwrap();
        response.assert_download_php(None);
        fails(&response, |response| {
            response.assert_download_php(Some("report.csv"));
        });
    }
    for (mode, filename) in [
        ("later", "report.csv"),
        ("encoded", "report.csv"),
        ("fallback", "report.csv"),
        ("repeated", "report.csv"),
        ("quoted-pair", "report; \"quoted\".csv"),
        ("generated", "报告 7; \"final\".csv"),
    ] {
        let response = app.get(&format!("/api/download/{mode}")).await.unwrap();
        response.assert_ok().assert_download(filename);
        fails(&response, |response| {
            response.assert_download("other.csv");
        });
    }
    for (mode, expected) in [
        ("absent", "缺少 Content-Disposition"),
        ("missing", "无法从 Content-Disposition"),
        ("encoded", "实际附件名为"),
    ] {
        let response = app.get(&format!("/api/download/{mode}")).await.unwrap();
        let failure = catch_unwind(AssertUnwindSafe(|| {
            response.assert_download("wrong.csv");
        }))
        .unwrap_err();
        let diagnostic = failure.downcast_ref::<String>().unwrap();
        assert!(diagnostic.contains(expected) && diagnostic.contains("wrong.csv"));
    }
    let inline = app.get("/api/download/inline").await.unwrap();
    fails(&inline, |response| {
        response.assert_download_php(None);
    });
    fails(&inline, |response| {
        response.assert_download("report.csv");
    });
}

fn file_response(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Response::file(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/reference/json-schema.json"),
            http::HeaderMap::new(),
        )
        .await
    })
}
#[tokio::test]
async fn json_response_encoding_matches_actual_fixed_json_and_streamed_json_responses() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("reference/test-response.json")).unwrap();
    let mut app = app();
    for case in fixture["encoding_cases"].as_array().unwrap() {
        for mode in ["default", "stream"] {
            let response = app
                .call(
                    http::Request::post(format!("/api/encoding/{mode}"))
                        .header("content-type", "application/json")
                        .body(Body::from(case["document"].to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            response
                .assert_ok()
                .assert_content(case[mode].as_str().unwrap());
            if mode == "stream" {
                response.assert_streamed();
                let passed = catch_unwind(AssertUnwindSafe(|| {
                    response.assert_streamed_json_content(&case["document"])
                }))
                .is_ok();
                assert_eq!(
                    passed,
                    case["assert_streamed_json"].as_bool().unwrap(),
                    "{case}"
                );
            } else {
                response.assert_not_streamed();
            }
        }
    }
    app.get("/api/file")
        .await
        .unwrap()
        .assert_ok()
        .assert_not_streamed()
        .assert_streamed_content(include_bytes!("reference/json-schema.json"));
}

#[tokio::test]
async fn cookie_removal_is_anchored_to_receipt_and_current_expiration_uses_the_test_clock() {
    let mut app = app();
    let instant = |text: &str| {
        openrust::support::Date::from_utc(
            text.parse::<jiff::Timestamp>().unwrap(),
            jiff::tz::TimeZone::UTC,
        )
    };
    app.travel_to(instant("2026-11-22T01:00:00Z"));
    let response = app.get("/api/cookies").await.unwrap();
    response
        .assert_cookie_not_expired("short")
        .assert_cookie("at-receipt", "x")
        .assert_cookie_not_expired("at-receipt")
        .assert_cookie_expired("quoted")
        .assert_cookie_expired("deleted")
        .assert_cookie_expired("overridden")
        .assert_cookie_expired("gone")
        .assert_cookie_not_expired("renewed")
        .assert_cookie_not_expired("spaced");
    for (name, same_expiry_as) in [("deleted", "old"), ("renewed", "short")] {
        let expires = |name| {
            response
                .get_cookie(name, false)
                .unwrap()
                .unwrap()
                .get_expires()
        };
        assert_eq!(expires(name), expires(same_expiry_as));
    }
    assert_eq!(
        response
            .get_cookie("quoted", false)
            .unwrap()
            .unwrap()
            .get_expires(),
        response
            .get_cookie("old", false)
            .unwrap()
            .unwrap()
            .get_expires()
    );
    app.travel_to(instant("2026-11-22T01:02:00Z"));
    response.assert_cookie_not_expired("short");
    app.travel_to(instant("2026-11-22T01:02:01Z"));
    for name in ["at-receipt", "short", "spaced", "renewed"] {
        response
            .assert_cookie_present(name)
            .assert_cookie(name, "x");
        fails(&response, |response| {
            response.assert_cookie_expired(name);
        });
        fails(&response, |response| {
            response.assert_cookie_not_expired(name);
        });
    }
    app.travel_to(instant("2099-12-31T23:59:00Z"));
    response.assert_cookie_not_expired("future");
    app.travel_to(instant("2100-01-01T00:01:00Z"));
    response
        .assert_cookie_present("future")
        .assert_cookie_not_expired("session");
    fails(&response, |response| {
        response.assert_cookie_expired("future");
    });
    fails(&response, |response| {
        response.assert_cookie_not_expired("future");
    });
}

#[tokio::test]
async fn redirect_back_uses_request_referer_and_rejects_wrong_destinations() {
    let mut app = app();
    for previous in ["http://example.test/from?x=1", "/relative"] {
        let response = app
            .call(
                http::Request::get("/api/redirect/back")
                    .header("referer", previous)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        response
            .assert_redirect_back()
            .assert_redirect_back_without_errors();
        fails(&response, |response| {
            response.assert_redirect_back_with_errors(&["email"]);
        });
        let wrong = app
            .call(
                http::Request::get("/api/redirect/other")
                    .header("referer", previous)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        fails(&wrong, |response| {
            response.assert_redirect_back();
        });
    }
    let missing = app.get("/api/redirect/back").await.unwrap();
    missing.assert_redirect_to("http://example.test");
    fails(&missing, |response| {
        response.assert_redirect_back();
    });

    let cross_origin = app
        .call(
            http::Request::get("/api/redirect/back")
                .header("referer", "https://elsewhere.example/form")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    cross_origin.assert_redirect_to("http://example.test");
    fails(&cross_origin, |response| {
        response.assert_redirect_back();
    });
}

#[tokio::test]
async fn native_response_accessors_follow_headers_json_and_effective_request_origin() {
    const fn status_and_headers(response: &TestResponse) -> (StatusCode, &http::HeaderMap) {
        (response.status(), response.headers())
    }

    let mut app = app();
    let response = app.get("/api/redirect/relative-location").await.unwrap();
    let (status, headers) = status_and_headers(&response);
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(headers["LOCATION"], "details?q=1");
    assert_eq!(response.header("LOCATION"), Some("details?q=1"));
    response
        .assert_header_present("location")
        .assert_redirect_to("/api/redirect/details?q=1");
    fails(&response, |response| {
        response.assert_redirect_to("/details?q=1");
    });
    fails(&response, |response| {
        response.assert_header_present("x-missing");
    });

    let response = app.get("/api/redirect/cross-origin").await.unwrap();
    response.assert_redirect_to("https://elsewhere.example/api/target/details");
    fails(&response, |response| {
        response.assert_redirect_to("/api/target/details");
    });

    let response = app.get("/api/redirect/opaque-location").await.unwrap();
    assert_eq!(response.header("location"), None);
    response.assert_header_present("location");
    fails(&response, |response| {
        response.assert_redirect_to("/api/target/details");
    });

    let response = app.get("/api/offset/object").await.unwrap();
    let count = response.json().as_object().unwrap().len();
    response.assert_json_count_at("", count);
    fails(&response, |response| {
        response.assert_json_count_at("missing", 0);
    });

    let response = TestResponse::from_base_response(
        Response::json(
            StatusCode::OK,
            json!({"data":[{"tags":["example"]},{"tags":[]}]}),
        )
        .unwrap(),
        ResponseCaptureOptions::default(),
    )
    .await
    .unwrap();
    response
        .assert_json_count_at("data", 2)
        .assert_json_count_at("data.0.tags", 1);
    fails(&response, |response| {
        response.assert_json_count_at("data.0.tags.0", 7);
    });
    fails(&response, |response| {
        response.assert_json_count_at("data.*.tags", 2);
    });

    let response = TestResponse::from_base_response(
        Response::new((StatusCode::OK, Body::from(vec![b'a', 0xff]))),
        ResponseCaptureOptions::default(),
    )
    .await
    .unwrap();
    assert_eq!(response.text(), "a�");
}

#[tokio::test]
async fn fragment_assertion_checks_the_actual_selected_block() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_routing(Routing::default().api(|| {
                Route::get("/panel", || {
                    openrust::view::view("panel", ())
                        .with("item", json!({"name":"Ada"}))
                        .fragment("left")
                })?;
                Route::get("/both", || {
                    openrust::view::view("panel", ()).fragments(["left", "right"])
                })?;
                Route::get("/absent", || {
                    openrust::view::view("panel", ()).fragment("absent")
                })?;
                Route::get("/whole", || openrust::view::view("panel", ()))?;
                Ok(())
            }))
    })
    .unwrap();
    app.boot().await.unwrap();
    let views = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(
        views.join("panel.blade.html"),
        "Main @fragment('left'){{ 'Left' }}@endfragment{{ '' }}@fragment('right'){{ 'Right' }}@endfragment",
    )
    .unwrap();

    let response = app.get("/api/panel").await.unwrap();
    response
        .assert_ok()
        .assert_view_present("item.name")
        .assert_view_where("item.name", |name: String| name == "Ada")
        .assert_fragment_is("left")
        .assert_content("Left");
    fails(&response, |response| {
        response.assert_fragment_is("right");
    });
    assert_eq!(response.view_data("item.name"), Some(&json!("Ada")));
    let plain = app.get("/api/missing").await.unwrap();
    assert!(plain.view_data("item.name").is_none());
    fails(&plain, |response| {
        response.view_snapshot(None);
    });
    for route in ["/api/both", "/api/absent", "/api/whole"] {
        let response = app.get(route).await.unwrap();
        response.assert_ok();
        fails(&response, |response| {
            response.assert_fragment_is("left");
        });
        fails(&response, |response| {
            response.assert_fragment_is("absent");
        });
    }
}

#[tokio::test]
async fn redirect_assertions_accept_registered_handlers_and_verify_signed_targets() {
    fn assert_handler<H, Arguments>(response: &TestResponse, handler: H, params: impl RouteParams)
    where
        H: RouteHandler<Arguments>,
    {
        response.assert_redirect_to_route::<H, Arguments>(handler, params);
    }

    let mut app = app();
    app.freeze_second().await.unwrap();
    for mode in ["handler", "handler-relative"] {
        let response = app.get(&format!("/api/redirect/{mode}")).await.unwrap();
        assert_handler(&response, handler_target, [("id", "a b")]);
        fails(&response, |response| {
            response.assert_redirect_to_route(handler_target, "wrong");
        });
        fails(&response, |response| {
            response.assert_redirect_to_route(ambiguous_target, ());
        });
        fails(&response, |response| {
            response.assert_redirect_to_route(missing_target, ());
        });
    }
    let ordinary = app.get("/api/handler-target/success").await.unwrap();
    ordinary.assert_ok().assert_content("report");
    fails(&ordinary, |response| {
        response.assert_redirect_to_route(handler_target, "success");
    });

    app.get("/api/redirect/handler-signed")
        .await
        .unwrap()
        .assert_redirect_to_signed_route(handler_target, "a b");
    let duplicate = app
        .get("/api/redirect/handler-signed-duplicate")
        .await
        .unwrap();
    let invalid = catch_unwind(AssertUnwindSafe(|| {
        duplicate.assert_redirect_to_signed_route(handler_target, "a b");
    }))
    .unwrap_err();
    assert!(
        invalid
            .downcast_ref::<String>()
            .unwrap()
            .contains("重定向签名无效")
    );
    let relative = app
        .get("/api/redirect/handler-signed-relative")
        .await
        .unwrap();
    relative.assert_redirect_to_signed_route(
        handler_target,
        [("id", "a b"), ("filter", "a+b"), ("filter", "c d")],
    );
    fails(&relative, |response| {
        response.assert_redirect_to_signed_route(
            handler_target,
            [("id", "a b"), ("filter", "c d"), ("filter", "a+b")],
        );
    });
    let temporary = app.get("/api/redirect/handler-temporary").await.unwrap();
    temporary.assert_redirect_to_signed_route(handler_target, [("id", "a b")]);
    fails(&temporary, |response| {
        response.assert_redirect_to_signed_route(handler_target, "wrong");
    });
    app.travel(61).seconds().await.unwrap();
    let expired = catch_unwind(AssertUnwindSafe(|| {
        temporary.assert_redirect_to_signed_route(handler_target, "a b");
    }))
    .unwrap_err();
    assert!(
        expired
            .downcast_ref::<String>()
            .unwrap()
            .contains("签名链接已过期")
    );
}
