use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Route,
    testing::{ResponseCaptureOptions, SessionExpectation, TestApp, TestResponse},
};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn response(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let status: u16 = request.route("status").unwrap().parse().unwrap();
        let body = request.route("body").unwrap_or("");
        let content = if matches!(body, "no-header" | "wrong-header" | "uppercase-header") {
            ""
        } else {
            body
        };
        let mut response = Response::new((
            StatusCode::from_u16(status).unwrap(),
            axum::body::Body::from(content.to_owned()),
        ))
        .header("x-probe".parse().unwrap(), "present".parse().unwrap());
        let headers = &mut response.parts_mut().headers;
        headers.append("x-probe", "second".parse().unwrap());
        headers.insert("x_legacy", "legacy".parse().unwrap());
        headers.insert("x-dual", "dashed".parse().unwrap());
        headers.insert("x_dual", "underscored".parse().unwrap());
        headers.insert("x-empty", http::HeaderValue::from_static(""));
        headers.insert(
            "x-display",
            http::HeaderValue::from_bytes("CAFÉ".as_bytes()).unwrap(),
        );
        headers.insert(
            "x-opaque",
            http::HeaderValue::from_bytes(b"prefix\xffsuffix").unwrap(),
        );
        if body != "no-header" {
            response = response.header(
                "precognition-success".parse().unwrap(),
                match body {
                    "wrong-header" => "false",
                    "uppercase-header" => "TRUE",
                    _ => "true",
                }
                .parse()
                .unwrap(),
            );
        }
        Ok(response)
    })
}

fn app() -> TestApp {
    TestApp::create(|builder| {
        builder.with_config(|_,_|Ok([
            ("app".into(),serde_json::json!({"env":"testing","locale":"en","fallback_locale":"en","debug":true,"key":"12345678901234567890123456789012","cipher":"AES-256-CBC"})),
            ("session".into(),serde_json::json!({"driver":"array","cookie":"assertion-session","lifetime":120}))
        ].into())).with_middleware(|middleware, _| { middleware.prevent_request_forgery(["fixture"], false, false); }).with_route_files(Routing::default().web(|| {
            Route::post("/fixture",
                fixture_response,
            )?;
            Route::get("/flash", flash_session)?;
            Route::get("/redirect-errors/{bag}", redirect_errors)?;
            Route::get("/json-errors", || async {
                Response::json(StatusCode::UNPROCESSABLE_ENTITY, serde_json::json!({
                    "message": "请求无效", "errors": {"email": ["邮箱无效"]}
                }))
            })?;
            Route::get("/empty-json", || async {
                Ok::<_, HttpError>(Response::new((StatusCode::NO_CONTENT, axum::body::Body::empty()))
                    .header(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json")))
            })?;
            Route::get("/json-null-error", || async {
                Response::json(StatusCode::UNPROCESSABLE_ENTITY, serde_json::json!({
                    "validation": {"errors": {"contact.email": null}}
                }))
            })?;
            Route::get("/json-numbered-error", || async {
                Response::json(StatusCode::UNPROCESSABLE_ENTITY, serde_json::json!({
                    "errors": {"email": ["邮箱无效"], "0": ["索引项无效"]}
                }))
            })?;
            Route::get("/json-list-errors", || async {
                Response::json(StatusCode::UNPROCESSABLE_ENTITY, serde_json::json!({
                    "errors": [["索引项无效"], null]
                }))
            })?;
            Route::get("/old-input", read_old_input)?;
            Route::get("/{status}", response)?;
            Route::get("/{status}/{body}", response)?;
            Ok(())
        }))
    })
    .unwrap()
}

fn fails(response: &TestResponse, assertion: impl FnOnce(&TestResponse)) {
    assert!(
        catch_unwind(AssertUnwindSafe(|| assertion(response))).is_err(),
        "错误响应必须使断言失败"
    );
}

#[tokio::test]
async fn named_status_assertions_accept_only_their_exact_status() {
    type Assertion = fn(&TestResponse) -> &TestResponse;
    let assertions: &[(u16, Assertion)] = &[
        (200, TestResponse::assert_ok),
        (201, TestResponse::assert_created),
        (202, TestResponse::assert_accepted),
        (301, TestResponse::assert_moved_permanently),
        (302, TestResponse::assert_found),
        (304, TestResponse::assert_not_modified),
        (307, TestResponse::assert_temporary_redirect),
        (308, TestResponse::assert_permanent_redirect),
        (400, TestResponse::assert_bad_request),
        (401, TestResponse::assert_unauthorized),
        (402, TestResponse::assert_payment_required),
        (403, TestResponse::assert_forbidden),
        (404, TestResponse::assert_not_found),
        (405, TestResponse::assert_method_not_allowed),
        (406, TestResponse::assert_not_acceptable),
        (408, TestResponse::assert_request_timeout),
        (409, TestResponse::assert_conflict),
        (410, TestResponse::assert_gone),
        (415, TestResponse::assert_unsupported_media_type),
        (422, TestResponse::assert_unprocessable),
        (424, TestResponse::assert_failed_dependency),
        (429, TestResponse::assert_too_many_requests),
        (500, TestResponse::assert_internal_server_error),
        (503, TestResponse::assert_service_unavailable),
    ];
    let mut app = app();
    for (status, assertion) in assertions {
        let response = app.get(&format!("/{status}")).await.unwrap();
        assert_eq!(response.status().as_u16(), *status, "{response:?}");
        assert!(std::ptr::eq(assertion(&response), &response));
        let wrong = app
            .get(if *status == 200 { "/201" } else { "/200" })
            .await
            .unwrap();
        fails(&wrong, |response| {
            assertion(response);
        });
    }
}

#[tokio::test]
async fn status_groups_preserve_boundaries_and_header_assertions_reject_missing_or_wrong_values() {
    let mut app = app();
    for status in [199, 200, 299, 300, 399, 400, 499, 500, 599, 600] {
        let response = app.get(&format!("/{status}")).await.unwrap();
        let success = catch_unwind(AssertUnwindSafe(|| response.assert_successful())).is_ok();
        let client = catch_unwind(AssertUnwindSafe(|| response.assert_client_error())).is_ok();
        let server = catch_unwind(AssertUnwindSafe(|| response.assert_server_error())).is_ok();
        assert_eq!(
            (success, client, server),
            (
                (200..300).contains(&status),
                (400..500).contains(&status),
                (500..600).contains(&status)
            )
        );
    }
    let response = app.get("/200").await.unwrap();
    let assert_header: for<'a> fn(&'a TestResponse, &str, &str) -> &'a TestResponse =
        TestResponse::assert_header;
    let assert_header_contains: for<'a> fn(&'a TestResponse, &str, &str) -> &'a TestResponse =
        TestResponse::assert_header_contains;
    assert_header(&response, "X-Probe", "present");
    assert_header_contains(&response, "X-Probe", "rese");
    response
        .assert_header_contains("x-probe", "")
        .assert_header("x-empty", "")
        .assert_header_contains("x-empty", "")
        .assert_header_present("x-probe")
        .assert_header_present("x-empty")
        .assert_header_present("x-display")
        .assert_header_present("x-opaque")
        .assert_header_missing("x-display")
        .assert_header_missing("x-opaque")
        .assert_header_missing("x_probe")
        .assert_header_missing("x-legacy")
        .assert_header("X_Legacy", "legacy")
        .assert_header("x-dual", "dashed")
        .assert_header("x_dual", "underscored")
        .assert_header_missing("x-missing");
    fails(&response, |response| {
        response.assert_header_present("x-missing");
    });
    for value in ["PRESENT", "absent", "second"] {
        fails(&response, |response| {
            response.assert_header("x-probe", value);
        });
        fails(&response, |response| {
            response.assert_header_contains("x-probe", value);
        });
    }
    for (name, text) in [
        ("x-display", "CAFÉ"),
        ("x-opaque", "suffix"),
        ("x_probe", "present"),
        ("x-missing", ""),
    ] {
        fails(&response, |response| {
            response.assert_header(name, text);
        });
        fails(&response, |response| {
            response.assert_header_contains(name, text);
        });
    }
    for name in ["X-Probe", "x-empty", "X_Legacy"] {
        fails(&response, |response| {
            response.assert_header_missing(name);
        });
    }
}

