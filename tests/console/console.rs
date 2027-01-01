use std::{
    ffi::OsString,
    sync::atomic::{AtomicUsize, Ordering},
};

use clap::Arg;
use openrust::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::{console::Kernel as _, foundation::Application as _, http::Kernel as _},
    foundation::{Application, BootstrapError, configuration::Routing, console::Kernel, http},
    http::{Body, Request, StatusCode},
    routing::RoutingError,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan as ArtisanFacade, Route},
    },
    view::view,
};

struct Greet(CommandDefinition);

struct VerbosityProbe(CommandDefinition);

impl Command for VerbosityProbe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let leaf = input.matches().subcommand_matches("leaf").unwrap();
            let values: Vec<_> = leaf
                .get_many::<String>("values")
                .into_iter()
                .flatten()
                .collect();
            let level = input.io(output).verbosity();
            output.stdout.push_str(&format!("{level:?} {values:?}"));
            Ok(0)
        })
    }
}

#[tokio::test]
async fn non_interactive_production_commands_cancel_before_writing() {
    use openrust::support::facades::{App, Facade as _};
    use serde_json::json;
    let fixture = openrust::testing::TestApp::create(|builder| builder).unwrap();
    let root = fixture.root();
    let env = root.join(".env");
    let contents = "APP_ENV=production\nAPP_LOCALE=en\nAPP_KEY=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nDB_CONNECTION=sqlite\nDB_DATABASE=test.sqlite\n";
    std::fs::write(&env, contents).unwrap();
    let mut application = Application::configure_at(root.to_path_buf())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"env":"production","locale":"en","key":"a".repeat(32)}),
            )]
            .into())
        })
        .create();
    application.boot().await.unwrap();
    for (command, status) in [("migrate", 1), ("db:seed", 1), ("key:generate", 0)] {
        for args in [["-n", command], [command, "-n"]] {
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_main"))
                .arg("artisan")
                .args(args)
                .env("APP_BASE_PATH", root)
                .env("APP_ENV", "production")
                .env("APP_LOCALE", "en")
                .env("DB_CONNECTION", "sqlite")
                .env("DB_DATABASE", root.join("test.sqlite"))
                .env_remove("DATABASE_URL")
                .env_remove("APP_KEY")
                .env_remove("APP_CONFIG_CACHE")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(status), "{args:?}: {output:?}");
            let stream = if status == 0 {
                output.stderr
            } else {
                output.stdout
            };
            assert!(
                String::from_utf8_lossy(&stream).contains("Command cancelled."),
                "{args:?}"
            );
        }
        App::set_facade_application(Some(&application), async {
            let mut out = Output::default();
            let code =
                ArtisanFacade::call_named(command, &[("--no-interaction", json!(true))], &mut out)
                    .await
                    .unwrap();
            assert_eq!(code, status);
            let stream = if status == 0 { out.stderr } else { out.stdout };
            assert!(stream.contains("Command cancelled."), "{command}: {stream}");
        })
        .await;
        assert_eq!(std::fs::read_to_string(&env).unwrap(), contents);
        assert!(!root.join("test.sqlite").exists());
    }
}

#[test]
fn nested_commands_reject_reserved_global_options_and_duplicate_aliases() {
    for (long, short) in [("quiet", 'q'), ("verbose", 'v'), ("no-interaction", 'n')] {
        for arg in [
            Arg::new(long),
            Arg::new("value").long(long),
            Arg::new("value").short(short),
            Arg::new("value").long("custom").alias(long),
            Arg::new("value").short('x').short_alias(short),
        ] {
            let mut artisan = Artisan::new();
            let error = artisan
                .add_planned(
                    clap::Command::new("parent").subcommand(clap::Command::new("child").arg(arg)),
                )
                .unwrap_err();
            assert!(error.to_string().contains("child"));
            artisan.add_planned(clap::Command::new("parent")).unwrap();
        }
    }
    let mut artisan = Artisan::new();
    for alias in ["parent", "taken"] {
        let error = artisan
            .add_planned(
                clap::Command::new("parent")
                    .alias("taken")
                    .visible_alias(alias),
            )
            .unwrap_err();
        assert!(error.to_string().contains(alias));
    }
}

