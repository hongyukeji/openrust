use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    Error, ErrorContext, OrAbort, Result, abort_if, abort_with,
    foundation::configuration::{ReportDecision, Routing},
    http::{HttpFuture, IntoResponse, Request, Response},
    support::facades::Route,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

#[derive(Debug, openrust::errors::Status)]
#[status(409)]
struct Outdated;

impl fmt::Display for Outdated {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("资源版本已变化")
    }
}

impl std::error::Error for Outdated {}

#[derive(Debug)]
struct PrivateFailure;

impl fmt::Display for PrivateFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("内部服务凭据查找失败")
    }
}

impl std::error::Error for PrivateFailure {}

#[test]
fn typed_error_preserves_cause_location_and_explicit_status() {
    let line = line!() + 1;
    let original = Error::from(Outdated);
    assert!(original.is::<Outdated>());
    assert_eq!(original.status(), 409);
    assert_eq!(original.location().unwrap().line(), line);
    let with_context = original.clone().context("保存资源");
    assert_eq!(with_context.to_string(), "保存资源: 资源版本已变化");
    assert!(with_context.chain().last().unwrap().is::<Outdated>());
    assert_eq!(original.to_string(), "资源版本已变化");
    assert_eq!(Error::new(412, Outdated).status(), 412);
    assert_eq!(None::<()>.or_abort(410).unwrap_err().status(), 410);
    assert_eq!(Some(3).or_abort(404).unwrap(), 3);
    assert_eq!(abort_if(true, 403).unwrap_err().status(), 403);
    assert!(abort_if(false, 403).is_ok());
    let lazy_context = Ok::<_, Outdated>(7)
        .with_context(|| -> String { panic!("成功结果不应计算诊断") });
    assert_eq!(lazy_context.unwrap(), 7);
}

async fn read() -> Result<&'static str> {
    Err::<(), _>(Outdated).context("尝试读取内部缓存")?;
    Ok("ready")
}

async fn unexpected() -> Result<&'static str> {
    Err::<(), _>(PrivateFailure).context("读报表失败")?;
    Ok("ready")
}

fn customized(_: &mut Request) -> HttpFuture<'_, Result<Response>> {
    Box::pin(async {
        Err(Error::new(412, Outdated)
            .with_header("x-exception", "from-error")
            .with_header("retry-after", "60")
            .with_header("invalid header", "skip"))
    })
}

#[test]
fn abort_macro_converts_error_and_preserves_the_call_site() {
    fn missing() -> Result<()> {
        openrust::abort!(404,);
    }

    fn captured(id: u32) -> Result<String> {
        openrust::abort!(409, "Report {id} is already queued");
    }

    fn formatted(id: u32) -> Result<String> {
        openrust::abort!(409, "Report {} is already queued", id,);
    }

    fn supplied(message: String) -> Result<(), openrust::http::HttpError> {
        openrust::abort!(403, message);
    }

    let error = missing().unwrap_err();
    assert_eq!(error.status(), 404);
    assert!(
        error
            .location()
            .unwrap()
            .file()
            .ends_with("tests/native_error.rs")
    );
    assert_eq!(
        captured(7).unwrap_err().to_string(),
        "Report 7 is already queued"
    );
    assert_eq!(
        formatted(7).unwrap_err().to_string(),
        "Report 7 is already queued"
    );
    assert!(matches!(
        supplied("forbidden".into()),
        Err(openrust::http::HttpError::Application(error)) if error.status() == 403
    ));
}

#[tokio::test]
async fn native_error_uses_the_real_http_boundary() {
    let reports = Arc::new(AtomicUsize::new(0));
    let observer = reports.clone();
    let application = TestApp::create(|builder| {
        builder
            .with_routing(Routing::default().web(|| {
                Route::get("/error/conflict", read)?;
                Route::get("/error/private", unexpected)?;
                Route::get("/error/customized", customized)?;
                Route::get("/error/queued", || async {
                    async fn queue() -> Result<String> {
                        openrust::abort!(409, "Report {} is already queued", 42);
                    }
                    queue().await
                })?;
                Route::get("/error/paused", || {
                    abort_with(503, "维护中").with_header("retry-after", "30")
                })?;
                Ok(())
            }))
            .with_exceptions(move |exceptions| {
                exceptions.render(|_: &Outdated, request| {
                    (request.path() == "error/customized").then(|| {
                        "overridden"
                            .with_status(418)
                            .with_header("x-exception", "from-renderer")
                    })
                });
                exceptions.report(move |_: &PrivateFailure| {
                    observer.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Continue
                });
            })
    })
    .unwrap();
    let app = application.app();
    MakesHttpRequests::get(app, "/error/conflict")
        .header("accept", "application/json")
        .await
        .assert_status(409)
        .assert_json_path("message", &json!("资源版本已变化"));
    MakesHttpRequests::get(app, "/error/private")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_dont_see("内部服务凭据查找失败", false);
    assert_eq!(reports.load(Ordering::Relaxed), 1);
    MakesHttpRequests::get(app, "/error/customized")
        .await
        .assert_status(418)
        .assert_header("x-exception", "from-renderer")
        .assert_header("retry-after", "60");
    MakesHttpRequests::get(app, "/error/queued")
        .header("accept", "application/json")
        .await
        .assert_status(409)
        .assert_json_path("message", &json!("Report 42 is already queued"));
    MakesHttpRequests::get(app, "/error/paused")
        .header("accept", "application/json")
        .await
        .assert_status(503)
        .assert_json_path("message", &json!("维护中"))
        .assert_header("retry-after", "30");
}

