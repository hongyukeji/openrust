use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::debug::SharedException,
    foundation::{Application, configuration::ReportDecision},
    support::{
        facades::{App, Exceptions, Facade},
        report,
    },
};
use std::{
    ffi::OsString,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
struct Probe(CommandDefinition);
impl Command for Probe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            report(std::io::Error::other("artisan-recovered"))
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            output.info("continued");
            Ok(0)
        })
    }
}
fn commands(artisan: &mut openrust::console::Application) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
        "report:recover",
    )))))
}
#[tokio::test]
async fn report_helper_continues_artisan_and_uses_its_application_handler() {
    let root = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let code = Application::configure(root.path().into())
        .with_artisan_commands(commands)
        .with_exceptions(move |exceptions| {
            exceptions.report::<std::io::Error>(move |_| {
                observed.fetch_add(1, Ordering::SeqCst);
                ReportDecision::Continue
            });
        })
        .create()
        .unwrap()
        .handle_command(&[OsString::from("report:recover")])
        .await
        .unwrap();
    assert_eq!(code, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let log = std::fs::read_to_string(root.path().join("storage/logs/app.log")).unwrap();
    assert!(log.contains("artisan-recovered"));
}
#[tokio::test]
async fn helper_keeps_shared_identity_fake_capture_and_application_isolation() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().into())
        .with_exceptions(|exceptions| {
            exceptions.dont_report_duplicates();
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    App::set_facade_application(Some(&app), async {
        let fake = Exceptions::fake().unwrap();
        let error = SharedException::new(std::io::Error::other("same-instance"));
        report(error.clone()).await.unwrap();
        report(error.clone()).await.unwrap();
        fake.assert_reported_count(2);
        let retained = fake.reported();
        let first = openrust::contracts::debug::Exception::Error(&retained[0]);
        let second = openrust::contracts::debug::Exception::Error(&retained[1]);
        assert!(std::ptr::eq(
            first.downcast_ref::<std::io::Error>().unwrap(),
            second.downcast_ref::<std::io::Error>().unwrap()
        ));
        Exceptions::assert_reported::<std::io::Error>().unwrap();
    })
    .await;
    assert!(report(std::io::Error::other("outside")).await.is_err());
}

#[tokio::test]
async fn helper_obeys_real_duplicate_policy_without_a_fake() {
    let root = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let mut app = Application::configure(root.path().into())
        .with_exceptions(move |exceptions| {
            exceptions
                .dont_report_duplicates()
                .report::<std::io::Error>(move |_| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    ReportDecision::Stop
                });
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    App::set_facade_application(Some(&app), async {
        let error = SharedException::new(std::io::Error::other("same-instance"));
        report(error.clone()).await.unwrap();
        report(error).await.unwrap();
        report(std::io::Error::other("same-instance"))
            .await
            .unwrap();
    })
    .await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[derive(Debug)]
struct MissingReport;

impl std::fmt::Display for MissingReport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("report not found")
    }
}

impl std::error::Error for MissingReport {}

#[tokio::test]
async fn root_report_runs_in_http_scope_before_the_handler_continues() {
    use openrust::{
        foundation::configuration::Routing,
        support::facades::{Context, Route},
        testing::{MakesHttpRequests, TestApp},
    };

    let calls = Arc::new(AtomicUsize::new(0));
    let route_calls = calls.clone();
    let test = TestApp::create(|builder| {
        builder
            .with_exceptions(move |exceptions| {
                exceptions
                    .status::<MissingReport>(404)
                    .report::<MissingReport>(|_| panic!("client errors must not report"))
                    .report::<std::io::Error>(|_| panic!("first reporter failed"))
                    .report::<std::io::Error>(move |error| {
                        assert_eq!(error.to_string(), "recoverable lookup");
                        assert_eq!(
                            Context::get("trace").unwrap(),
                            Some("report fixture".into())
                        );
                        calls.fetch_add(1, Ordering::SeqCst);
                        ReportDecision::Continue
                    });
            })
            .with_routing(Routing::default().web(move || {
                Route::get("/root-report", move || {
                    Context::add("trace", "report fixture".into()).unwrap();
                    openrust::report(MissingReport);
                    openrust::report(openrust::abort(404));
                    openrust::report(std::io::Error::other("recoverable lookup"));
                    assert_eq!(route_calls.load(Ordering::SeqCst), 1);
                    "continued"
                })?;
                Ok(())
            }))
    })
    .unwrap();

    MakesHttpRequests::get(test.app(), "/root-report")
        .await
        .assert_ok()
        .assert_content("continued")
        .assert_reported::<std::io::Error>()
        .assert_not_reported::<MissingReport>();
}

#[tokio::test]
async fn root_report_throttles_and_finishes_during_the_application_lifecycle() {
    use openrust::{
        cache::rate_limiting::Limit,
        foundation::configuration::{ReportThrottle, Routing},
        support::facades::{Context, Route},
        testing::{MakesHttpRequests, TestApp},
    };
    use serde_json::json;

    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let test = TestApp::create(|builder| {
        builder.with_config(|_, _| Ok([
            ("app".into(), json!({"locale":"en","fallback_locale":"en","key":"a".repeat(32)})),
            ("cache".into(), json!({"default":"file","stores":{"file":{"driver":"file","path":"report-test-cache"}}})),
        ].into()))
        .with_exceptions(move |exceptions| {
            exceptions.throttle::<std::io::Error>(|_| Some(ReportThrottle::Limit(Limit::per_minute(1))));
            exceptions.report::<std::io::Error>(move |_| {
                assert_eq!(Context::get("trace").unwrap(), Some("initial".into()));
                observed.fetch_add(1, Ordering::SeqCst);
                ReportDecision::Continue
            });
        })
        .with_routing(Routing::default().web(|| {
            Route::get("/root-throttled", || {
                Context::add("trace", "initial".into()).unwrap();
                openrust::report(std::io::Error::other("first"));
                openrust::report(std::io::Error::other("second"));
                Context::add("trace", "after".into()).unwrap();
                "continued"
            })?;
            Ok(())
        }))
    }).unwrap();

    MakesHttpRequests::get(test.app(), "/root-throttled")
        .await
        .assert_ok()
        .assert_reported::<std::io::Error>();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn root_report_fake_matches_original_types_and_honors_registered_statuses() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().into())
        .with_exceptions(|exceptions| {
            exceptions.status::<MissingReport>(404);
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();

    App::set_facade_application(Some(&app), async {
        let fake = Exceptions::fake().unwrap();
        openrust::report(MissingReport);
        openrust::report(std::io::Error::other("captured native report"));
        fake.assert_reported_count(1);
        fake.assert_reported_where::<std::io::Error>(|error| {
            error.to_string() == "captured native report"
        });
        fake.assert_not_reported::<MissingReport>();
    })
    .await;
}

#[tokio::test]
async fn root_report_recovers_with_a_fake_in_throw_mode() {
    use openrust::{foundation::configuration::Routing, support::facades::Route, testing::TestApp};

    let mut test = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/recover-with-fake", || {
                openrust::report(std::io::Error::other("captured recovery"));
                "continued"
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let fake = test.fake_exceptions(&[]).await.unwrap();
    fake.throw_on_report();

    tokio::time::timeout(
        std::time::Duration::from_millis(500),
        test.get("/recover-with-fake"),
    )
    .await
    .expect("同步报告不能留下无法完成的收尾工作")
    .unwrap()
    .assert_ok()
    .assert_content("continued")
    .assert_reported::<std::io::Error>();
    fake.assert_reported_count(1);
}