#[tokio::test]
async fn nested_verbosity_counts_each_level_and_stops_at_the_separator() {
    let app = Application::configure_at(std::env::current_dir().unwrap()).create();
    let mut kernel = Kernel::new(app, Artisan::new());
    let leaf = clap::Command::new("leaf").arg(Arg::new("values").num_args(0..));
    kernel
        .register_command(Box::new(VerbosityProbe(CommandDefinition::new(
            clap::Command::new("verbosity-probe").subcommand(leaf),
        ))))
        .unwrap();
    for (line, expected) in [
        ("-v verbosity-probe -v leaf -v", "Debug []"),
        ("-nv verbosity-probe leaf --verbose", "VeryVerbose []"),
        ("verbosity-probe leaf -- -v -q", "Normal [\"-v\", \"-q\"]"),
    ] {
        let args: Vec<_> = line.split_whitespace().map(OsString::from).collect();
        let mut output = Output::default();
        assert_eq!(
            kernel.handle(&args, &mut output).await,
            0,
            "{line} {}",
            output.stderr
        );
        assert_eq!(output.stdout, expected, "{line}");
    }
    for line in ["-q verbosity-probe leaf -v", "-v verbosity-probe leaf -q"] {
        let args: Vec<_> = line.split_whitespace().map(OsString::from).collect();
        let mut output = Output::default();
        assert_ne!(kernel.handle(&args, &mut output).await, 0, "{line}");
        assert!(output.stdout.is_empty());
        assert!(
            output.stderr.contains("--quiet") && output.stderr.contains("--verbose"),
            "{}",
            output.stderr
        );
    }
}

impl Command for Greet {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            assert!(app.is_booted());
            let name = input.matches().get_one::<String>("name").unwrap();
            output.stdout.push_str(&format!("Hello {name}\n"));
            Ok(7)
        })
    }
}

struct NestedArtisan(CommandDefinition);

impl Command for NestedArtisan {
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
            let arguments = ["two words 中文"].map(OsString::from);
            assert!(ArtisanFacade::call("say-hi", &[], output).await.is_err());
            assert!(
                ArtisanFacade::call("unknown-command", &[], output)
                    .await
                    .is_err()
            );
            assert_eq!(ArtisanFacade::call_silently("say-hi", &arguments).await?, 7);
            let mut help = Output::default();
            assert_eq!(
                ArtisanFacade::call("say-hi", &["--help".into()], &mut help).await?,
                0
            );
            assert!(help.stdout.contains("<name>"));
            assert_eq!(
                ArtisanFacade::call("say-hi", &["--quiet".into(), "--help".into()], output).await?,
                0
            );
            let mut output_json = Output::default();
            let help_arguments = ["inspire", "--format=json"].map(OsString::from);
            assert_eq!(
                ArtisanFacade::call("help", &help_arguments, &mut output_json).await?,
                0
            );
            let metadata: serde_json::Value = serde_json::from_str(&output_json.stdout).unwrap();
            assert_eq!(metadata["name"], "inspire");
            assert_eq!(metadata["implemented"], true);
            ArtisanFacade::call("say-hi", &arguments, output).await
        })
    }
}

struct QueuedArtisan(CommandDefinition);

impl Command for QueuedArtisan {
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
            use openrust::queue::{DispatchResult, QueueError};

            let arguments = ["a value 中文"].map(OsString::from);
            assert_eq!(
                ArtisanFacade::queue("say-hi", &arguments)
                    .on_connection("sync")
                    .on_queue("commands")
                    .dispatch()
                    .await
                    .unwrap(),
                DispatchResult::Completed
            );
            assert!(matches!(
                ArtisanFacade::queue("missing:command", &[])
                    .on_connection("sync")
                    .dispatch()
                    .await,
                Err(QueueError::Execution { .. })
            ));
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStringExt as _;
                let invalid = [OsString::from_vec(vec![0xff])];
                assert!(matches!(
                    ArtisanFacade::queue("say-hi", &invalid).dispatch().await,
                    Err(QueueError::InvalidPayload)
                ));
            }
            Ok(0)
        })
    }
}