#[tokio::test]
async fn no_content_and_precognition_require_status_body_and_success_header() {
    let mut app = app();
    app.get("/204")
        .await
        .unwrap()
        .assert_no_content()
        .assert_successful_precognition();
    for path in [
        "/204/no-header",
        "/204/wrong-header",
        "/204/uppercase-header",
    ] {
        let response = app.get(path).await.unwrap();
        response.assert_no_content();
        fails(&response, |response| {
            response.assert_successful_precognition();
        });
    }
    app.get("/204/text").await.unwrap().assert_no_content();
    for body in ["text", "0", " "] {
        let response = TestResponse::from_base_response(
            Response::from(body)
                .with_status(StatusCode::NO_CONTENT)
                .header(
                    http::HeaderName::from_static("precognition-success"),
                    http::HeaderValue::from_static("true"),
                ),
            ResponseCaptureOptions::default(),
        )
        .await
        .unwrap();
        response
            .assert_status(StatusCode::NO_CONTENT)
            .assert_content(body);
        fails(&response, |response| {
            response.assert_no_content();
        });
        fails(&response, |response| {
            response.assert_successful_precognition();
        });
    }
    let wrong_status = app.get("/200").await.unwrap();
    wrong_status.assert_ok().assert_content("");
    fails(&wrong_status, |response| {
        response.assert_no_content();
    });
    fails(&wrong_status, |response| {
        response.assert_successful_precognition();
    });
}

fn fixture_response(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body: serde_json::Value =
            serde_json::from_slice(&request.body_bytes().await?).expect("夹具必须发送有效 JSON");
        use openrust::contracts::session::Session as _;
        if let Some(session) = body.get("session").and_then(serde_json::Value::as_object) {
            request.session_mut()?.flush();
            for (key, value) in session {
                let value = if key == "errors" && !value.is_null() {
                    let mut bags = openrust::support::ViewErrorBag::new();
                    for (name, messages) in value.as_object().expect("错误包必须为对象") {
                        let mut bag = openrust::support::MessageBag::default();
                        if let Some(messages) = messages.as_object() {
                            for (field, values) in messages {
                                for value in values.as_array().unwrap() {
                                    bag.add(field, value.as_str().unwrap());
                                }
                            }
                        }
                        bags.put(name, bag);
                    }
                    serde_json::to_value(bags).unwrap()
                } else {
                    value.clone()
                };
                request.session_mut()?.put(key, value)?;
            }
        }
        Ok(Response::new((
            StatusCode::OK,
            axum::body::Body::from(body["body"].as_str().unwrap().to_owned()),
        ))
        .header(
            "content-type".parse().unwrap(),
            body.get("content_type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("text/html")
                .parse()
                .unwrap(),
        ))
    })
}

#[tokio::test]
async fn native_text_assertions_match_literal_or_escaped_text_in_response_order() {
    let mut app = app();
    let body = "<p>O&#039;Reilly &amp; Sons</p><p>Don't wait</p><p>O'Reilly</p>";
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({"body": body}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_see("O'Reilly & Sons")
        .assert_see("Don't wait")
        .assert_see_in_order(&["O'Reilly", "Don't", "O'Reilly"])
        .assert_see_html("<p>O&#039;Reilly")
        .assert_dont_see("absent")
        .assert_dont_see_html("O'Reilly & Sons");
    fails(&response, |response| {
        response.assert_see_html("O'Reilly & Sons");
    });
    fails(&response, |response| {
        response.assert_dont_see("O'Reilly & Sons");
    });
    fails(&response, |response| {
        response.assert_see_in_order(&["Don't", "0", "O'Reilly"]);
    });
    fails(&response, |response| {
        response.assert_see_in_order(&["Don't", "O'Reilly", "O'Reilly"]);
    });
}

#[tokio::test]
async fn body_and_text_assertions_follow_real_fixed_test_response_and_phpunit() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("reference/test-response.json")).unwrap();
    let mut app = app();
    for (index, case) in fixture["cases"].as_array().unwrap().iter().enumerate() {
        let body = case["body"].as_str().unwrap();
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({"body":body}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_status(StatusCode::OK).assert_content(body);
        let method = case["method"].as_str().unwrap();
        let arguments = &case["arguments"];
        let passed = catch_unwind(AssertUnwindSafe(|| match method {
            "assertSee" => {
                response.assert_see_with_escape(
                    arguments[0].as_str().unwrap(),
                    arguments[1].as_bool().unwrap(),
                );
            }
            "assertDontSee" => {
                response.assert_dont_see_with_escape(
                    arguments[0].as_str().unwrap(),
                    arguments[1].as_bool().unwrap(),
                );
            }
            "assertSeeText" => {
                response.assert_see_text(
                    arguments[0].as_str().unwrap(),
                    arguments[1].as_bool().unwrap(),
                );
            }
            "assertDontSeeText" => {
                response.assert_dont_see_text(
                    arguments[0].as_str().unwrap(),
                    arguments[1].as_bool().unwrap(),
                );
            }
            _ => {
                let values: Vec<_> = arguments[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_str().unwrap())
                    .collect();
                match method {
                    "assertSeeInOrder" => {
                        response.assert_see_in_order_with_escape(
                            &values,
                            arguments[1].as_bool().unwrap(),
                        );
                    }
                    "assertSeeHtmlInOrder" => {
                        response.assert_see_html_in_order(&values);
                    }
                    "assertSeeTextInOrder" => {
                        response.assert_see_text_in_order(&values, arguments[1].as_bool().unwrap());
                    }
                    _ => panic!("未知参考方法 {method}"),
                }
            }
        }))
        .is_ok();
        assert_eq!(
            passed,
            case["passes"].as_bool().unwrap(),
            "case {index}: {case}"
        );
    }
}

#[test]
fn shared_tag_removal_matches_fixed_php_for_quotes_comments_and_allowed_tags() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("reference/test-response.json")).unwrap();
    for case in fixture["stripped_allowed"].as_array().unwrap() {
        let allowed: Vec<_> = case["allowed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        assert_eq!(
            openrust::support::Stringable::from(case["body"].as_str().unwrap())
                .strip_tags(&allowed)
                .value(),
            case["stripped"].as_str().unwrap(),
            "{case}"
        );
    }
}

#[tokio::test]
async fn response_collection_preserves_order_and_path_shapes() {
    let mut app = app();
    let document = serde_json::json!({"z": [2, 1], "a": {"name": "Ada"}, "nil": null});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({"body": document.to_string()}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let collected = response.collect(None).unwrap();
    let decoded = response.decode_response_json().unwrap();
    assert_eq!(decoded, &document);
    assert!(std::ptr::eq(
        decoded,
        response.decode_response_json().unwrap()
    ));
    let keys: Vec<_> = collected.all().keys().map(ToString::to_string).collect();
    assert_eq!(keys, ["z", "a", "nil"]);
    assert_eq!(
        response.collect(Some("z")).unwrap().get(0),
        Some(&serde_json::json!(2))
    );
    assert_eq!(
        response.collect(Some("a.name")).unwrap().get(0),
        Some(&serde_json::json!("Ada"))
    );
    assert_eq!(response.json_at(Some("a.name")).unwrap(), "Ada");
    let shape = serde_json::json!(["name"]);
    let nested = response.json_at(Some("a")).unwrap();
    response
        .assert_json_structure_with_data(&shape, &nested)
        .assert_exact_json_structure_with_data(&shape, &nested)
        .assert_json_structure_with_data(&serde_json::Value::Null, &serde_json::Value::Null)
        .assert_exact_json_structure_with_data(&serde_json::Value::Null, &serde_json::json!(3));
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            response.assert_json_structure_with_data(&shape, &serde_json::Value::Null);
        }))
        .is_err()
    );
    let mut diagnostics = Vec::new();
    response.dump_to(&mut diagnostics, Some("a.name")).unwrap();
    assert_eq!(diagnostics, b"\"Ada\"\n");
    diagnostics.clear();
    let text = app.get("/200/hello").await.unwrap();
    assert!(text.decode_response_json().is_err());
    for payload in ["null", "false", "true", "0"] {
        let raw = app.get(&format!("/200/{payload}")).await.unwrap();
        assert_eq!(
            raw.decode_response_json().is_ok(),
            matches!(payload, "true" | "0")
        );
    }
    text.dump_to(&mut diagnostics, None).unwrap();
    assert_eq!(diagnostics, b"hello\n");
    assert!(
        matches!(text.dd_body(Some("a")), Err(HttpError::DumpAndDie(output)) if output == "hello")
    );
    assert!(
        matches!(response.dd_json(Some("a.name")), Err(HttpError::DumpAndDie(output)) if output == "\"Ada\"")
    );
    assert!(matches!(
        response.dd_headers(),
        Err(HttpError::DumpAndDie(_))
    ));
    assert!(response.collect(Some("nil")).unwrap().is_empty());
    assert!(response.collect(Some("missing")).unwrap().is_empty());
    assert!(app.get("/flash").await.unwrap().collect(None).is_err());
}