#[tokio::test]
async fn registered_status_precedes_derived_status_and_preserves_explicit_status() {
    let reported = Arc::new(AtomicUsize::new(0));
    let observer = reported.clone();
    let application = TestApp::create(|builder| {
        builder
            .with_routing(Routing::default().web(|| {
                Route::get("/error/registered", read)?;
                Route::get("/error/explicit", customized)?;
                Ok(())
            }))
            .with_exceptions(move |exceptions| {
                exceptions.status::<Outdated>(503).status::<Outdated>(410);
                exceptions.report(move |_: &Outdated| {
                    observer.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Continue
                });
            })
    })
    .unwrap();

    assert_eq!(Error::from(Outdated).status(), 409);
    MakesHttpRequests::get(application.app(), "/error/registered")
        .header("accept", "application/json")
        .await
        .assert_status(410)
        .assert_json_path("message", &json!("资源版本已变化"));
    MakesHttpRequests::get(application.app(), "/error/explicit")
        .header("accept", "application/json")
        .await
        .assert_status(412)
        .assert_header("retry-after", "60");
    assert_eq!(reported.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn debug_response_shows_application_context() {
    let application = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"debug": true, "name": "Example", "key": "a".repeat(32), "locale": "en", "fallback_locale": "en"}),
                )]
                .into())
            })
            .with_routing(Routing::default().web(|| {
                Route::get("/error/debug", unexpected)?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(application.app(), "/error/debug")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_json_path("message", &json!("读报表失败: 内部服务凭据查找失败"));
}

#[tokio::test]
async fn configured_server_error_keeps_typed_report_in_the_test_response() {
    let application = TestApp::create(|builder| {
        builder
            .with_routing(Routing::default().web(|| {
                Route::get("/error/resolved", read)?;
                Ok(())
            }))
            .with_exceptions(|exceptions| {
                exceptions.status::<Outdated>(503);
            })
    })
    .unwrap();

    MakesHttpRequests::get(application.app(), "/error/resolved")
        .header("accept", "application/json")
        .await
        .assert_status(503)
        .assert_error::<Outdated>()
        .assert_reported::<Outdated>();
}

fn diagnostic_example() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","debug":true}),
                )]
                .into())
            })
            .with_routing(
                Routing::default()
                    .web(|| {
                        Route::get("/error/diagnostics", unexpected)?;
                        Ok(())
                    })
                    .api(|| {
                        Route::get("/diagnostics", unexpected)?;
                        Ok(())
                    }),
            )
    })
    .unwrap()
}

#[tokio::test]
async fn native_debug_diagnostics_include_type_and_origin_in_json() {
    let fixture = diagnostic_example();
    MakesHttpRequests::get(fixture.app(), "/error/diagnostics")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_json_path("error", &json!(std::any::type_name::<PrivateFailure>()))
        .assert_json_path_where("file", |value| {
            value
                .as_str()
                .is_some_and(|file| file.ends_with("tests/native_error.rs"))
        })
        .assert_json_path_where("line", |value| value.as_u64().is_some_and(|line| line > 0))
        .assert_json_path("causes.0", &json!("内部服务凭据查找失败"));

    MakesHttpRequests::get(fixture.app(), "/api/diagnostics")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_json_path("success", &json!(false))
        .assert_json_path("error", &json!(std::any::type_name::<PrivateFailure>()))
        .assert_json_path("causes.0", &json!("内部服务凭据查找失败"));
}

#[tokio::test]
async fn native_debug_diagnostics_include_source_and_redacted_request_in_html() {
    let fixture = diagnostic_example();
    let response = MakesHttpRequests::get(fixture.app(), "/error/diagnostics")
        .header("accept", "text/html")
        .header("x-diagnostic-id", "<visible-request-header>")
        .header("authorization", "Bearer hide-this-header")
        .await;
    response
        .assert_status(500)
        .assert_see("tests/native_error.rs:", false)
        .assert_see_html("&lt;visible-request-header&gt;")
        .assert_dont_see("<visible-request-header>", false)
        .assert_dont_see("hide-this-header", false);
}