#[tokio::test]
async fn artisan_facade_preserves_arguments_errors_exit_status_and_output() {
    assert!(
        ArtisanFacade::call_silently("list", &[])
            .await
            .unwrap_err()
            .to_string()
            .contains("No active Artisan application")
    );
    let app = app::configure()
        .with_artisan_commands(|commands| {
            commands.add_command(Box::new(Greet(CommandDefinition::new(
                clap::Command::new("greet")
                    .visible_alias("say-hi")
                    .arg(Arg::new("name").required(true)),
            ))))?;
            commands.add_command(Box::new(NestedArtisan(CommandDefinition::new(
                clap::Command::new("nested"),
            ))))?;
            commands.add_command(Box::new(QueuedArtisan(CommandDefinition::new(
                clap::Command::new("queued-probe"),
            ))))
        })
        .create();
    let mut kernel = Kernel::new(app, Artisan::new());
    let mut output = Output::default();
    assert_eq!(kernel.handle(&["nested".into()], &mut output).await, 7);
    assert_eq!(output.stdout, "Hello two words 中文\n");
    assert!(output.stderr.is_empty());

    let mut queued = Output::default();
    assert_eq!(
        kernel.handle(&["queued-probe".into()], &mut queued).await,
        0
    );
    assert!(queued.stdout.is_empty() && queued.stderr.is_empty());
}

static RELOAD_STEPS: AtomicUsize = AtomicUsize::new(0);

struct ReloadStep(CommandDefinition, usize, i32);

impl Command for ReloadStep {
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
            RELOAD_STEPS.fetch_or(self.1, Ordering::Relaxed);
            Ok(self.2)
        })
    }
}

struct ReloadProbeServiceProvider;

impl ServiceProvider for ReloadProbeServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> ConsoleFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.reloads(app, "probe:replaced", None);
            self.reloads(app, "probe:fail", Some("reload-probe"));
            self.reloads(app, "probe:next", Some("next"));
            self.optimizes(app, Some("probe:fail"), Some("probe:next"), None);
            Ok(())
        })
    }
}

#[tokio::test]
async fn artisan_uses_application_provider_tasks_and_continues_after_nonzero_status() {
    for (with_provider, command, except, expected) in [
        (true, "reload", "queue, schedule:interrupt", 3),
        (
            true,
            "reload",
            "queue, schedule, reload-probe, probe:next, next",
            0,
        ),
        (false, "reload", "queue, schedule", 0),
        (true, "optimize", "config, event:cache, routes, views", 1),
        (
            true,
            "optimize:clear",
            "config, cache, compiled, events, routes, view:clear",
            2,
        ),
        (
            true,
            "optimize",
            "config, events, routes, views, reload-probe",
            0,
        ),
    ] {
        RELOAD_STEPS.store(0, Ordering::Relaxed);
        let mut builder = Application::configure_at(std::env::current_dir().unwrap())
            .with_artisan_commands(|artisan| {
                for (name, step, status) in [("probe:fail", 1, 7), ("probe:next", 2, 0)] {
                    artisan.add_command(Box::new(ReloadStep(
                        CommandDefinition::new(clap::Command::new(name)),
                        step,
                        status,
                    )))?;
                }
                Ok(())
            });
        if with_provider {
            builder = builder.with_providers(vec![Box::new(ReloadProbeServiceProvider)]);
        }
        let app = builder.create();
        let status = app
            .handle_command(&[command, "-e", except].map(OsString::from))
            .await
            .unwrap();
        assert_eq!(status, 0);
        assert_eq!(RELOAD_STEPS.load(Ordering::Relaxed), expected);
    }
}