#[tokio::test]
async fn json_assertions_preserve_scalar_root_values() {
    let mut app = app();
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(r#"{"body":"42"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json(42)
        .assert_exact_json(42)
        .assert_similar_json(42)
        .assert_exact_json_php(&serde_json::json!([42]))
        .assert_similar_json_php(&serde_json::json!([42]))
        .assert_json_fragment_php(&serde_json::json!([42]))
        .assert_json_missing_php(&serde_json::json!([43]), false)
        .assert_json_missing_exact(&serde_json::json!([43]))
        .assert_json_missing_path_php("*.missing");
    fails(&response, |response| {
        response.assert_exact_json([42]);
    });
    fails(&response, |response| {
        response.assert_exact_json(serde_json::json!(43));
    });
    fails(&response, |response| {
        response.assert_similar_json([42]);
    });
    fails(&response, |response| {
        response.assert_json("42");
    });
    fails(&response, |response| {
        response.assert_json_count(1);
    });
    fails(&response, |response| {
        response.assert_json_missing_php(&serde_json::json!([42]), false);
    });
    fails(&response, |response| {
        response.assert_json_missing_exact(&serde_json::json!([42]));
    });
    fails(&response, |response| {
        response.assert_json_missing_path_php("*");
    });
}

#[tokio::test]
async fn json_missing_wildcard_path_matches_before_one_final_line_feed() {
    let mut app = app();
    for (key, matches) in [
        ("name", true),
        ("name\n", true),
        ("name\r\n", false),
        ("name\n\n", false),
        ("name.extra", true),
        ("name\n.extra", false),
        ("nameSuffix", false),
    ] {
        let body = serde_json::json!({ "items": [{ (key): true }] });
        let fixture = serde_json::json!({ "body": body.to_string() });
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(fixture.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_ok();
        if matches {
            fails(&response, |response| {
                response.assert_json_missing_path_php("items.*.name");
            });
        } else {
            response.assert_json_missing_path_php("items.*.name");
        }
        response.assert_json_missing_path_php("items.*.na*e");
    }
}

#[tokio::test]
async fn json_canonicalizing_paths_compare_associative_values_recursively() {
    let mut app = app();
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"body":"{\"values\":{\"a\":[3,2],\"b\":1},\"duplicates\":{\"a\":1,\"b\":1}}"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_path_canonicalizing("values", &serde_json::json!({ "x": 1, "y": [2, 3] }))
        .assert_json_path_canonicalizing("values", &serde_json::json!([1, [2, 3]]))
        .assert_json_paths_canonicalizing(
            serde_json::json!({ "values": [1, [2, 3]], "duplicates": [1, 1] })
                .as_object()
                .unwrap(),
        );
    fails(&response, |response| {
        response.assert_json_path_canonicalizing("duplicates", &serde_json::json!([1, 2]));
    });
}

#[tokio::test]
async fn json_canonicalizing_paths_use_php_regular_sort_for_mixed_values() {
    use serde_json::json;

    let mut app = app();
    for (actual, expected, passes) in [
        (json!([1, "10"]), json!(["1", 10]), true),
        (json!([1, "01"]), json!(["01", 1]), true),
        (json!([2, "10", "1a"]), json!(["1a", 10, "2"]), true),
        (json!([[1, 10], [2, 3]]), json!([["2", 3], [1, "10"]]), true),
        (
            json!([null, false, 10, "2"]),
            json!(["10", 2, null, false]),
            true,
        ),
        (json!([false, "0", 0]), json!([0, false, "0"]), true),
        (json!([null, false, ""]), json!(["", null, false]), true),
        (json!([null]), json!([false]), true),
        (json!([null]), json!([0]), true),
        (json!([null]), json!(["0"]), false),
        (json!([null]), json!([""]), true),
        (json!([false]), json!([""]), true),
        (json!([false]), json!(["0"]), true),
        (json!([false]), json!(["00"]), false),
        (json!([0]), json!(["00"]), true),
        (json!(["0"]), json!(["00"]), false),
        (json!([true]), json!([1]), true),
        (json!([true]), json!(["false"]), true),
        (json!([[], false, null]), json!([null, [], false]), false),
        (
            json!([[1, false], [null, "02"]]),
            json!([[2, null], [1, false]]),
            false,
        ),
    ] {
        let body = serde_json::json!({ "values": actual });
        let fixture = serde_json::json!({ "body": body.to_string() });
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(fixture.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_ok();
        if passes {
            response.assert_json_path_canonicalizing("values", &expected);
        } else {
            fails(&response, |response| {
                response.assert_json_path_canonicalizing("values", &expected);
            });
        }
    }
}

#[tokio::test]
async fn json_structure_wildcard_null_children_use_current_data() {
    let mut app = app();
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    r#"{"body":"{\"items\":[null],\"scalar_items\":[0]}"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let shape = serde_json::json!({ "*": [0] });
    response
        .assert_ok()
        .assert_json_structure_with_data(
            &serde_json::json!({ "items": shape }),
            &serde_json::Value::Null,
        )
        .assert_exact_json_structure_with_data(&shape, &serde_json::json!([null]));
    fails(&response, |response| {
        response.assert_json_structure_with_data(
            &serde_json::json!({ "items": { "*": [1] } }),
            &serde_json::Value::Null,
        );
    });
    fails(&response, |response| {
        response.assert_json_structure_with_data(
            &serde_json::json!({ "scalar_items": shape }),
            &serde_json::Value::Null,
        );
    });
}

#[tokio::test]
async fn json_structure_uses_php_field_key_types() {
    let mut app = app();
    for (body, key, ordinary, exact) in [
        (r#"{"1":null}"#, serde_json::json!(true), true, true),
        (r#"{"0":null}"#, serde_json::json!(false), true, true),
        (r#"{"":null}"#, serde_json::Value::Null, true, true),
        (r#"{"1":null}"#, serde_json::json!(1.0), true, true),
        (r#"{"1":null}"#, serde_json::json!(1.5), true, false),
        (r#"{"true":null}"#, serde_json::json!(true), false, false),
        (r#"{"1":null}"#, serde_json::json!("01"), false, false),
        (r#"{"01":null}"#, serde_json::json!("01"), true, true),
    ] {
        let fixture = serde_json::json!({ "body": body });
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(fixture.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_ok();
        let shape = serde_json::Value::Array(vec![key]);
        assert_eq!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                response.assert_json_structure_with_data(&shape, &serde_json::Value::Null);
            }))
            .is_ok(),
            ordinary,
            "{body} {shape}"
        );
        assert_eq!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                response.assert_exact_json_structure_with_data(&shape, &serde_json::Value::Null);
            }))
            .is_ok(),
            exact,
            "{body} {shape}"
        );
    }
}

#[tokio::test]
async fn json_structure_decodes_string_children() {
    let mut app = app();
    let body = serde_json::json!({
        "id": 1,
        "named": r#"{"id":1,"extra":2}"#,
        "items": [r#"{"id":1}"#, {"id": 2}],
        "invalid": "invalid",
        "encoded_null": "null",
    });
    let fixture = serde_json::json!({ "body": body.to_string() });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let named_shape = serde_json::json!({ "named": ["id"] });
    response
        .assert_ok()
        .assert_json_structure_with_data(&named_shape, &serde_json::Value::Null)
        .assert_exact_json_structure_with_data(
            &serde_json::json!({ "items": { "*": ["id"] } }),
            &serde_json::json!({ "items": body["items"] }),
        );
    fails(&response, |response| {
        response.assert_exact_json_structure_with_data(
            &named_shape,
            &serde_json::json!({ "named": body["named"] }),
        );
    });
    fails(&response, |response| {
        response.assert_json_structure(&named_shape);
    });
    for field in ["invalid", "encoded_null"] {
        fails(&response, |response| {
            response.assert_json_structure_with_data(
                &serde_json::json!({ (field): ["id"] }),
                &serde_json::Value::Null,
            );
        });
    }
}

#[tokio::test]
async fn exact_json_sorts_numeric_dot_paths_like_php() {
    let mut app = app();
    let nested_first = r#"{"1.0":"nested","1":"scalar"}"#;
    let scalar_first = r#"{"1":"scalar","1.0":"nested"}"#;
    let scalar = r#"{"1":"scalar"}"#;
    let nested = r#"{"1":["nested"]}"#;
    for (body, expected, passes) in [
        (nested_first, scalar, true),
        (scalar_first, nested, true),
        (nested_first, nested, false),
        (scalar_first, scalar, false),
        (
            r#"{"1.0":"nested","1":"scalar","1.00":"other"}"#,
            r#"{"1":{"00":"other"}}"#,
            true,
        ),
    ] {
        let fixture = serde_json::json!({ "body": body });
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(fixture.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_ok();
        let expected = serde_json::from_str::<serde_json::Value>(expected).unwrap();
        if passes {
            response.assert_exact_json_php(&expected);
        } else {
            fails(&response, |response| {
                response.assert_exact_json_php(&expected);
            });
        }
    }
}

#[tokio::test]
async fn json_similar_and_fragment_assertions_preserve_php_sort_ties() {
    let mut app = app();
    let fixture =
        serde_json::json!({ "body": r#"{"values":[true,2],"keys":{"01":"text","1":"int"}}"# });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_similar_json_php(
            &serde_json::json!({"values":[true,2],"keys":{"01":"text","1":"int"}}),
        )
        .assert_json_fragment_php(&serde_json::json!({"values":[true,2]}))
        .assert_json_missing_exact(&serde_json::json!({"values":[2,true]}));
    fails(&response, |response| {
        response.assert_similar_json_php(
            &serde_json::json!({"values":[true,2],"keys":{"1":"int","01":"text"}}),
        );
    });
    fails(&response, |response| {
        response.assert_json_fragment_php(&serde_json::json!({"values":[2,true]}));
    });
}

#[tokio::test]
async fn json_assertions_reject_invalid_roots_before_checking_paths() {
    let mut app = app();
    for (body, valid_for_assertions) in [
        ("null", false),
        ("false", false),
        ("0", true),
        ("true", true),
    ] {
        let response = app.get(&format!("/200/{body}")).await.unwrap();
        assert_eq!(
            response.json(),
            serde_json::from_str::<serde_json::Value>(body).unwrap()
        );
        if valid_for_assertions {
            response.assert_json_missing_path_php("absent");
            response.assert_json_path_where_php("absent", serde_json::Value::is_null);
            assert!(response.json_at(Some("absent")).unwrap().is_null());
            assert_eq!(response.collect(None).unwrap().count(), 1);
        } else {
            assert!(response.json_at(None).is_err());
            assert!(response.collect(Some("absent")).is_err());
            assert!(matches!(
                response.dd_json(None),
                Err(HttpError::Internal { .. })
            ));
            assert!(matches!(
                response.dd_body(None),
                Err(HttpError::Internal { .. })
            ));
            let mut output = Vec::new();
            response.dump_to(&mut output, None).unwrap();
            assert_eq!(output, format!("{body}\n").as_bytes());
            fails(&response, |response| {
                response.assert_json_missing_path_php("absent");
            });
            let called = std::cell::Cell::new(false);
            fails(&response, |response| {
                response.assert_json_path_where_php("absent", |_| {
                    called.set(true);
                    true
                });
            });
            assert!(!called.get());
        }
    }
}

#[tokio::test]
async fn session_assertions_use_phpunit_comparison_for_mixed_scalars() {
    let mut app = app();
    let fixture = serde_json::json!({
        "body": "{}",
        "session": {
            "number": 1,
            "text": "1",
            "nested": { "count": 1 },
            "_old_input": { "number": 1 },
        },
    });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let padded = serde_json::json!("01");
    response
        .assert_ok()
        .assert_session_has_php("number", Some(&padded))
        .assert_session_has_input_php("number", Some(&padded))
        .assert_session_has_all(&serde_json::json!({"nested":{"count":"01"}}))
        .assert_session_missing_php("text", Some(&padded));
    fails(&response, |response| {
        response.assert_session_has_php("text", Some(&padded));
    });
    fails(&response, |response| {
        response.assert_session_has_all(&serde_json::json!({"nested":{"total":"01"}}));
    });
}

#[tokio::test]
async fn session_batch_assertions_accept_integer_field_selectors() {
    let mut app = app();
    let fixture = serde_json::json!({
        "body": "{}",
        "session": {
            "0": "present",
            "1": null,
            "label": "Ada",
            "_old_input": ["present", null],
        },
    });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_session_has_all(&serde_json::json!([0]))
        .assert_session_has_all(&serde_json::json!({"0": 0, "label": "Ada"}))
        .assert_session_has_inputs(&serde_json::json!([0]));
    for selector in [
        serde_json::json!([1]),
        serde_json::json!([2]),
        serde_json::json!(["00"]),
    ] {
        fails(&response, |response| {
            response.assert_session_has_all(&selector);
        });
        fails(&response, |response| {
            response.assert_session_has_inputs(&selector);
        });
    }
}

#[tokio::test]
async fn validation_assertions_compare_scalar_message_fragments() {
    let mut app = app();
    let fixture = serde_json::json!({
        "body": r#"{"errors":{"code":[42,"Error 123"]}}"#,
        "session": {"errors": {"default": {"code": ["Error 123"]}}},
    });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_json_validation_errors_at(
        &serde_json::json!({"code":[42, ["missing", 123]]}),
        "errors",
    );
    for fragment in [serde_json::json!(""), serde_json::json!(999)] {
        fails(&response, |response| {
            response
                .assert_json_validation_errors_at(&serde_json::json!({"code":fragment}), "errors");
        });
    }
    response.assert_invalid_at(Some(&serde_json::json!({"code":123})), "default", "errors");
}

#[tokio::test]
async fn session_exact_errors_cast_only_boolean_expectations() {
    use serde_json::json;

    let fixture = json!({
        "body": "ok",
        "session": {"errors": {"default": {"code": ["42"], "enabled": ["1"], "blank": [""]}}},
    });
    let response = app()
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_session_has_errors(
            &json!({"code":"42", "enabled":true, "blank":false}),
            None,
            "default",
        )
        .assert_session_doesnt_have_errors(
            &json!({"code":42, "enabled":true, "blank":false}),
            None,
            "default",
        );
    for value in [json!(42), json!(42.0)] {
        fails(&response, |response| {
            response.assert_session_has_errors(&json!({"code":value}), None, "default");
        });
    }
    fails(&response, |response| {
        response.assert_session_doesnt_have_errors(&json!({"code":"42"}), None, "default");
    });
}

#[tokio::test]
async fn session_exact_errors_match_wildcard_message_groups() {
    use serde_json::json;

    let fixture = json!({
        "body": "ok",
        "session": {"errors": {"checkout": {
            "items.0.name": ["required", "too short"],
            "items.1.name": ["invalid"],
        }}},
    });
    let response = app()
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let group = json!({"items.*.name": ["<li>required</li>", "<li>too short</li>"]});
    let format = Some("<li>:message</li>");
    response.assert_session_has_errors_in("checkout", &group, format);
    fails(&response, |response| {
        response.assert_session_doesnt_have_errors(&group, format, "checkout");
    });
    for messages in [
        json!("<li>required</li>"),
        json!(["<li>too short</li>", "<li>required</li>"]),
        json!(["<li>required</li>", "<li>invalid</li>"]),
    ] {
        let binding = json!({"items.*.name": messages});
        response.assert_session_doesnt_have_errors(&binding, format, "checkout");
        fails(&response, |response| {
            response.assert_session_has_errors_in("checkout", &binding, format);
        });
    }
}

#[tokio::test]
async fn json_read_and_assertions_accept_explicit_path_segments() {
    use serde_json::json;
    let mut app = app();
    let body = json!({"data":{"a.b":[1,2],"a":{"b":[3]}}, "rows":[{"a.b":[1]},{"a.b":[2]}]});
    let fixture = json!({"body": body.to_string(), "content_type": "application/json"});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_json_count(2)
        .assert_json_count_at("data.a.b", 1)
        .assert_json_count_at_segments(2, &["data", "a.b"])
        .assert_json_count_at_segments(2, &["rows", "*", "a.b"])
        .assert_json_count_at_segments(2, &[])
        .assert_json_path_at_segments(&["data", "a.b"], &json!([1, 2]))
        .assert_json_is_array_at_segments(&["data", "a.b"])
        .assert_json_is_array_at_segments(&["rows", "*", "a.b"])
        .assert_json_is_object_at_segments(&[])
        .assert_json_is_object_at_segments(&["rows", "0"])
        .assert_json_path_canonicalizing_at_segments(&["data", "a.b"], &json!([2, 1]))
        .assert_json_path_canonicalizing_at_segments(&["rows", "*", "a.b"], &json!([[2], [1]]))
        .assert_json_path_at_segments_where(&["rows", "*", "a.b", "0"], |value| {
            value == &json!([1, 2])
        });
    assert_eq!(
        response.json_at_segments(&["data", "a.b"]).unwrap(),
        json!([1, 2])
    );
    assert_eq!(
        response.json_at_segments(&["missing"]).unwrap(),
        json!(null)
    );
    let items = response.collect_at_segments(&["data", "a.b"]).unwrap();
    let mut output = Vec::new();
    response
        .dump_at_segments_to(&mut output, &["data", "a.b", "1"])
        .unwrap();
    assert_eq!(output, b"2\n");
    assert!(matches!(
        response.dd_json_at_segments(&["data", "a.b", "1"]),
        Err(HttpError::DumpAndDie(output)) if output == "2"
    ));
    output.clear();
    response
        .dump_at_segments_to(&mut output, &["data", "missing"])
        .unwrap();
    assert_eq!(output, b"null\n");
    assert_eq!(items.get(0), Some(&json!(1)));
    assert_eq!(items.get(1), Some(&json!(2)));
    let data = response.collect_at_segments(&["data"]).unwrap();
    assert_eq!(data.get("a.b"), Some(&json!([1, 2])));
    assert!(
        response
            .collect_at_segments(&["missing"])
            .unwrap()
            .is_empty()
    );
    fails(&response, |response| {
        response.assert_json_path_at_segments(&["data", "a.b", "0"], &json!("1"));
    });
    fails(&response, |response| {
        response.assert_json_count_at_segments(0, &["data", "missing"]);
    });
    fails(&response, |response| {
        response.assert_json_is_object_at_segments(&["data", "a.b"]);
    });
    fails(&response, |response| {
        response.assert_json_is_array_at_segments(&["data", "missing"]);
    });
    for expected in [json!([2, 2]), json!([2]), json!([3, 1])] {
        fails(&response, |response| {
            response.assert_json_path_canonicalizing_at_segments(&["data", "a.b"], &expected);
        });
    }
}

#[tokio::test]
async fn fluent_json_assertions_check_root_and_nested_interactions() {
    use openrust::testing::PhpAssertableJson;
    use serde_json::json;

    let mut app = app();
    let body = json!({"users":[{"id":1,"name":"Ada"},{"id":2,"name":"Lin"}],"meta":null});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"body":body.to_string()}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_json_with(|json: &mut PhpAssertableJson<'_>| {
            json.has("meta")
                .missing("password")
                .has_scope("users", |users| {
                    users
                        .count(2)
                        .first(|user| {
                            user.r#where("id", &json!(1)).etc();
                        })
                        .each(|user| {
                            user.where_matches("id", serde_json::Value::is_number)
                                .has("name");
                        });
                });
            json.r#where("users.0", &json!({"name":"Ada","id":1}));
        });
    fails(&response, |response| {
        response.assert_json_with(|json| {
            json.has("users");
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|json| {
            json.etc().has_scope("users.0", |user| {
                user.has("id");
            });
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|json| {
            json.etc().r#where("users.0.id", &json!("1"));
        });
    });
}

#[tokio::test]
async fn fluent_json_matches_types_values_and_containment() {
    use serde_json::json;

    let mut app = app();
    let body = json!({
        "id": 1, "score": 1.5, "meta": null, "active": true,
        "items": [{"id": 2}], "tags": ["rust", "web"],
    });
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"body":body.to_string()}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_ok().assert_json_with(|scope| {
        scope
            .where_all(json!({"id":1,"active":true}).as_object().unwrap())
            .where_all_type(&[
                ("id", "integer|string"),
                ("score", "double"),
                ("items", "array"),
            ])
            .where_type_any("meta", &["null", "string"])
            .where_all_type_any(&[("meta", &["null", "string"]), ("tags", &["array"])])
            .where_type("active", "boolean")
            .where_null("meta")
            .where_not_null("id")
            .where_not("id", &json!("1"))
            .where_not_matches("id", serde_json::Value::is_string)
            .where_contains("tags", &json!(["rust", "web"]))
            .where_contains("id", &json!(1))
            .where_contains_matching("items", |item| item["id"] == 2)
            .where_contains_entry_matching("tags", |value, key| key == "1" && value == "web")
            .where_contains_entry_matching("items.0", |value, key| key == "id" && value == 2)
            .where_contains_entry_matching("id", |value, key| key == "0" && value == 1)
            .where_contains_entry_matching("meta", |value, key| key == "active" && value == true)
            .where_contains("meta", &json!(1))
            .where_contains("absent", &json!(true));
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.etc().where_type("id", "double");
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope
                .etc()
                .where_all_type_any(&[("meta", &["null"]), ("tags", &["array|string"])]);
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.etc().where_contains("items", &json!([{"id":"2"}]));
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope
                .etc()
                .where_contains_entry_matching("tags", |value, key| key == "0" && value == "web");
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.etc().where_null("absent");
        });
    });
}

#[tokio::test]
async fn fluent_json_checks_counts_and_groups_of_fields() {
    use serde_json::json;

    let mut app = app();
    let fixture = json!({"body": r#"{"items":[{"id":1},{"id":2}],"meta":null,"tags":[]}"#});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_ok().assert_json_with(|scope| {
        scope
            .count_between(2, 3)
            .count_at("items", 2)
            .has_count("items", 2)
            .has_all(&["items", "meta"])
            .has_all_counts(&[("items", 2), ("tags", 0)])
            .has_any(&["meta", "absent"])
            .missing_all(&["password", "absent"])
            .has_first("items", Some(2), |item| {
                item.r#where("id", &json!(1));
            });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.count_at("items", 2).has_all(&["meta", "tags"]);
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.has_any(&["password", "absent"]);
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.has_first("items", Some(1), |_| {});
        });
    });
}

#[tokio::test]
async fn fluent_json_diagnostics_use_the_current_scope() {
    use serde_json::json;

    let mut app = app();
    let fixture = json!({"body": r#"{"user":{"id":1,"name":"Ada"}}"#});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_json_with(|scope| {
        scope.has_scope("user", |user| {
            let mut output = Vec::new();
            user.dump_to(&mut output, Some("name"))
                .unwrap()
                .tap(|user| {
                    user.has_all(&["id", "name"]);
                });
            assert_eq!(output, b"\"Ada\"\n");
            output.clear();
            user.dump_to(&mut output, Some("absent")).unwrap();
            assert_eq!(output, b"null\n");
            assert!(matches!(
                user.dd(),
                Err(HttpError::DumpAndDie(output))
                    if serde_json::from_str::<serde_json::Value>(&output).unwrap()
                        == json!({"id":1,"name":"Ada"})
            ));
        });
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope.dump_to(Vec::new(), Some("user")).unwrap();
        });
    });
}

