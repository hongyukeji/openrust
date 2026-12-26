use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    errors::Panic,
    foundation::configuration::{ReportDecision, Routing},
    http::{BorrowedNext, HttpError, Request, Response, middleware},
    routing::{MiddlewareEntry, RouteGroup},
    support::facades::Route,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

async fn failing_handler() -> &'static str {
    tokio::task::yield_now().await;
    panic!("internal panic fixture");
}

#[tokio::test]
async fn handler_panic_is_rendered_and_the_application_remains_available() {
    let app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().web(|| {
            Route::get("/protected-panic", failing_handler)?;
            Route::get("/protected-ready", || "still available")?;
            Ok(())
        }))
    })
    .unwrap();

    MakesHttpRequests::get(app.app(), "/protected-panic")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_json_path("message", json!("Server Error"))
        .assert_error_where::<Panic>(|panic| {
            panic.location().is_some_and(|location| {
                Path::new(&location.file).ends_with("tests/http_panic_boundary.rs")
            })
        })
        .assert_reported::<Panic>()
        .assert_dont_see_html("internal panic fixture");

    MakesHttpRequests::get(app.app(), "/protected-ready")
        .await
        .assert_ok()
        .assert_content("still available");
}

#[middleware]
async fn global_panic(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    if request.trimmed_path() == "global-panic" {
        tokio::task::yield_now().await;
        panic!("global middleware fixture");
    }
    next.run(request).await
}

#[middleware]
async fn group_panic(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    if request.trimmed_path() == "group-panic" {
        panic!("group middleware fixture");
    }
    next.run(request).await
}

#[tokio::test]
async fn debug_panics_in_global_and_group_middleware_have_the_actual_origin() {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","debug":true}),
                )]
                .into())
            })
            .with_middleware(|middleware, _| {
                middleware
                    .append(Arc::new(global_panic()))
                    .alias("panic-fixture", Arc::new(group_panic()))
                    .group("panic-group", [MiddlewareEntry::named("panic-fixture")]);
            })
            .with_route_files(Routing::default().web(|| {
                Route::group(RouteGroup::new().middleware_name("panic-group"), |router| {
                    router.get("/group-panic", || "unreachable");
                    router.get("/ready", || "available");
                    router.get("/dependency-panic", || {
                        let mut document = json!(false);
                        document["child"] = json!(true);
                        "unreachable"
                    });
                    Ok(())
                })
            }))
    })
    .unwrap();

    for (path, message) in [
        ("/global-panic", "global middleware fixture"),
        ("/group-panic", "group middleware fixture"),
    ] {
        let response = MakesHttpRequests::get(fixture.app(), path)
            .header("accept", "application/json")
            .await;
        response
            .assert_status(500)
            .assert_json_path_where("message", |value: String| value.ends_with(message))
            .assert_json_path_where("file", |file: String| {
                Path::new(&file).ends_with("tests/http_panic_boundary.rs")
            })
            .assert_json_path_where("line", |line: u64| line > 0)
            .assert_json_path("error", json!(std::any::type_name::<Panic>()))
            .assert_json_path("causes", json!([]))
            .assert_reported::<Panic>();
        let Some(HttpError::Application(error)) = response.error() else {
            panic!("异常应保留原生 Error");
        };
        assert!(error.location().is_none());
        assert!(error.backtrace().is_some());
    }
    MakesHttpRequests::get(fixture.app(), "/dependency-panic")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_json_path_where("file", |file: String| {
            let file = file.replace('\\', "/");
            file.starts_with("serde_json-") && file.ends_with("/src/value/index.rs")
        })
        .assert_json_path_where("message", |message: String| {
            message.starts_with("panic at serde_json-") && message.contains("cannot access key")
        });
    MakesHttpRequests::get(fixture.app(), "/dependency-panic")
        .header("accept", "text/html")
        .await
        .assert_status(500)
        .assert_see_html("<h2>Panic 位置</h2><p><code>serde_json-");

    MakesHttpRequests::get(fixture.app(), "/ready")
        .await
        .assert_ok()
        .assert_content("available");
}

#[tokio::test]
async fn failing_renderer_is_not_reentered_and_uses_the_built_in_production_response() {
    let calls = Arc::new(AtomicUsize::new(0));
    let reports = Arc::new(AtomicUsize::new(0));
    let fixture = TestApp::create(|builder| {
        builder.with_exceptions(|exceptions| {
            let calls = calls.clone();
            exceptions.render::<HttpError>(move |_, _| {
                calls.fetch_add(1, Ordering::Relaxed);
                panic!("renderer fixture");
            });
            let reports = reports.clone();
            exceptions.report::<Panic>(move |_| {
                reports.fetch_add(1, Ordering::Relaxed);
                ReportDecision::Continue
            });
        })
    })
    .unwrap();

    MakesHttpRequests::get(fixture.app(), "/missing")
        .await
        .assert_status(500)
        .assert_header_contains("content-type", "text/html")
        .assert_see_html("Server Error")
        .assert_dont_see_html("renderer fixture")
        .assert_error::<Panic>()
        .assert_reported::<Panic>();
    MakesHttpRequests::get(fixture.app(), "/missing")
        .header("accept", "application/json")
        .await
        .assert_status(500)
        .assert_exact_json(json!({"message":"Server Error"}))
        .assert_error::<Panic>()
        .assert_reported::<Panic>();
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    assert_eq!(reports.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn debug_responder_panic_returns_minimal_json_even_for_html_requests() {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env":"testing","locale":"en","debug":true}),
                )]
                .into())
            })
            .with_exceptions(|exceptions| {
                exceptions.respond_async(|_, _, _| {
                    Box::pin(async {
                        tokio::task::yield_now().await;
                        panic!("async responder fixture");
                    })
                });
            })
    })
    .unwrap();

    let response = MakesHttpRequests::get(fixture.app(), "/missing")
        .header("accept", "text/html")
        .await;
    response
        .assert_status(500)
        .assert_header("content-type", "application/json")
        .assert_json_path_where("message", |message: String| {
            message.starts_with("panic at ")
                && message
                    .replace('\\', "/")
                    .contains("tests/http_panic_boundary.rs:")
                && message.ends_with(": async responder fixture")
        })
        .assert_error::<Panic>()
        .assert_reported::<Panic>();
    let json: serde_json::Value = serde_json::from_slice(response.body()).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 1);
}