#[tokio::test]
async fn raw_help_includes_the_registered_commands_long_help() {
    let app = Application::configure_at(std::env::current_dir().unwrap()).create();
    let mut kernel = Kernel::new(app, Artisan::new());
    kernel
        .register_command(Box::new(Greet(CommandDefinition::new(
            clap::Command::new("greet")
                .visible_alias("say-hi")
                .about("Greet someone")
                .long_about("Greet someone and describe the full workflow.")
                .arg(
                    Arg::new("name")
                        .required(true)
                        .help("Name")
                        .long_help("Name as it should appear in the greeting."),
                ),
        ))))
        .unwrap();
    let mut direct = Output::default();
    assert_eq!(
        kernel
            .handle(&["say-hi", "--help"].map(OsString::from), &mut direct)
            .await,
        0
    );
    let mut raw = Output::default();
    assert_eq!(
        kernel
            .handle(&["help", "say-hi", "--raw"].map(OsString::from), &mut raw,)
            .await,
        0
    );
    assert_eq!(direct.stdout, raw.stdout);
    assert!(raw.stdout.contains("describe the full workflow"));
    assert!(raw.stdout.contains("as it should appear in the greeting"));
}

#[tokio::test]
async fn artisan_reports_dispatch_errors_and_keeps_console_rendering() {
    use openrust::foundation::configuration::ReportDecision;
    use std::sync::Arc;

    let reports = Arc::new(AtomicUsize::new(0));
    let observed = reports.clone();
    let application = Application::configure_at(std::env::current_dir().unwrap())
        .with_exceptions(move |exceptions| {
            exceptions.report::<ConsoleError>(move |error| {
                assert!(error.to_string().contains("not implemented yet"));
                observed.fetch_add(1, Ordering::Relaxed);
                ReportDecision::Stop
            });
            exceptions.render::<ConsoleError>(|_, _| panic!("HTTP renderer called by Artisan"));
            exceptions.respond(|_, _, _| panic!("HTTP responder called by Artisan"));
        })
        .create();
    let mut artisan = Artisan::new();
    artisan.add_planned(clap::Command::new("probe")).unwrap();
    let mut kernel = Kernel::new(application, artisan);
    let mut output = Output::default();
    assert_eq!(kernel.handle(&["probe".into()], &mut output).await, 1);
    assert_eq!(output.stderr, "Command 'probe' is not implemented yet.\n");
    assert_eq!(reports.load(Ordering::Relaxed), 1);

    let mut output = Output::default();
    assert_eq!(kernel.handle(&["--invalid".into()], &mut output).await, 2);
    assert!(output.stderr.contains("--invalid"));
    assert_eq!(reports.load(Ordering::Relaxed), 1);
}

#[test]
fn facades_keep_concurrent_applications_isolated() {
    use std::sync::Barrier;

    static WEB: Barrier = Barrier::new(2);

    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            check_facade_application(
                || {
                    WEB.wait();
                    Route::get("/first", || {
                        view("welcome", ())
                            .with("name", "first")
                            .with("version", "test")
                            .with("repository", Application::REPOSITORY)
                            .with("language", "en")
                    })?;
                    Ok(())
                },
                || {
                    ArtisanFacade::command("probe", |output| output.comment("first"))?
                        .purpose("First application")
                },
                "/first",
                "/second",
                "first",
                "First application",
            );
        });
        let second = scope.spawn(|| {
            check_facade_application(
                || {
                    WEB.wait();
                    Route::get("/second", || {
                        view("welcome", ())
                            .with("name", "second")
                            .with("version", "test")
                            .with("repository", Application::REPOSITORY)
                            .with("language", "en")
                    })?;
                    Ok(())
                },
                || {
                    ArtisanFacade::command("probe", |output| output.comment("second"))?
                        .purpose("Second application")
                },
                "/second",
                "/first",
                "second",
                "Second application",
            );
        });
        first.join().unwrap();
        second.join().unwrap();
    });
}