#[tokio::test]
async fn fluent_json_can_be_constructed_from_a_value_or_response() {
    use openrust::testing::PhpAssertableJson;
    use serde_json::json;

    let value = json!({"user":{"id":1},"meta":null});
    let mut scope = PhpAssertableJson::from_value(&value);
    assert!(std::ptr::eq(scope.value(), &value));
    scope.has_scope("user", |user| {
        user.r#where("id", &json!(1));
    });
    assert!(catch_unwind(AssertUnwindSafe(|| scope.interacted())).is_err());
    scope.where_null("meta").interacted();
    assert!(catch_unwind(|| PhpAssertableJson::from_value(&serde_json::Value::Null)).is_err());

    let mut app = app();
    let response = app.get("/200/[]").await.unwrap();
    let mut scope = PhpAssertableJson::from_response(&response);
    assert!(std::ptr::eq(
        scope.value(),
        response.decode_response_json().unwrap()
    ));
    scope.count(0).interacted();
}

#[tokio::test]
async fn fluent_json_conditional_callbacks_share_the_current_scope() {
    let mut app = app();
    let fixture = serde_json::json!({"body": r#"{"id":1,"active":true,"meta":null,"tag":"rust"}"#});
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_ok().assert_json_with(|scope| {
        let active = scope.value()["active"] == true;
        scope
            .when(active, |scope| {
                scope.has("active");
            })
            .unless(false, |scope| {
                scope.has("id");
            })
            .when_else(
                false,
                |_| panic!("条件为假"),
                |scope| {
                    scope.where_null("meta");
                },
            )
            .unless_else(
                true,
                |_| panic!("条件为真"),
                |scope| {
                    scope.has("tag");
                },
            );
    });
    fails(&response, |response| {
        response.assert_json_with(|scope| {
            scope
                .has_all(&["id", "active", "meta"])
                .when(false, |scope| {
                    scope.has("tag");
                });
        });
    });
}

#[tokio::test]
async fn json_assertions_follow_real_fixed_test_response_and_phpunit() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("reference/test-response.json")).unwrap();
    let mut app = app();
    for (index, case) in fixture["json_cases"].as_array().unwrap().iter().enumerate() {
        let body = case["body"].to_string();
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({"body":body}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_ok().assert_content(&body);
        let arguments = &case["arguments"];
        let optional_key = || arguments.get(0).and_then(serde_json::Value::as_str);
        let passed = catch_unwind(AssertUnwindSafe(|| {
            match case["method"].as_str().unwrap() {
                "assertJson" => {
                    response.assert_json_php(&arguments[0], arguments[1].as_bool().unwrap());
                }
                "assertJsonPath" => {
                    response.assert_json_path_php(arguments[0].as_str().unwrap(), &arguments[1]);
                }
                "assertJsonPathCanonicalizing" => {
                    response.assert_json_path_canonicalizing(
                        arguments[0].as_str().unwrap(),
                        &arguments[1],
                    );
                }
                "assertJsonFragment" => {
                    response.assert_json_fragment_php(&arguments[0]);
                }
                "assertJsonMissing" => {
                    response
                        .assert_json_missing_php(&arguments[0], arguments[1].as_bool().unwrap());
                }
                "assertJsonMissingExact" => {
                    response.assert_json_missing_exact(&arguments[0]);
                }
                "assertJsonMissingPath" => {
                    response.assert_json_missing_path_php(arguments[0].as_str().unwrap());
                }
                "assertJsonCount" => {
                    response.assert_json_count_php(
                        arguments[0].as_u64().unwrap().try_into().unwrap(),
                        arguments.get(1).and_then(serde_json::Value::as_str),
                    );
                }
                "assertJsonStructure" => {
                    response
                        .assert_json_structure_with_data(&arguments[0], &serde_json::Value::Null);
                }
                "assertExactJsonStructure" => {
                    response.assert_exact_json_structure_with_data(
                        &arguments[0],
                        &serde_json::Value::Null,
                    );
                }
                "assertSimilarJson" => {
                    response.assert_similar_json_php(&arguments[0]);
                }
                "assertExactJson" => {
                    response.assert_exact_json_php(&arguments[0]);
                }
                "assertJsonPaths" => {
                    for (path, expected) in arguments[0].as_object().unwrap() {
                        response.assert_json_path_php(path, expected);
                    }
                }
                "assertJsonPathsCanonicalizing" => {
                    response.assert_json_paths_canonicalizing(arguments[0].as_object().unwrap());
                }
                "assertJsonFragments" => {
                    for fragment in arguments[0].as_array().unwrap() {
                        response.assert_json_fragment_php(fragment);
                    }
                }
                "assertJsonMissingPaths" => {
                    let paths: Vec<_> = arguments[0]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|path| path.as_str().unwrap())
                        .collect();
                    for path in paths {
                        response.assert_json_missing_path_php(path);
                    }
                }
                "assertJsonIsArray" => {
                    response.assert_json_is_array(optional_key());
                }
                "assertJsonIsObject" => {
                    response.assert_json_is_object(optional_key());
                }
                method => panic!("未知 JSON 参考方法 {method}"),
            }
        }))
        .is_ok();
        assert_eq!(
            passed,
            case["passes"].as_bool().unwrap(),
            "JSON case {index}: {case}"
        );
    }
}

