use openrust::contracts::console::Kernel as _;
use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
        events::{CommandFinished, CommandStarting},
    },
    contracts::events::{Dispatcher as _, Event, Listener},
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::Application,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Config},
    },
    testing::TestApp,
};
use std::sync::{Arc, Mutex};

struct Probe(CommandDefinition);

#[derive(clap::Parser)]
#[command(name = "probe:manual")]
struct Manual;

impl openrust::console::Command for Manual {
    async fn handle(self, console: &mut openrust::console::Console<'_>) -> openrust::Result<u8> {
        let definition = openrust::console::commands();
        assert_eq!(definition.get_bin_name(), Some("artisan"));
        console.line("manual");
        Ok(23)
    }
}

struct OtherApplication(Application);

#[derive(clap::Parser)]
#[command(name = "probe:outer")]
struct Outer {
    #[arg(long)]
    fail: bool,
}

#[openrust::console::command]
impl Outer {
    async fn handle(
        self,
        console: &mut openrust::console::Console,
        other: openrust::container::Inject<OtherApplication>,
    ) -> openrust::Result<u8> {
        use openrust::console::commands;
        if self.fail {
            return Err(std::io::Error::other("outer failure").into());
        }
        assert_eq!(commands().get_bin_name(), Some("artisan"));
        other
            .0
            .scope(async {
                let definition = commands();
                assert_eq!(definition.get_bin_name(), Some("app"));
                assert!(definition.find_subcommand("probe:manual").is_none());
            })
            .await;
        assert_eq!(commands().get_bin_name(), Some("artisan"));
        let status = console.call("probe:manual", &[]).await?;
        assert_eq!(commands().get_bin_name(), Some("artisan"));
        Ok(status.try_into()?)
    }
}

#[tokio::test]
async fn command_snapshots_follow_the_active_application_and_restore_after_nested_calls() {
    use openrust::console::commands;
    let directory = tempfile::tempdir().unwrap();
    let mut other = Application::configure_at(directory.path().to_path_buf()).create();
    other.boot().await.unwrap();
    let mut app = TestApp::create(move |builder| {
        builder
            .with_services(move |services| {
                services.instance(OtherApplication(other));
            })
            .with_commands(|commands, config| {
                assert_eq!(config.get("app.locale").unwrap(), "en");
                commands.add::<Manual>().add::<Outer>();
            })
            .with_artisan_commands(self::commands)
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let copy = commands()
                .name("changed")
                .subcommand(clap::Command::new("local"));
            assert!(copy.find_subcommand("local").is_some());
            let actual = commands();
            assert_eq!(actual.get_bin_name(), Some("app"));
            assert!(actual.find_subcommand("local").is_none());
            assert!(actual.find_subcommand("probe:outer").is_some());
            assert!(actual.find_subcommand("observe:probe").is_none());
        })
        .await;
    let result = app.artisan(["probe:outer"]).await;
    result.assert_exit_code(23).expects_output("manual");
    let failure = app.artisan(["probe:outer", "--fail"]).await;
    failure.assert_exit_code(1);
    assert!(
        failure.stderr.contains("outer failure"),
        "{}",
        failure.stderr
    );
    app.app()
        .scope(async {
            let actual = commands();
            assert_eq!(actual.get_bin_name(), Some("app"));
            assert!(actual.find_subcommand("observe:probe").is_some());
        })
        .await;
}

#[tokio::test]
async fn single_command_tool_reports_its_own_executable() {
    let directory = tempfile::tempdir().unwrap();
    let app = Application::configure_at(directory.path().to_path_buf())
        .with_commands_config(|artisan, _| {
            artisan.command("probe:binary", |out| {
                let definition = openrust::console::commands();
                out.stdout.push_str(definition.get_bin_name().unwrap());
            })?;
            Ok(())
        })
        .create();
    let artisan = openrust::console::Application::for_executable("report-tool");
    let mut kernel = openrust::foundation::console::Kernel::new(app, artisan);
    let mut output = Output::default();
    assert_eq!(
        kernel.handle(&["probe:binary".into()], &mut output).await,
        0
    );
    assert_eq!(output.stdout, "report-tool");
}