fn check_facade_application(
    web: fn() -> Result<(), RoutingError>,
    commands: fn() -> Result<(), ConsoleError>,
    own_route: &str,
    other_route: &str,
    message: &str,
    purpose: &str,
) {
    let base = std::env::current_dir().unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let app = Application::configure_at(base.clone())
                .with_config(|_, _| {
                    Ok([(
                        "app".into(),
                        serde_json::json!({"env":"testing","locale":"en"}),
                    )]
                    .into())
                })
                .with_route_files(Routing::default().web(web))
                .create();
            let mut http = http::Kernel::new(app);
            http.bootstrap().await.unwrap();
            for (path, status) in [
                (own_route, StatusCode::OK),
                (other_route, StatusCode::NOT_FOUND),
            ] {
                let (parts, body) = axum::http::Request::builder()
                    .uri(path)
                    .body(Body::empty())
                    .unwrap()
                    .into_parts();
                let mut request = Request::from_parts(parts, body);
                assert_eq!(http.handle(&mut request).await.status(), status);
            }
            assert!(matches!(
                Route::get("/outside", || view("welcome", ())),
                Err(RoutingError::NoRegistrationScope)
            ));

            let app = Application::configure_at(base)
                .with_route_files(Routing::default().commands(commands))
                .create();
            let mut console = Kernel::new(app, Artisan::new());
            let mut output = Output::default();
            assert_eq!(
                console
                    .handle(&[OsString::from("probe")], &mut output)
                    .await,
                0
            );
            assert_eq!(output.stdout, format!("{message}\n"));
            let mut help = Output::default();
            let args = ["help", "probe"].map(OsString::from);
            assert_eq!(console.handle(&args, &mut help).await, 0);
            assert!(help.stdout.contains(purpose));
            assert!(ArtisanFacade::command("outside", |_| {}).is_err());
        });
}

#[tokio::test]
async fn facade_registration_errors_reach_the_kernel() {
    let base = std::env::current_dir().unwrap();
    let app = Application::configure_at(base.clone())
        .with_route_files(Routing::default().web(|| {
            Route::get("/items/{id?}/{id?}", || view("welcome", ()))?;
            Ok(())
        }))
        .create();
    let mut http = http::Kernel::new(app);
    assert!(matches!(
        http.bootstrap().await,
        Err(BootstrapError::RoutingFailed { .. })
    ));
    assert!(matches!(
        Route::get("/outside", || view("welcome", ())),
        Err(RoutingError::NoRegistrationScope)
    ));

    let app = Application::configure_at(base)
        .with_artisan_commands(|artisan| {
            artisan.add_planned(clap::Command::new("existing").visible_alias("taken"))
        })
        .with_route_files(
            Routing::default()
                .commands(|| ArtisanFacade::command("taken", |_| {})?.purpose("Alias collision")),
        )
        .create();
    let mut console = Kernel::new(app, Artisan::new());
    let error = console.bootstrap().await.unwrap_err();
    assert!(matches!(
        error,
        BootstrapError::CommandRegistrationFailed { .. }
    ));
    assert!(error.to_string().contains("already in use"));
    assert!(ArtisanFacade::command("outside", |_| {}).is_err());
}

#[tokio::test]
async fn registered_command_uses_the_same_definition_in_cli_and_programmatic_calls() {
    static PHASE: AtomicUsize = AtomicUsize::new(0);
    let app = Application::configure_at(std::env::current_dir().unwrap())
        .with_middleware(|_, _| {
            // 控制台也在同步创建阶段定稿中间件配置。
            assert_eq!(PHASE.fetch_add(1, Ordering::Relaxed), 0);
        })
        .with_route_files(
            Routing::new(|_| {
                assert_eq!(PHASE.fetch_add(1, Ordering::Relaxed), 1);
                Ok(openrust::routing::Router::new())
            })
            .commands(|| {
                assert_eq!(PHASE.fetch_add(1, Ordering::Relaxed), 3);
                Ok(())
            }),
        )
        .with_artisan_commands(|_| {
            assert_eq!(PHASE.fetch_add(1, Ordering::Relaxed), 2);
            Ok(())
        })
        .create();
    let mut kernel = Kernel::new(app, Artisan::new());
    kernel
        .register_command(Box::new(Greet(CommandDefinition::new(
            clap::Command::new("greet")
                .visible_alias("say-hi")
                .arg(Arg::new("name").required(true)),
        ))))
        .unwrap();

    let args = ["say-hi", "Alice"].map(OsString::from);
    let mut output = Output::default();
    assert_eq!(kernel.handle(&args, &mut output).await, 7);
    assert_eq!(output.stdout, "Hello Alice\n");
    assert!(output.stderr.is_empty());

    let input = kernel
        .all()
        .into_iter()
        .find(|definition| definition.name() == "greet")
        .unwrap()
        .parse(&[OsString::from("Bob")])
        .unwrap();
    assert_eq!(kernel.call("say-hi", &input, None).await.unwrap(), 7);
    assert_eq!(kernel.output(), "Hello Bob\n");
    assert!(kernel.output().is_empty());

    let unrelated = CommandDefinition::new(clap::Command::new("greet"))
        .parse(&[])
        .unwrap();
    assert!(kernel.call("greet", &unrelated, None).await.is_err());
    assert_eq!(PHASE.load(Ordering::Relaxed), 4);
}