#[tokio::test]
async fn session_and_validation_assertions_follow_real_fixed_store_and_phpunit() {
    use serde_json::Value;
    let fixture: Value =
        serde_json::from_str(include_str!("reference/test-response.json")).unwrap();
    let mut app = app();
    for (index, case) in fixture["session_cases"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(case.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response
            .assert_ok()
            .assert_content(case["body"].as_str().unwrap());
        let args = case["arguments"].as_array().unwrap();
        let bag = |index: usize| args.get(index).and_then(Value::as_str).unwrap_or("default");
        let response_key =
            |index: usize| args.get(index).and_then(Value::as_str).unwrap_or("errors");
        let keys = |index: usize| {
            args.get(index)
                .filter(|value| !value.is_null())
                .map(|value| {
                    value
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|value| value.as_str().unwrap())
                        .collect::<Vec<_>>()
                })
        };
        let passed = catch_unwind(AssertUnwindSafe(|| {
            match case["method"].as_str().unwrap() {
                "assertSessionHas" => {
                    response.assert_session_has_php(args[0].as_str().unwrap(), args.get(1));
                }
                "assertSessionMissing" => {
                    response.assert_session_missing_php(args[0].as_str().unwrap(), args.get(1));
                }
                "assertSessionHasInput" => {
                    response.assert_session_has_input_php(args[0].as_str().unwrap(), args.get(1));
                }
                "assertSessionMissingInput" => {
                    response.assert_session_missing_input_php(args[0].as_str().unwrap());
                }
                "assertSessionHasAll" => {
                    response.assert_session_has_all(&args[0]);
                }
                "assertSessionHasNoErrors" => {
                    response.assert_session_has_no_errors();
                }
                "assertSessionHasErrors" => {
                    response.assert_session_has_errors(&args[0], args[1].as_str(), bag(2));
                }
                "assertSessionDoesntHaveErrors" => {
                    response.assert_session_doesnt_have_errors(&args[0], args[1].as_str(), bag(2));
                }
                "assertValid" => {
                    let keys = keys(0);
                    response.assert_valid_at(keys.as_deref(), bag(1), response_key(2));
                }
                "assertInvalid" => {
                    response.assert_invalid_at(args.first(), bag(1), response_key(2));
                }
                "assertOnlyInvalid" => {
                    response.assert_only_invalid(args.first(), bag(1), response_key(2));
                }
                "assertJsonValidationErrors" => {
                    response.assert_json_validation_errors_at(&args[0], response_key(1));
                }
                "assertOnlyJsonValidationErrors" => {
                    response.assert_only_json_validation_errors(&args[0], response_key(1));
                }
                "assertJsonMissingValidationErrors" => {
                    let keys = keys(0);
                    response
                        .assert_json_missing_validation_errors(keys.as_deref(), response_key(1));
                }
                "assertJsonValidationErrorFor" => {
                    response.assert_json_validation_error_for(
                        args[0].as_str().unwrap(),
                        response_key(1),
                    );
                }
                method => panic!("未知 Session 参考方法 {method}"),
            }
        }))
        .is_ok();
        assert_eq!(
            passed,
            case["passes"].as_bool().unwrap(),
            "Session case {index}: {case}"
        );
    }
}