impl Command for Probe {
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
            let value = input.matches().get_one::<String>("value").unwrap();
            output.stdout.push_str(value);
            if value == "throw" {
                return Err(ConsoleError::new("probe failure"));
            }
            Ok(if value == "nonzero" { 7 } else { 0 })
        })
    }
}
fn commands(artisan: &mut openrust::console::Application) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(Probe(CommandDefinition::new(
        clap::Command::new("observe:probe").arg(clap::Arg::new("value").required(true)),
    ))))
}
struct Recorder(Arc<Mutex<Vec<String>>>);
impl Listener for Recorder {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<CommandStarting>() {
                self.0.lock().unwrap().push(format!(
                    "start:{}:{}",
                    event.command,
                    event.input.get_one::<String>("value").unwrap()
                ));
            }
            if let Some(event) = event.downcast_ref::<CommandFinished>() {
                assert!(event.duration.as_secs() < 10);
                self.0.lock().unwrap().push(format!(
                    "finish:{}:{}:{}",
                    event.command, event.exit_code, event.output
                ));
            }
            Ok(None)
        })
    }
}
#[tokio::test]
async fn native_command_events_keep_input_output_exit_code_and_exception_boundaries() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().into())
        .with_artisan_commands(commands)
        .create();
    app.boot().await.unwrap();
    let dispatcher = app.make::<openrust::events::Dispatcher>().await.unwrap();
    let trace = Arc::new(Mutex::new(Vec::new()));
    for name in [CommandStarting::NAME, CommandFinished::NAME] {
        dispatcher
            .listen(name, Arc::new(Recorder(trace.clone())), Delivery::Sync)
            .unwrap();
    }
    let mut kernel =
        openrust::foundation::console::Kernel::new(app, openrust::console::Application::new());
    let mut output = Output::default();
    for (value, code) in [("success", 0), ("nonzero", 7), ("throw", 1)] {
        assert_eq!(
            kernel
                .handle(&["observe:probe".into(), value.into()], &mut output)
                .await,
            code
        );
    }
    assert_eq!(
        *trace.lock().unwrap(),
        [
            "start:observe:probe:success",
            "finish:observe:probe:0:success",
            "start:observe:probe:nonzero",
            "finish:observe:probe:7:nonzero",
            "start:observe:probe:throw",
            "finish:observe:probe:1:throw"
        ]
    );
}

struct CommandPackage;

impl ServiceProvider for CommandPackage {
    fn register<'a>(&'a mut self, app: &'a Application) -> ConsoleFuture<'a, ProviderResult> {
        Box::pin(async move {
            Config::set("probe.channel", serde_json::json!("provider"))?;
            self.commands(app, || {
                Artisan::command("probe:channel", |output| output.stdout.push_str("package"))?;
                Ok(())
            });
            Ok(())
        })
    }
}

#[tokio::test]
async fn configured_commands_read_provider_config_and_replace_package_commands() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(CommandPackage)])
            .with_commands_config(|artisan, config| {
                let channel = config.get("probe.channel").unwrap();
                let channel = channel.as_str().unwrap().to_owned();
                artisan.command("probe:channel", move |output| {
                    output.stdout.push_str(&channel)
                })?;
                Ok(())
            })
    })
    .unwrap();
    let command = app.artisan(["probe:channel"]).await;
    command.assert_successful();
    assert_eq!(command.stdout, "provider");
}

#[tokio::test]
async fn duplicate_discovered_names_report_both_functions_during_boot() {
    use openrust::console::{Console, command};
    use openrust::contracts::http::Kernel as _;

    #[command("probe:collision")]
    async fn first_owner(console: &mut Console) {
        console.line("first");
    }

    #[command("probe:collision")]
    async fn second_owner(console: &mut Console) {
        console.line("second");
    }

    for http in [false, true] {
        let mut app = TestApp::create(|builder| {
            builder.with_commands(|commands, _| {
                commands.discover(env!("CARGO_CRATE_NAME"));
            })
        })
        .unwrap();
        let error = if http {
            app.http_kernel().bootstrap().await.unwrap_err()
        } else {
            app.boot().await.unwrap_err()
        };
        let openrust::foundation::BootstrapError::CommandRegistrationFailed { source } = error
        else {
            panic!("未在命令注册阶段拒绝重名命令");
        };
        let message = source.to_string();
        for name in ["probe:collision", "first_owner", "second_owner"] {
            assert!(message.contains(name), "{message}");
        }
    }
}

#[tokio::test]
async fn kernel_caches_invalid_clap_definitions_without_running_partial_commands() {
    use openrust::foundation::console::Kernel;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().to_path_buf())
        .with_commands_config(move |artisan, _| {
            observed.fetch_add(1, Ordering::SeqCst);
            artisan.command("probe:partial", |_| panic!("不应执行注册未完成的命令"))?;
            artisan.add_planned(
                clap::Command::new("probe:invalid")
                    .arg(clap::Arg::new("left").long("same"))
                    .arg(clap::Arg::new("right").long("same")),
            )
        })
        .create();
    let mut kernel = Kernel::new(app, openrust::console::Application::new());
    for name in ["probe:partial", "probe:invalid"] {
        let mut output = Output::default();
        assert_eq!(kernel.handle(&[name.into()], &mut output).await, 1);
        assert!(output.stderr.contains("probe:invalid"), "{}", output.stderr);
        assert!(output.stderr.contains("same"), "{}", output.stderr);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn configured_command_registration_errors_reach_artisan() {
    let mut app = TestApp::create(|builder| {
        builder.with_commands_config(|_, _| Err(ConsoleError::new("registration rejected")))
    })
    .unwrap();
    for _ in 0..2 {
        let command = app.artisan(["list"]).await;
        command.assert_exit_code(1);
        assert!(
            command.stderr.contains("registration rejected"),
            "{}",
            command.stderr
        );
    }
}