#[derive(clap::Parser)]
#[command(name = "inspire")]
struct OverrideQuote;

#[openrust::console::command]
impl OverrideQuote {
    async fn handle(self, console: &mut openrust::console::Console) {
        console.line("custom quote");
    }
}

#[tokio::test]
async fn command_and_schedule_callbacks_are_local_and_install_after_discovery() {
    use std::{cell::RefCell, rc::Rc};
    let order = Rc::new(RefCell::new(Vec::new()));
    let commands_order = Rc::clone(&order);
    let schedule_order = Rc::clone(&order);
    let mut application = openrust::testing::TestApp::create(|builder| {
        builder
            .with_commands(move |commands, _: &openrust::config::Config| {
                commands_order.borrow_mut().push("commands");
                commands.add::<OverrideQuote>();
            })
            .with_schedule(move |schedule, _: &openrust::config::Config| {
                schedule_order.borrow_mut().push("schedule");
                schedule.command("inspire").name("custom").daily();
            })
    })
    .unwrap();
    assert_eq!(*order.borrow(), ["commands", "schedule"]);
    fn send_sync<T: Send + Sync>(_: &T) {}
    send_sync(application.app());
    application
        .artisan(["inspire"])
        .await
        .assert_successful()
        .expects_output("custom quote");
    let output = application.artisan(["schedule:list", "--json"]).await;
    output.assert_successful();
    let tasks: Vec<serde_json::Value> = serde_json::from_str(&output.stdout).unwrap();
    assert_eq!(
        tasks
            .iter()
            .filter(|task| task["description"] == "custom")
            .count(),
        1
    );
    assert_eq!(*order.borrow(), ["commands", "schedule"]);
}

// 固定版骨架的函数命令示例，仅替换包名。
mod official {
    use openrust::console::{Console, command};
    use openrust::container::Inject;
    use openrust::foundation::Inspiring;

    /// Display an inspiring quote...
    #[command("inspire")]
    async fn inspire(console: &mut Console, inspiring: Inject<Inspiring>) {
        console.line(inspiring.quote());
    }
}

#[tokio::test]
async fn command_discovery_replaces_other_crates_once_and_preserves_explicit_overrides() {
    use openrust::{foundation::Inspiring, testing::TestApp};

    let extension = env!("CARGO_CRATE_NAME");
    for (first, second, expected) in [
        ("app", "app", "custom quote"),
        ("app", extension, "discovered quote"),
        (extension, extension, "custom quote"),
        (extension, "app", "discovered quote"),
    ] {
        let mut app = TestApp::create(|builder| {
            builder
                .with_commands(move |commands, _| {
                    commands
                        .discover(first)
                        .add::<OverrideQuote>()
                        .discover(second);
                })
                .with_services(|services| {
                    services.instance(Inspiring::new(["discovered quote".to_owned()]));
                })
        })
        .unwrap();
        app.artisan(["inspire"])
            .await
            .assert_successful()
            .expects_output(expected);
    }
}

#[tokio::test]
async fn official_inspire_uses_application_quotes() {
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .with_commands(|commands, _| {
                commands.discover(env!("CARGO_CRATE_NAME"));
            })
            .with_services(|services| {
                services.instance(openrust::foundation::Inspiring::new([
                    "fixed quote".to_owned()
                ]));
            })
    })
    .unwrap();
    app.artisan(["inspire"])
        .await
        .assert_successful()
        .expects_output("fixed quote");
}