fn flash_session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::contracts::session::Session as _;
    Box::pin(async move {
        request.session_mut()?.flash_input(serde_json::json!({
            "email":"ada@example.test","nullable":null,"profile":{"name":"Ada"}
        }))?;
        let mut errors = openrust::support::ViewErrorBag::new();
        let mut bag = openrust::support::MessageBag::default();
        bag.add("email", "Invalid email.");
        bag.add("0", "Invalid first item.");
        errors.put("login", bag);
        request
            .session_mut()?
            .flash("errors", serde_json::to_value(errors).unwrap())?;
        Ok(Response::from("flashed"))
    })
}
fn read_old_input(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::json(
            StatusCode::OK,
            serde_json::json!({"email":request.session()?.get_old_input(Some("email"))}),
        )
    })
}
#[tokio::test]
async fn assertions_do_not_consume_flashed_input_and_named_errors_across_real_session_requests() {
    let mut app = app();
    let first = app.get("/flash").await.unwrap();
    let mut diagnostics = Vec::new();
    assert!(std::ptr::eq(
        first
            .dump_session_to(&mut diagnostics, &["_old_input"])
            .unwrap(),
        &first
    ));
    let session: serde_json::Value = serde_json::from_slice(&diagnostics).unwrap();
    assert_eq!(session["_old_input"]["email"], "ada@example.test");
    assert!(session.get("errors").is_none());
    assert!(
        matches!(first.dd_session(&["_old_input"]), Err(HttpError::DumpAndDie(output)) if output.contains("ada@example.test"))
    );
    diagnostics.clear();
    first.dump_headers_to(&mut diagnostics).unwrap();
    assert!(
        String::from_utf8(diagnostics)
            .unwrap()
            .contains("set-cookie")
    );
    let expected_email = "ada@example.test";
    let email_matches = |value: &serde_json::Value| value.as_str() == Some(expected_email);
    type SessionPredicate<'a> = (&'a str, &'a dyn Fn(&serde_json::Value) -> bool);
    let predicates: [SessionPredicate<'_>; 3] = [
        ("_old_input.email", &email_matches),
        ("errors", &serde_json::Value::is_object),
        ("missing", &serde_json::Value::is_null),
    ];
    first.assert_session_has_all_where(predicates);
    first.assert_session_has_all_with([
        SessionExpectation::Present("_old_input.profile.name"),
        SessionExpectation::Equals("_old_input.email", &serde_json::json!(expected_email)),
        SessionExpectation::Matches("errors", &serde_json::Value::is_object),
        SessionExpectation::Equals("missing", &serde_json::Value::Null),
    ]);
    first.assert_session_has_inputs_with([
        SessionExpectation::Present("profile.name"),
        SessionExpectation::Equals("email", &serde_json::json!(expected_email)),
        SessionExpectation::Matches("email", &email_matches),
        SessionExpectation::Matches("nullable", &serde_json::Value::is_null),
        SessionExpectation::Matches("missing", &serde_json::Value::is_null),
    ]);
    first
        .assert_ok()
        .assert_session_has_input("email", "ada@example.test")
        .assert_session_has_input_php("email", None)
        .assert_session_has_inputs(&serde_json::json!(["email", "profile.name"]))
        .assert_session_has_inputs(&serde_json::json!({
            "0":"email","profile.name":"Ada"
        }))
        .assert_session_has_input_where("email", |value| value.as_str() == Some("ada@example.test"))
        .assert_session_has_input_where("nullable", serde_json::Value::is_null)
        .assert_session_has_input_where("missing", serde_json::Value::is_null)
        .assert_session_has_where("errors", serde_json::Value::is_object)
        .assert_session_has_where("missing", serde_json::Value::is_null)
        .assert_session_missing_where("errors", serde_json::Value::is_null)
        .assert_session_missing_where("missing", serde_json::Value::is_object)
        .assert_session_missing_input_php("nullable")
        .assert_session_missing_inputs(&["nullable", "missing"])
        .assert_session_missing_keys(&["_old_input.nullable", "missing"])
        .assert_session_has_errors(&serde_json::json!(["email", 0]), None, "login")
        .assert_session_has_errors_in("login", &serde_json::json!([0]), None)
        .assert_session_doesnt_have_errors(&serde_json::json!([1]), None, "login")
        .assert_invalid_at(
            Some(&serde_json::json!({"email":"Invalid"})),
            "login",
            "errors",
        )
        .assert_valid_at(None, "default", "errors");
    let first = first.with_exceptions([openrust::contracts::debug::SharedException::new(
        std::io::Error::other("session-diagnostic"),
    )]);
    let checks: [fn(&TestResponse) -> &TestResponse; 9] = [
        |response| response.assert_session_has_php("absent", None),
        |response| response.assert_session_missing_keys(&["_old_input.email"]),
        |response| {
            response.assert_session_has_input_php("email", Some(&serde_json::json!("wrong")))
        },
        |response| response.assert_session_has_inputs(&serde_json::json!(["email", "missing"])),
        |response| response.assert_session_has_inputs(&serde_json::json!({"profile.name":"wrong"})),
        |response| response.assert_session_has_inputs(&serde_json::json!({"nullable":null})),
        |response| response.assert_session_has_errors(&serde_json::json!([1]), None, "login"),
        |response| {
            response.assert_session_doesnt_have_errors(&serde_json::json!([0]), None, "login")
        },
        |response| {
            response.assert_session_has_errors_in("login", &serde_json::json!(["absent"]), None)
        },
    ];
    for check in checks {
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&first)));
        assert!(
            failure
                .unwrap_err()
                .downcast::<String>()
                .unwrap()
                .contains("session-diagnostic")
        );
    }
    fails(&first, |response| {
        response.assert_session_has_where("errors", serde_json::Value::is_null);
    });
    let predicate_ran = std::cell::Cell::new(false);
    fails(&first, |response| {
        response.assert_session_has_all_with([
            SessionExpectation::Equals("_old_input.email", &serde_json::json!("wrong")),
            SessionExpectation::Matches("errors", &|value| {
                predicate_ran.set(true);
                value.is_object()
            }),
        ]);
    });
    assert!(predicate_ran.get());
    predicate_ran.set(false);
    fails(&first, |response| {
        response.assert_session_has_inputs_with([
            SessionExpectation::Equals("nullable", &serde_json::Value::Null),
            SessionExpectation::Matches("email", &|value| {
                predicate_ran.set(true);
                email_matches(value)
            }),
        ]);
    });
    assert!(!predicate_ran.get());
    fails(&first, |response| {
        let predicates: [SessionPredicate<'_>; 2] = [
            ("errors", &serde_json::Value::is_object),
            ("_old_input.email", &serde_json::Value::is_null),
        ];
        response.assert_session_has_all_where(predicates);
    });
    fails(&first, |response| {
        response.assert_session_missing_where("errors", serde_json::Value::is_object);
    });
    fails(&first, |response| {
        response.assert_session_missing_where("missing", serde_json::Value::is_null);
    });
    fails(&first, |response| {
        response.assert_session_has_input_where("email", serde_json::Value::is_null);
    });
    fails(&first, |response| {
        response.assert_session_missing_keys(&["missing", "_old_input.email"]);
    });
    fails(&first, |response| {
        response.assert_session_missing_inputs(&["nullable", "email"]);
    });
    let cookie = first
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("assertion-session="))
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let request = || {
        ::http::Request::get("/old-input")
            .header("cookie", cookie)
            .body(axum::body::Body::empty())
            .unwrap()
    };
    app.call(request())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("email", serde_json::json!("ada@example.test"))
        .assert_json_path_where("email", |email: String| email == "ada@example.test")
        .assert_json_missing_path("absent")
        .assert_session_missing_input("email")
        .assert_session_has_no_errors();
    let response = app.call(request()).await.unwrap();
    response
        .assert_json_path("email", &serde_json::Value::Null)
        .assert_json_path_where("email", |email: Option<String>| email.is_none())
        .assert_session_missing_input("email");
    fails(&response, |response| {
        response.assert_json_path_where("email", |_: String| true);
    });
}