#[tokio::test]
async fn failed_native_renderer_reports_view_and_keeps_the_original_exception() {
    let views_reported = Arc::new(AtomicUsize::new(0));
    let observed = views_reported.clone();
    let fixture = TestApp::create(|builder| {
        builder
            .with_errors(move |errors, _| {
                errors
                    .render(|_: &PrivateFailure, _, _| {
                        Some(openrust::view::view("missing-renderer-view", ()))
                    })
                    .report::<openrust::view::ViewError>(move |_| {
                        observed.fetch_add(1, Ordering::Relaxed);
                    })
                    .respond(|response, error, _| {
                        if error.is::<PrivateFailure>() {
                            response.with_header("x-original-error", "private")
                        } else {
                            response
                        }
                    });
            })
            .with_routing(Routing::default().web(|| {
                Route::get("/error/renderer-failure", || {
                    Error::new(404, PrivateFailure).with_header("x-origin", "kept")
                })?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(fixture.app(), "/error/renderer-failure")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_exact_json(&json!({"message": "Server Error"}))
        .assert_header("x-original-error", "private")
        .assert_header("x-origin", "kept")
        .assert_error::<PrivateFailure>()
        .assert_reported::<openrust::view::ViewError>();
    assert_eq!(views_reported.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn failed_native_responder_uses_default_response_without_reentering_the_callback() {
    let responses = Arc::new(AtomicUsize::new(0));
    let reports = Arc::new(AtomicUsize::new(0));
    let fixture = TestApp::create(|builder| {
        let responses = responses.clone();
        let reports = reports.clone();
        builder
            .with_errors(move |errors, _| {
                errors
                    .respond(move |response, error, _| {
                        if error.is::<PrivateFailure>() {
                            responses.fetch_add(1, Ordering::Relaxed);
                            openrust::view::view("missing-responder-view", ()).into_response()
                        } else {
                            response
                        }
                    })
                    .report::<openrust::view::ViewError>(move |_| {
                        reports.fetch_add(1, Ordering::Relaxed);
                    });
            })
            .with_routing(Routing::default().web(|| {
                Route::get("/error/responder-failure", || {
                    Error::new(404, PrivateFailure).with_header("x-origin", "kept")
                })?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(fixture.app(), "/error/responder-failure")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_exact_json(&json!({"message": "Server Error"}))
        .assert_header("x-origin", "kept")
        .assert_error::<PrivateFailure>()
        .assert_reported::<openrust::view::ViewError>();
    assert_eq!(responses.load(Ordering::Relaxed), 1);
    assert_eq!(reports.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn exception_files_keep_the_original_error_and_use_the_served_body_headers() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use openrust::{contracts::foundation::Application as _, http::File};

    let callbacks = Arc::new(AtomicUsize::new(0));
    let calls = callbacks.clone();
    let fixture = TestApp::create(|builder| {
        builder
            .with_errors(move |errors, _| {
                errors
                    .render(|_: &PrivateFailure, request, status| {
                        let file = match request.path() {
                            "error/renderer-file" => "exception.html",
                            "error/renderer-missing-file" => "missing-exception.html",
                            _ => return None,
                        };
                        Some((status, File::new(file)))
                    })
                    .respond(move |response, _, request| {
                        calls.fetch_add(1, Ordering::Relaxed);
                        let response = match request.path() {
                            "error/responder-file" => {
                                Response::new((response.status(), File::new("exception.html")))
                            }
                            "error/responder-missing-file" => Response::new((
                                response.status(),
                                File::new("missing-exception.html"),
                            )),
                            _ => response,
                        };
                        response
                            .with_header("content-encoding", "gzip")
                            .with_header("content-length", "999")
                            .with_header("content-range", "bytes 3-4/999")
                            .with_header("x-file-response", "observed")
                    });
            })
            .with_routing(Routing::default().web(|| {
                for path in [
                    "/error/renderer-file",
                    "/error/renderer-missing-file",
                    "/error/responder-file",
                    "/error/responder-missing-file",
                ] {
                    Route::get(path, || Error::new(503, PrivateFailure))?;
                }
                Ok(())
            }))
    })
    .unwrap();
    let page = "<h1>File exception page</h1>";
    std::fs::write(fixture.app().base_path().join("exception.html"), page).unwrap();

    for path in ["/error/renderer-file", "/error/responder-file"] {
        MakesHttpRequests::get(fixture.app(), path)
            .header("accept", "text/html")
            .await
            .assert_status(503)
            .assert_content(page)
            .assert_header("content-type", "text/html")
            .assert_header("content-length", page.len().to_string().as_str())
            .assert_header("x-file-response", "observed")
            .assert_header_missing("content-encoding")
            .assert_header_missing("content-range")
            .assert_error::<PrivateFailure>();
    }

    for path in [
        "/error/renderer-missing-file",
        "/error/responder-missing-file",
    ] {
        MakesHttpRequests::get(fixture.app(), path)
            .header("accept", "application/json")
            .await
            .assert_status(404)
            .assert_exact_json(&json!({"message": "Not Found"}))
            .assert_header_missing("content-encoding")
            .assert_header_missing("content-range")
            .assert_error::<PrivateFailure>();
    }
    assert_eq!(callbacks.load(Ordering::Relaxed), 4);
}
