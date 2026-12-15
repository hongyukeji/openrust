use std::{
    ffi::OsString,
    fs,
    io::{self, Read as _, Write as _},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    cache::rate_limiting::Limit,
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::{debug::SharedException, http::Kernel as _},
    foundation::{
        Application,
        configuration::{ReportDecision, ReportThrottle, Routing},
        http::Kernel,
    },
    http::{HttpError, HttpFuture, Request, Response},
    log::{Level, LogContext},
    routing::{Router, RoutingError},
    support::facades::Context,
};
use serde_json::json;

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "openrust-exceptions-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn log(&self) -> String {
        fs::read_to_string(self.0.join("storage/logs/app.log")).unwrap()
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct Failure(&'static str);
impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}
impl std::error::Error for Failure {}

fn fail(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let kind = request.route("kind").unwrap();
        Context::add("trace", json!(kind)).unwrap();
        Context::add_hidden("token", json!("hidden-exception-token")).unwrap();
        let source: Box<dyn std::error::Error + Send + Sync> = if kind == "shared" {
            Box::new(
                request
                    .parts()
                    .extensions
                    .get::<SharedException>()
                    .unwrap()
                    .clone(),
            )
        } else {
            Box::new(Failure(match kind {
                "stop" => "stop",
                "ignored" => "ignored",
                "conditional" => "conditional",
                _ => "private-error-detail",
            }))
        };
        if kind == "ignored" {
            return Err(HttpError::Internal {
                source: Box::new(io::Error::other(source)),
            });
        }
        Err(HttpError::Internal { source })
    })
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.get("/failure/{kind}", fail)?;
    Ok(router)
}

#[derive(Clone)]
struct ServerState(Arc<Kernel>, SharedException);

async fn transport(
    State(state): State<ServerState>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (mut parts, body) = incoming.into_parts();
    parts.extensions.insert(state.1.clone());
    let mut request = Request::from_parts(parts, body);
    let (parts, body) = state.0.handle(&mut request).await.into_parts();
    axum::response::Response::from_parts(parts, body)
}