fn redirect_errors(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::contracts::session::Session as _;
    Box::pin(async move {
        let bag_name = request.route("bag").unwrap().to_owned();
        let previous = openrust::support::facades::Url::previous(request, None)?;
        let mut errors = openrust::support::ViewErrorBag::new();
        let mut bag = openrust::support::MessageBag::default();
        bag.add("email", "邮箱无效");
        errors.put(&bag_name, bag);
        request
            .session_mut()?
            .flash("errors", serde_json::to_value(errors).unwrap())?;
        Ok(
            Response::new((StatusCode::FOUND, axum::body::Body::empty()))
                .header(http::header::LOCATION, previous.parse().unwrap()),
        )
    })
}

#[tokio::test]
async fn validation_assertions_distinguish_missing_and_non_collection_json_error_bags() {
    use serde_json::json;

    let mut app = app();
    for (body, valid) in [
        (json!({"validation": {}}), true),
        (json!({"validation": {"errors": []}}), true),
        (json!({"validation": {"errors": {}}}), true),
        (json!({"validation": {"errors": null}}), false),
        (json!({"validation": {"errors": false}}), false),
        (json!({"validation": {"errors": ""}}), false),
        (json!({"validation": {"errors": "é"}}), false),
    ] {
        let fixture = json!({"body": body.to_string(), "content_type": "application/json"});
        let response = app
            .call(
                ::http::Request::post("/fixture")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(fixture.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        response.assert_valid_at(Some(&["email"]), "default", "validation.errors");
        if body["validation"]["errors"] == "é" {
            for key in ["0", "00", " +1 ", "-2"] {
                fails(&response, |response| {
                    response.assert_valid_at(Some(&[key]), "default", "validation.errors");
                });
            }
            response.assert_valid_at(
                Some(&["2", "-3", "1.0", "1e0"]),
                "default",
                "validation.errors",
            );
        }
        if valid {
            response.assert_valid_at(None, "default", "validation.errors");
        } else {
            fails(&response, |response| {
                response.assert_valid_at(None, "default", "validation.errors");
            });
        }
    }
}

#[tokio::test]
async fn validation_assertions_handle_empty_responses_and_report_actual_errors() {
    let mut app = app();
    let empty = app.get("/empty-json").await.unwrap();
    empty
        .assert_no_content()
        .assert_json_missing_validation_errors(Some(&["email"]), "errors")
        .assert_valid_at(None, "default", "errors");
    fails(&empty, |response| {
        response.assert_json_validation_error_for("email", "errors");
    });

    let invalid = app.get("/json-errors").await.unwrap();
    let failure = catch_unwind(AssertUnwindSafe(|| {
        invalid
            .assert_json_validation_errors_at(&serde_json::json!({"email": "错误预期"}), "errors");
    }))
    .unwrap_err();
    let detail = failure.downcast::<String>().unwrap();
    assert!(detail.contains("错误预期"));
    assert!(detail.contains("邮箱无效"));

    let response = app.get("/json-null-error").await.unwrap();
    let bag = "validation.errors";
    let selected = serde_json::json!(["contact.email"]);
    response
        .assert_json_validation_error_for("contact.email", bag)
        .assert_json_validation_errors_at(&selected, bag)
        .assert_only_json_validation_errors(&selected, bag)
        .assert_json_missing_validation_errors(Some(&["contact.email"]), bag);
    fails(&response, |response| {
        response.assert_json_validation_error_for("contact.phone", bag);
    });
    fails(&response, |response| {
        response.assert_json_validation_errors_at(
            &serde_json::json!({"contact.email": "required"}),
            bag,
        );
    });
    fails(&response, |response| {
        response.assert_json_missing_validation_errors(None, bag);
    });

    let response = app.get("/json-numbered-error").await.unwrap();
    response.assert_only_json_validation_errors(&serde_json::json!(["email", "0"]), "errors");
    response.assert_only_json_validation_errors(&serde_json::json!(["email", 0]), "errors");
    fails(&response, |response| {
        response.assert_only_json_validation_errors(&serde_json::json!(["email"]), "errors");
    });

    let response = app.get("/json-list-errors").await.unwrap();
    response.assert_only_json_validation_errors(&serde_json::json!([0, 1]), "errors");
    fails(&response, |response| {
        response.assert_json_validation_errors_at(&serde_json::json!([2]), "errors");
    });
    response
        .assert_json_validation_error_for("0", "errors")
        .assert_json_validation_error_for("1", "errors")
        .assert_json_validation_errors_at(&serde_json::json!(["0", "1"]), "errors")
        .assert_only_json_validation_errors(&serde_json::json!(["0", "1"]), "errors")
        .assert_json_missing_validation_errors(Some(&["1", "00", "+0", "2"]), "errors");
    fails(&response, |response| {
        response.assert_json_missing_validation_errors(Some(&["0"]), "errors");
    });
    fails(&response, |response| {
        response.assert_json_validation_error_for("00", "errors");
    });
    fails(&response, |response| {
        response.assert_only_json_validation_errors(&serde_json::json!(["0"]), "errors");
    });
}

#[tokio::test]
async fn redirect_back_with_errors_uses_real_session_and_named_bags() {
    let mut app = app();
    for path in ["/redirect-errors/default", "/json-errors"] {
        let response = app.get(path).await.unwrap();
        let error = catch_unwind(AssertUnwindSafe(|| {
            response.assert_ok();
        }))
        .unwrap_err();
        assert!(error.downcast::<String>().unwrap().contains("邮箱无效"));
    }
    for bag in ["default", "login"] {
        let response =
            openrust::testing::MakesHttpRequests::get(app.app(), format!("/redirect-errors/{bag}"))
                .from("/from?step=2")
                .await;
        response.assert_redirect_back().assert_session_has_errors(
            &serde_json::json!({"email":"邮箱无效"}),
            None,
            bag,
        );
        if bag == "default" {
            response
                .assert_redirect_back_with_errors(&["email"])
                .assert_redirect_back_with_errors(&[]);
            fails(&response, |r| {
                r.assert_redirect_back_with_errors(&["missing"]);
            });
            fails(&response, |r| {
                r.assert_redirect_back_without_errors();
            });
        } else {
            response
                .assert_redirect_back_without_errors()
                .assert_invalid_in(bag, &["email"]);
            fails(&response, |r| {
                r.assert_redirect_back_with_errors(&["email"]);
            });
        }
    }
}

#[tokio::test]
async fn cyclic_report_sources_do_not_hide_the_failed_assertion() {
    #[derive(Debug)]
    struct Cycle;

    impl std::fmt::Display for Cycle {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("cyclic-report")
        }
    }

    impl std::error::Error for Cycle {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(self)
        }
    }

    let response = app()
        .get("/200")
        .await
        .unwrap()
        .with_exceptions([openrust::contracts::debug::SharedException::new(Cycle)]);
    let failure = catch_unwind(AssertUnwindSafe(|| {
        response.assert_header_present("x-missing");
    }))
    .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("x-missing") && message.contains("异常来源链已截断"));
    assert!(message.matches("cyclic-report").count() <= 2);
}

#[tokio::test]
async fn response_diagnostics_excerpt_html_at_a_utf8_boundary() {
    let mut app = app();
    let visible = format!("<body>{}", "a".repeat(1993));
    let response = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::json!({"body": format!("<head>hidden</head>{visible}界tail")})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    response.assert_ok();
    let failure = catch_unwind(AssertUnwindSafe(|| {
        response.assert_status(404);
    }))
    .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains(&format!("HTTP 200 OK\n{visible}…")));
    assert!(!message.contains("hidden") && !message.contains("tail"));
}

#[tokio::test]
async fn failed_assertions_include_named_session_errors_without_old_input() {
    let mut app = app();
    let response = app.get("/flash").await.unwrap();
    response.assert_ok().assert_invalid_in("login", &["email"]);
    let failure = catch_unwind(AssertUnwindSafe(|| {
        response.assert_header_present("x-missing");
    }))
    .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    for expected in ["响应的会话验证错误", "login", "email", "Invalid email."] {
        assert!(message.contains(expected), "{message}");
    }
    assert!(!message.contains("ada@example.test"));
}

#[tokio::test]
async fn native_session_and_errors_read_real_response_snapshots() {
    use serde_json::json;

    let mut app = app();
    let flashed = app.get("/flash").await.unwrap();
    assert_eq!(
        flashed.session("_old_input.profile.name"),
        Some(&json!("Ada"))
    );
    assert_eq!(flashed.session("_old_input.nullable"), Some(&json!(null)));
    assert_eq!(flashed.session("missing"), None);
    flashed
        .assert_session_present("_old_input.profile")
        .assert_session_where("_old_input.email", |email: String| {
            email.ends_with("@example.test")
        })
        .assert_session_where("_old_input.nullable", |value: Option<String>| {
            value.is_none()
        })
        .assert_invalid_in("login", &["email", "0"])
        .assert_invalid_in("login", &[]);
    fails(&flashed, |response| {
        response.assert_session_present("_old_input.nullable");
    });
    fails(&flashed, |response| {
        response.assert_session_where("missing", |_: Option<String>| true);
    });
    fails(&flashed, |response| {
        response.assert_session_where("_old_input.email", |_: u32| true);
    });
    fails(&flashed, |response| {
        response.assert_invalid_in("default", &[]);
    });
    fails(&flashed, |response| {
        response.assert_invalid_in("login", &["missing"]);
    });

    let named = app.get("/redirect-errors/default").await.unwrap();
    named.assert_invalid_messages(&[("email", "无效")]);
    let json_errors = app.get("/json-errors").await.unwrap();
    json_errors.assert_invalid_messages(&[("email", "无效")]);
    fails(&json_errors, |response| {
        response.assert_invalid_messages(&[("email", "expected")]);
    });

    let fixture = json!({
        "body":json!({"errors":{"email":["from JSON"],"account.name":["required"]}}).to_string(),
        "content_type":"text/plain",
        "session":{"errors":{
            "default":{"email":["from session"],"name":["name is required"]},
            "other":"malformed",
            "login":{"email":["required"]}
        }},
    });
    let merged = app
        .call(
            ::http::Request::post("/fixture")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(fixture.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    merged
        .assert_invalid(&["email", "name", "account.name"])
        .assert_invalid_in("login", &["email"])
        .assert_valid(&["unused"])
        .assert_invalid_messages(&[("email", "from JSON"), ("name", "required")]);
    fails(&merged, |response| {
        response.assert_valid(&[]);
    });
    fails(&merged, |response| {
        response.assert_invalid(&["account"]);
    });
    fails(&merged, |response| {
        response.assert_invalid_messages(&[("email", "from session")]);
    });
}