async fn send(address: SocketAddr, path: &'static str, status: u16) {
    tokio::task::spawn_blocking(move || {
        let timeout = Duration::from_secs(5);
        let mut stream = std::net::TcpStream::connect_timeout(&address, timeout).unwrap();
        stream.set_read_timeout(Some(timeout)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(headers.starts_with(&format!("HTTP/1.1 {status} ")), "{response}");
        let response: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(response["message"], if status == 500 { "Server Error" } else { "Not Found" });
        assert!(!body.contains("private-error-detail"));
    }).await.unwrap();
}

#[tokio::test]
async fn http_reports_default_logs_with_context_and_deduplicates_only_shared_instances() {
    let root = Root::new();
    let callbacks = Arc::new(AtomicUsize::new(0));
    let observed = callbacks.clone();
    let application = Application::configure(root.0.clone())
        .with_config(|_, _| Ok(http_config()))
        .with_routing(Routing::new(routes))
        .with_exceptions(move |exceptions| {
            exceptions
                .dont_report_duplicates()
                .dont_report::<io::Error>()
                .dont_report_when(|error| {
                    error
                        .downcast_ref::<Failure>()
                        .is_some_and(|cause| cause.0 == "conditional")
                })
                .level::<Failure>(Level::Critical)
                .level::<HttpError>(Level::Notice)
                .level::<Failure>(Level::Warning)
                .context(|_| LogContext::from_iter([("application".into(), json!("probe"))]))
                .report::<Failure>(move |failure| {
                    if failure.0 == "stop" {
                        ReportDecision::Stop
                    } else {
                        observed.fetch_add(1, Ordering::Relaxed);
                        ReportDecision::Continue
                    }
                })
                .report::<HttpError>(|error| {
                    assert!(std::error::Error::source(error).is_some());
                    ReportDecision::Continue
                });
        })
        .create()
        .unwrap();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = ServerState(
        Arc::new(kernel),
        SharedException::new(Failure("private-error-detail")),
    );
    let service = transport.with_state(state).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    tokio::join!(
        send(address, "/failure/shared", 500),
        send(address, "/failure/shared", 500),
        send(address, "/failure/default", 500),
    );
    for path in [
        "/failure/default",
        "/failure/stop",
        "/failure/ignored",
        "/failure/conditional",
    ] {
        send(address, path, 500).await;
    }
    send(address, "/missing", 404).await;
    assert_eq!(callbacks.load(Ordering::Relaxed), 3);
    let log = root.log();
    assert_eq!(log.lines().count(), 3);
    assert_eq!(
        log.matches(
            r#"production.WARNING: 500 Internal Server Error {"application":"probe","status":500}"#
        )
        .count(),
        3
    );
    assert_eq!(log.matches(r#""trace":"shared""#).count(), 1);
    assert_eq!(log.matches(r#""trace":"default""#).count(), 2);
    assert!(!log.contains("private-error-detail"));
    assert!(!log.contains("hidden-exception-token"));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn ignored_shared_error_can_report_later_and_deduplication_is_application_local() {
    let root = Root::new();
    let other = Root::new();
    let ignore = Arc::new(AtomicBool::new(true));
    let observed = ignore.clone();
    let mut app = Application::configure(root.0.clone())
        .with_exceptions(move |exceptions| {
            exceptions
                .dont_report_duplicates()
                .dont_report_when(move |_| observed.load(Ordering::Relaxed))
                .stop_ignoring::<HttpError>();
        })
        .create()
        .unwrap();
    let mut second = Application::configure(other.0.clone())
        .with_exceptions(|exceptions| {
            exceptions.dont_report_duplicates();
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    second.boot().await.unwrap();
    let error = SharedException::new(Failure("shared explicit report"));
    app.report(&error).await.unwrap();
    assert!(!root.0.join("storage/logs/app.log").exists());
    ignore.store(false, Ordering::Relaxed);
    app.report(&error).await.unwrap();
    app.report(&error.clone()).await.unwrap();
    second.report(&error).await.unwrap();
    app.report(&HttpError::NotFound).await.unwrap();
    second.report(&HttpError::NotFound).await.unwrap();
    let concurrent = SharedException::new(Failure("one concurrent report"));
    let (first, second, third, fourth) = tokio::join!(
        app.report(&concurrent),
        app.report(&concurrent),
        app.report(&concurrent),
        app.report(&concurrent),
    );
    for result in [first, second, third, fourth] {
        result.unwrap();
    }
    assert_eq!(root.log().matches("one concurrent report").count(), 1);
    assert_eq!(root.log().matches("shared explicit report").count(), 1);
    assert_eq!(other.log().matches("shared explicit report").count(), 1);
    assert!(root.log().contains(r#"404 Not Found {"status":404}"#));
    assert!(!other.log().contains("404 Not Found"));
}

struct FailingCommand(CommandDefinition);
impl Command for FailingCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        _: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            Context::add("entry", json!("artisan")).unwrap();
            Context::add_hidden("token", json!("hidden-command-token")).unwrap();
            Err(ConsoleError::new("artisanal failure"))
        })
    }
}

fn commands(artisan: &mut openrust::console::Application) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(FailingCommand(CommandDefinition::new(
        clap::Command::new("report:probe"),
    ))))
}

async fn run_artisan(root: &Path, limited: bool) -> i32 {
    Application::configure(root.to_path_buf())
        .with_artisan_commands(commands)
        .with_config(|_, _| Ok(array_cache()))
        .with_exceptions(move |exceptions| {
            if limited {
                exceptions.throttle::<ConsoleError>(|_| {
                    Some(ReportThrottle::Limit(Limit::per_minute(0)))
                });
            }
        })
        .create()
        .unwrap()
        .handle_command(&[OsString::from("report:probe")])
        .await
        .unwrap()
}

#[tokio::test]
async fn artisan_failure_logs_and_keeps_exit_code_and_stderr() {
    const CHILD: &str = "TEST_EXCEPTION_REPORTING_ROOT";
    if let Some(root) = std::env::var_os(CHILD) {
        let limited = std::env::var_os("TEST_LIMIT_ARTISAN_REPORT").is_some();
        std::process::exit(run_artisan(Path::new(&root), limited).await);
    }
    let root = Root::new();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "artisan_failure_logs_and_keeps_exit_code_and_stderr",
            "--nocapture",
        ])
        .env(CHILD, &root.0)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "artisanal failure\n"
    );
    let log = root.log();
    assert!(log.contains(r#"production.ERROR: artisanal failure {} {"entry":"artisan"}"#));
    assert!(!log.contains("hidden-command-token"));
    let limited = Root::new();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "artisan_failure_logs_and_keeps_exit_code_and_stderr",
            "--nocapture",
        ])
        .env(CHILD, &limited.0)
        .env("TEST_LIMIT_ARTISAN_REPORT", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, b"artisanal failure\n");
    assert!(!limited.0.join("storage/logs/app.log").exists());
}

#[tokio::test]
async fn sampling_changes_log_count_and_preserves_actual_http_error_responses() {
    use openrust::support::Lottery;

    assert!(Lottery::odds(1, 0).is_err());
    assert!(Lottery::odds(2, 1).unwrap().choose());
    let losing = Lottery::odds(0, 1).unwrap();
    let winning = Lottery::odds(1, 1).unwrap();

    let root = Root::new();
    let callbacks = Arc::new(AtomicUsize::new(0));
    let observed = callbacks.clone();
    let application = Application::configure(root.0.clone())
        .with_config(|_, _| Ok(http_config()))
        .with_routing(Routing::new(routes))
        .with_exceptions(move |exceptions| {
            exceptions.throttle::<Failure>(move |failure| {
                let lottery = if failure.0 == "conditional" {
                    winning
                } else {
                    losing
                };
                Some(ReportThrottle::Lottery(lottery))
            });
            exceptions.report::<Failure>(move |_| {
                observed.fetch_add(1, Ordering::Relaxed);
                ReportDecision::Continue
            });
        })
        .create()
        .unwrap();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = ServerState(Arc::new(kernel), SharedException::new(Failure("shared")));
    let service = transport.with_state(state).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    tokio::join!(
        send(address, "/failure/default", 500),
        send(address, "/failure/conditional", 500),
        send(address, "/failure/default", 500),
    );
    assert_eq!(callbacks.load(Ordering::Relaxed), 1);
    assert_eq!(root.log().lines().count(), 1);
    assert!(root.log().contains("conditional"));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

fn http_config() -> std::collections::BTreeMap<String, serde_json::Value> {
    [("app".into(), json!({"locale":"en", "fallback_locale":"en"}))].into()
}

fn array_cache() -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut config = http_config();
    config.insert(
        "cache".into(),
        json!({"default": "array", "stores": {"array": {"driver": "array"}}}),
    );
    config
}

#[tokio::test]
async fn concurrent_http_reports_use_an_atomic_budget_and_resume_after_decay() {
    let root = Root::new();
    let callbacks = Arc::new(AtomicUsize::new(0));
    let observed = callbacks.clone();
    let application = Application::configure(root.0.clone())
        .with_config(|_, _| Ok(array_cache()))
        .with_routing(Routing::new(routes))
        .with_exceptions(move |exceptions| {
            exceptions.throttle::<Failure>(|failure| {
                let limit = if failure.0 == "conditional" {
                    Limit::per_minute(1).by("conditional")
                } else {
                    Limit::per_second(2)
                };
                Some(ReportThrottle::Limit(limit))
            });
            exceptions.report::<Failure>(move |_| {
                observed.fetch_add(1, Ordering::Relaxed);
                ReportDecision::Continue
            });
        })
        .create()
        .unwrap();
    let mut kernel = Kernel::new(application);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let state = ServerState(Arc::new(kernel), SharedException::new(Failure("shared")));
    let service = transport.with_state(state).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    tokio::join!(
        send(address, "/failure/default", 500),
        send(address, "/failure/default", 500),
        send(address, "/failure/default", 500),
        send(address, "/failure/conditional", 500),
        send(address, "/failure/conditional", 500),
    );
    assert_eq!(callbacks.load(Ordering::Relaxed), 3);
    let log = root.log();
    assert_eq!(log.lines().count(), 3);
    assert_eq!(log.matches(r#""trace":"default""#).count(), 2);
    assert_eq!(log.matches(r#""trace":"conditional""#).count(), 1);

    tokio::time::sleep(Duration::from_millis(1100)).await;
    send(address, "/failure/default", 500).await;
    send(address, "/failure/conditional", 500).await;
    assert_eq!(callbacks.load(Ordering::Relaxed), 4);
    assert_eq!(root.log().lines().count(), 4);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn unavailable_throttle_store_does_not_suppress_explicit_reports() {
    let root = Root::new();
    let mut app = Application::configure(root.0.clone())
        .with_config(|_, _| {
            let mut config = array_cache();
            config.get_mut("cache").unwrap()["limiter"] = json!("missing");
            Ok(config)
        })
        .with_exceptions(|exceptions| {
            exceptions.throttle::<Failure>(|_| Some(ReportThrottle::Limit(Limit::per_minute(0))));
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.report(&Failure("report despite unavailable throttle"))
        .await
        .unwrap();
    assert!(root.log().contains("report despite unavailable throttle"));
}

#[tokio::test]
async fn explicit_keys_share_a_budget_across_error_types_within_each_application() {
    async fn application(root: &Root) -> Application {
        let mut app = Application::configure(root.0.clone())
            .with_config(|_, _| Ok(array_cache()))
            .with_exceptions(|exceptions| {
                exceptions.throttle::<Failure>(|_| {
                    Some(ReportThrottle::Limit(Limit::per_minute(1).by("shared")))
                });
                exceptions.throttle::<io::Error>(|_| {
                    Some(ReportThrottle::Limit(Limit::per_minute(1).by("shared")))
                });
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        app
    }

    let root = Root::new();
    let other = Root::new();
    let app = application(&root).await;
    let second = application(&other).await;
    app.report(&Failure("first application report"))
        .await
        .unwrap();
    app.report(&io::Error::other("shared budget exhausted"))
        .await
        .unwrap();
    second
        .report(&io::Error::other("second application report"))
        .await
        .unwrap();
    let log = root.log();
    assert!(log.contains("first application report"));
    assert!(!log.contains("shared budget exhausted"));
    assert!(other.log().contains("second application report"));
}
