//! Artisan lifecycle for a bootstrapped application.

mod about_command;
mod channel_list_command;
pub(crate) mod command_types;
pub(super) mod config_cache_command;
mod configuration_command;
mod console_make_command;
mod controller_make_command;
pub(super) mod dev_command;
mod dev_list_command;
mod dev_terminal;
mod docs_command;
mod environment_command;
mod environment_encryption_command;
mod event_cache_command;
mod event_clear_command;
mod event_list_command;
mod event_make_command;
mod extension_command;
mod init_command;
mod install_routes_command;
pub mod installation;
mod job_make_command;
mod key_generate_command;
mod lang_publish_command;
mod mail_make_command;
mod maintenance_command;
mod message_make_command;
mod middleware_make_command;
mod model_fields_command;
mod model_make_command;
mod model_show_command;
mod notification_make_command;
mod observer_make_command;
mod package_manifest_command;
mod policy_make_command;
mod provider_make_command;
mod queued_command;
mod request_make_command;
mod resource_make_command;
mod rule_make_command;
pub(super) mod serve_command;
mod session_gc_command;
#[doc(hidden)]
pub mod source_edit;
mod storage_link_command;
mod storage_unlink_command;
mod stub_publish_command;
mod test_command;
mod test_make_command;
mod type_make_command;
mod vendor_publish_command;
mod view_component_make_command;
pub use install_routes_command::ApiInstallCommand;
pub use queued_command::PendingQueuedCommand;
pub(crate) use queued_command::QueuedCommand;
pub use vendor_publish_command::VendorPublishCommand;

use std::{
    ffi::OsString,
    future::Future,
    sync::{Arc, Weak},
};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output, command_arguments::CommandArguments, scheduling,
    },
    contracts::{console, container::Container as _},
    support::facades,
};

use super::{
    Application, BootstrapError, Runner, RunnerContext, RuntimeResult,
    application::ApplicationState, environment_detector, runner::ServiceExit,
};
use tokio::sync::OnceCell;

type DispatchCommand = for<'a> fn(
    Application,
    CommandTarget<'a>,
    CommandArguments<'a>,
    &'a mut Output,
    crate::console::CommandExecution,
) -> ConsoleFuture<'a, Result<i32, ConsoleError>>;

struct ConsoleApplication {
    application: Weak<ApplicationState>,
    commands: OnceCell<RegisteredCommands>,
    dispatch: DispatchCommand,
}
struct RegisteredCommands {
    artisan: Artisan,
    has_scheduled_tasks: bool,
}

pub(super) fn bind_application(application: &Arc<ApplicationState>) {
    installation::bind(application);
    application
        .container
        .instance(Arc::new(ConsoleApplication {
            application: Arc::downgrade(application),
            commands: OnceCell::new(),
            // Evcxr 可在多次求值间加载不同动态库。命令与注册作用域应在创建应用的库内运行。
            dispatch: |application, command, arguments, output, execution| {
                Box::pin(dispatch_in_application(
                    application,
                    command,
                    arguments,
                    output,
                    execution,
                ))
            },
        }))
        .expect("Artisan application is initially unbound");
}

pub(crate) enum CommandTarget<'a> {
    Name(&'a str),
    ExactName(&'a str),
    Type(std::any::TypeId, &'static str),
}

tokio::task_local! {
    static CUSTOM_ARTISAN: (Arc<crate::container::Container>, Arc<Artisan>);
}

fn custom_artisan(application: &Application) -> Option<Arc<Artisan>> {
    let container = application.container_handle();
    CUSTOM_ARTISAN
        .try_with(|(app, artisan)| Arc::ptr_eq(app, &container).then(|| artisan.clone()))
        .ok()
        .flatten()
}

async fn with_custom_artisan<T>(
    use_default: bool,
    application: &Application,
    artisan: &Artisan,
    invocation: impl Future<Output = T>,
) -> T {
    if use_default {
        invocation.await
    } else {
        CUSTOM_ARTISAN
            .scope(
                (application.container_handle(), Arc::new(artisan.clone())),
                invocation,
            )
            .await
    }
}

pub(crate) async fn call_with_output(
    command: CommandTarget<'_>,
    arguments: crate::console::command_arguments::CommandArguments<'_>,
    mut output: crate::console::OutputReference<'_>,
    execution: crate::console::CommandExecution,
) -> Result<i32, ConsoleError> {
    if let Some(original) = output.command_output() {
        return Box::pin(call_in_application(command, arguments, original, execution)).await;
    }
    let mut buffer = output.command_buffer();
    let result = Box::pin(call_in_application(
        command,
        arguments,
        &mut buffer,
        execution,
    ))
    .await;
    let replay = output.replay_command_buffer(buffer);
    result.and_then(|code| replay.map(|()| code))
}

fn register_builtins(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.register_planned_commands()?;
    artisan.register_completion()?;
    artisan.register_task_commands()?;
    environment_command::register(artisan)?;
    about_command::register(artisan)?;
    docs_command::register(artisan)?;
    config_cache_command::register(artisan)?;
    configuration_command::register(artisan)?;
    environment_encryption_command::register(artisan)?;
    event_cache_command::register(artisan)?;
    event_clear_command::register(artisan)?;
    event_list_command::register(artisan)?;
    event_make_command::register(artisan)?;
    job_make_command::register(artisan)?;
    channel_list_command::register(artisan)?;
    install_routes_command::register(artisan)?;
    init_command::register(artisan)?;
    extension_command::register(artisan)?;
    console_make_command::register(artisan)?;
    controller_make_command::register(artisan)?;
    test_make_command::register(artisan)?;
    type_make_command::register(artisan)?;
    test_command::register(artisan)?;
    stub_publish_command::register(artisan)?;
    model_make_command::register(artisan)?;
    model_fields_command::register(artisan)?;
    model_show_command::register(artisan)?;
    observer_make_command::register(artisan)?;
    policy_make_command::register(artisan)?;
    provider_make_command::register(artisan)?;
    resource_make_command::register(artisan)?;
    request_make_command::register(artisan)?;
    middleware_make_command::register(artisan)?;
    session_gc_command::register(artisan)?;
    rule_make_command::register(artisan)?;
    key_generate_command::register(artisan)?;
    lang_publish_command::register(artisan)?;
    mail_make_command::register(artisan)?;
    notification_make_command::register(artisan)?;
    maintenance_command::register(artisan)?;
    serve_command::register(artisan)?;
    dev_command::register(artisan)?;
    dev_list_command::register(artisan)?;
    crate::auth::console::register(artisan)?;
    #[cfg(feature = "sanctum")]
    crate::sanctum::prune_expired::register(artisan)?;
    vendor_publish_command::register(artisan)?;
    package_manifest_command::register(artisan)?;
    crate::cache::console::register(artisan)?;
    crate::queue::console::register(artisan)?;
    crate::workflow::commands::register(artisan)?;
    crate::search::commands::register(artisan)?;
    crate::notifications::console::register(artisan)?;
    crate::concurrency::register(artisan)?;
    crate::view::console::register(artisan)?;
    view_component_make_command::register(artisan)?;
    crate::routing::console::route_list_command::register(artisan)?;
    crate::routing::console::route_cache_command::register(artisan)?;
    storage_link_command::register(artisan)?;
    storage_unlink_command::register(artisan)?;
    crate::database::console::factories::register(artisan)?;
    crate::database::console::migrations::register(artisan)?;
    crate::database::console::inspect::register(artisan)?;
    crate::database::console::client_command::register(artisan)?;
    crate::database::console::monitor_command::register(artisan)?;
    crate::database::console::prune_command::register(artisan)?;
    crate::database::console::seeds::register(artisan)?;
    Ok(())
}

pub(crate) fn command_definition() -> Result<clap::Command, ConsoleError> {
    let (console, app) = current_console()?;
    let binary = crate::console::command_binary(&app);
    if let Some(artisan) = custom_artisan(&app) {
        return Ok(artisan.syntax(app.version()).bin_name(binary));
    }
    if let Some(registered) = console.commands.get() {
        return Ok(registered.artisan.syntax(app.version()).bin_name(binary));
    }
    // HTTP 作用域只装配静态定义，避免触发 ArtisanStarting 或加载延迟服务。
    let mut artisan = Artisan::new();
    register_builtins(&mut artisan)?;
    app.shared.static_commands.install(&mut artisan)?;
    Ok(artisan.syntax(app.version()).bin_name(binary))
}

#[doc(hidden)]
pub fn __command_application() -> Result<Application, ConsoleError> {
    current_console().map(|(_, application)| application)
}

fn current_console() -> Result<(Arc<ConsoleApplication>, Application), ConsoleError> {
    let console = facades::current_container()
        .and_then(|container| container.make::<ConsoleApplication>().ok())
        .ok_or_else(|| ConsoleError::new("No active Artisan application."))?;
    let shared = console
        .application
        .upgrade()
        .ok_or_else(|| ConsoleError::new("No active Artisan application."))?;
    Ok((console, Application { shared }))
}

pub(crate) async fn queued_named_tokens(
    command: &str,
    arguments: &[(&str, serde_json::Value)],
) -> Result<Vec<OsString>, ConsoleError> {
    let (_, application) = current_console()?;
    let mut kernel = Kernel::for_artisan(application);
    facades::scope(
        kernel.application.container_handle(),
        Box::pin(async {
            kernel
                .bootstrap_with_environment(None)
                .await
                .map_err(ConsoleError::from_source)?;
            kernel
                .artisan
                .tokens_for_named_arguments(&kernel.application, command, arguments)
        }),
    )
    .await
}

pub(crate) async fn call_in_application(
    command: CommandTarget<'_>,
    arguments: CommandArguments<'_>,
    output: &mut Output,
    execution: crate::console::CommandExecution,
) -> Result<i32, ConsoleError> {
    let (console, application) = current_console()?;
    (console.dispatch)(application, command, arguments, output, execution).await
}

async fn dispatch_in_application(
    application: Application,
    command: CommandTarget<'_>,
    arguments: CommandArguments<'_>,
    output: &mut Output,
    execution: crate::console::CommandExecution,
) -> Result<i32, ConsoleError> {
    let mut kernel = Kernel::for_artisan(application);
    facades::scope(
        kernel.application.container_handle(),
        Box::pin(async {
            let custom = match execution {
                crate::console::CommandExecution::Child => custom_artisan(&kernel.application),
                crate::console::CommandExecution::Application => None,
            };
            if custom.is_none() {
                kernel
                    .bootstrap_with_environment(None)
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
            }
            let application = &kernel.application;
            let artisan = custom.as_deref().unwrap_or(&kernel.artisan);
            let command = match command {
                CommandTarget::Name(name) => name,
                CommandTarget::ExactName(name) if artisan.has_exact_name(name) => name,
                CommandTarget::ExactName(name) => {
                    return Err(ConsoleError::new(format!("未注册 Artisan 命令：{name}")));
                }
                CommandTarget::Type(id, type_name) => {
                    artisan.resolve_command_type(id, type_name)?
                }
            };
            within_console_lifecycle(
                application,
                Box::pin(artisan.call_arguments(
                    application,
                    command,
                    arguments,
                    output,
                    execution,
                )),
            )
            .await
        }),
    )
    .await
}

async fn within_console_lifecycle(
    application: &Application,
    invocation: impl Future<Output = Result<i32, ConsoleError>>,
) -> Result<i32, ConsoleError> {
    use crate::concurrency::DeferredCallbacks;

    if DeferredCallbacks::is_active() || crate::http::request_context::with_uri(|_| ()).is_some() {
        return invocation.await;
    }
    let deferred = DeferredCallbacks::default();
    let result = deferred.scope(invocation).await;
    deferred
        .invoke(
            application,
            result.as_ref().is_ok_and(|&status| status == 0),
        )
        .await;
    result
}

/// Boots the application and runs Artisan commands.
pub struct Kernel {
    application: Application,
    artisan: Artisan,
    captured: Output,
    register_planned: bool,
    command_registration: Option<Result<(), ConsoleError>>,
    has_scheduled_tasks: bool,
    deferred: crate::concurrency::DeferredCallbacks,
}

impl Kernel {
    pub fn new(application: Application, artisan: Artisan) -> Self {
        Self {
            application,
            artisan,
            captured: Output::default(),
            register_planned: false,
            command_registration: None,
            has_scheduled_tasks: false,
            deferred: Default::default(),
        }
    }

    /// 执行命令、终止内核，并写出尚未发送到终端的内容。
    pub async fn run_terminal(&mut self, arguments: &[OsString]) -> std::io::Result<i32> {
        use crate::contracts::console::Kernel as _;

        let mut output = Output::for_terminal();
        let status = crate::console::terminal_scope(self.handle(arguments, &mut output)).await;
        self.terminate(arguments, status).await;
        self.application.finish_runtime().await;
        output.finish_terminal(status)
    }

    pub(super) fn for_artisan(application: Application) -> Self {
        Self {
            register_planned: true,
            ..Self::new(application, Artisan::new())
        }
    }
    fn bootstrap_with_environment<'a>(
        &'a mut self,
        selected: Option<&'a str>,
    ) -> ConsoleFuture<'a, Result<(), BootstrapError>> {
        Box::pin(facades::scope(
            self.application.container_handle(),
            Box::pin(async move {
                self.application.boot_with_environment(selected).await?;
                self.application.load_deferred_providers().await?;
                self.bootstrap_commands()
                    .await
                    .map_err(|source| BootstrapError::CommandRegistrationFailed { source })
            }),
        ))
    }
    async fn bootstrap_commands(&mut self) -> Result<(), ConsoleError> {
        if crate::console::events::artisan_is_starting(&self.application) {
            return Err(ConsoleError::new(
                "Artisan 启动事件期间只能配置命令注册表。",
            ));
        }
        if self.command_registration.is_some() {
            return self.register_configured_commands().await;
        }
        if !self.register_planned {
            return self.initialize_registry().await;
        }
        let application = self
            .application
            .container_handle()
            .make::<ConsoleApplication>()
            .map_err(ConsoleError::from_source)?;
        let registered = application
            .commands
            .get_or_try_init(|| async {
                self.initialize_registry().await?;
                Ok::<_, ConsoleError>(RegisteredCommands {
                    artisan: self.artisan.clone(),
                    has_scheduled_tasks: self.has_scheduled_tasks,
                })
            })
            .await?;
        self.artisan = registered.artisan.clone();
        self.has_scheduled_tasks = registered.has_scheduled_tasks;
        self.command_registration = Some(Ok(()));
        Ok(())
    }
    async fn initialize_registry(&mut self) -> Result<(), ConsoleError> {
        crate::console::events::dispatch_artisan_starting(&self.application, &mut self.artisan)
            .await?;
        self.register_configured_commands().await
    }

    async fn register_configured_commands(&mut self) -> Result<(), ConsoleError> {
        let mut commands = Vec::new();
        if self.command_registration.is_none()
            && self
                .application
                .shared
                .container
                .bound::<command_types::CommandTypeCatalog>()
        {
            let catalog = self
                .application
                .make::<command_types::CommandTypeCatalog>()
                .await
                .map_err(ConsoleError::from_source)?;
            for entry in &catalog.0 {
                commands.push(entry.resolve(&self.application).await?);
            }
        }
        self.register_commands_once(commands)
    }
    fn register_commands_once(
        &mut self,
        commands: Vec<command_types::ResolvedCommandType>,
    ) -> Result<(), ConsoleError> {
        self.command_registration
            .get_or_insert_with(|| {
                if self.register_planned {
                    register_builtins(&mut self.artisan)?;
                }
                let seed = self
                    .application
                    .shared
                    .registered_schedule
                    .lock()
                    .expect("调度注册锁中毒")
                    .registration_snapshot();
                let container = self.application.container_handle();
                let schedule = scheduling::Schedule::collect(seed, &container, || {
                    let package_commands = self
                        .application
                        .shared
                        .package_commands
                        .lock()
                        .expect("package command list lock poisoned")
                        .clone();
                    for register in package_commands {
                        facades::Artisan::register(&mut self.artisan, register)?;
                    }
                    self.application
                        .shared
                        .static_commands
                        .install(&mut self.artisan)?;
                    (self.application.shared.commands)(&mut self.artisan, &self.application)?;
                    for entry in commands {
                        self.artisan
                            .add_resolved_command_type(entry.id, entry.command)?;
                    }
                    if let Some(register) = self
                        .application
                        .shared
                        .command_routes
                        .get()
                        .copied()
                        .flatten()
                    {
                        facades::Artisan::register(&mut self.artisan, register)?;
                    }
                    for configure in self
                        .application
                        .shared
                        .schedule_configurators
                        .lock()
                        .expect("调度配置锁中毒")
                        .iter()
                    {
                        scheduling::ScheduleFacade::configure(|schedule| configure(schedule))?;
                    }
                    Ok(())
                })?;
                if self.register_planned {
                    self.has_scheduled_tasks = schedule.events().next().is_some();
                    scheduling::register(&mut self.artisan, schedule)?;
                }
                self.artisan
                    .validate_definitions(self.application.version())
            })
            .clone()
    }
}

pub(super) struct RunnerServiceProvider;

impl crate::support::ServiceProvider for RunnerServiceProvider {
    fn runners(&self, app: &Application) -> Vec<Arc<dyn Runner>> {
        let commands = Arc::new(OnceCell::new());
        vec![
            Arc::new(ManagedCommand {
                signature: "queue",
                name: "queue:work",
                options: &["--memory=0"],
                application: app.share(),
                commands: commands.clone(),
            }),
            Arc::new(ManagedCommand {
                signature: "schedule",
                name: "schedule:work",
                options: &[],
                application: app.share(),
                commands,
            }),
        ]
    }
}

struct ManagedCommand {
    signature: &'static str,
    name: &'static str,
    options: &'static [&'static str],
    application: Application,
    commands: Arc<OnceCell<Kernel>>,
}

impl ManagedCommand {
    async fn commands(&self) -> Result<&Kernel, BootstrapError> {
        self.commands
            .get_or_try_init(|| async {
                let mut kernel = Kernel::for_artisan(self.application.share());
                console::Kernel::bootstrap(&mut kernel).await?;
                Ok(kernel)
            })
            .await
    }
}

impl Runner for ManagedCommand {
    fn signature(&self) -> &str {
        self.signature
    }

    fn should_run(&self) -> crate::http::HttpFuture<'_, RuntimeResult<bool>> {
        Box::pin(async move {
            if self.name == "queue:work" {
                use crate::contracts::foundation::Application as _;
                let connection = self.application.config()?.get("queue.default");
                if !matches!(connection.as_ref().and_then(crate::config::Value::as_str), Some(name) if !name.is_empty())
                {
                    return Ok(false);
                }
                let manager = self
                    .application
                    .make::<crate::queue::QueueManager>()
                    .await?;
                Ok(!manager.default_is_synchronous()?)
            } else {
                Ok(self.commands().await?.has_scheduled_tasks)
            }
        })
    }

    fn run(&self, context: RunnerContext) -> crate::http::HttpFuture<'_, RuntimeResult<()>> {
        Box::pin(facades::scope(
            self.application.container_handle(),
            async move {
                let arguments: Vec<_> = std::iter::once(&self.name)
                    .chain(self.options)
                    .map(OsString::from)
                    .collect();
                let mut output = Output::for_terminal();
                let deferred = crate::concurrency::DeferredCallbacks::default();
                let status = deferred
                    .scope(self.commands().await?.artisan.handle_with_shutdown(
                        &self.application,
                        &arguments,
                        &mut output,
                        Some(context),
                    ))
                    .await;
                deferred.invoke(&self.application, status == 0).await;
                let status = output.finish_terminal(status)?;
                if status == 0 {
                    Ok(())
                } else {
                    Err(ServiceExit {
                        name: self.name,
                        status,
                    }
                    .into())
                }
            },
        ))
    }
}

impl console::Kernel for Kernel {
    fn bootstrap(&mut self) -> ConsoleFuture<'_, Result<(), BootstrapError>> {
        self.bootstrap_with_environment(None)
    }

    fn get_application(&self) -> &Application {
        &self.application
    }

    fn all(&self) -> Vec<&CommandDefinition> {
        self.artisan.all()
    }

    fn handle<'a>(
        &'a mut self,
        arguments: &'a [OsString],
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, i32> {
        self.deferred = Default::default();
        Box::pin(facades::scope(
            self.application.container_handle(),
            async move {
                let selected = match environment_detector::console_environment(arguments) {
                    Ok(selected) => selected,
                    Err(error) => {
                        self.application
                            .render_console_exception(output, error)
                            .await;
                        return 1;
                    }
                };
                if self.register_planned
                    && let Some(error) = init_command::api_prefix_startup_error(
                        &self.application,
                        arguments,
                        selected,
                    )
                {
                    if !arguments
                        .iter()
                        .take_while(|argument| *argument != "--")
                        .any(|argument| argument == "--silent")
                    {
                        output.stderr.push_str(&error.to_string());
                        output.stderr.push('\n');
                    }
                    return 1;
                }
                if let Err(error) = self.bootstrap_with_environment(selected).await {
                    output.stderr.push_str("Application startup failed: ");
                    self.application
                        .render_console_exception(output, error)
                        .await;
                    return 1;
                }
                with_custom_artisan(
                    self.register_planned,
                    &self.application,
                    &self.artisan,
                    self.deferred.scope(Box::pin(self.artisan.handle(
                        &self.application,
                        arguments,
                        output,
                    ))),
                )
                .await
            },
        ))
    }

    fn terminate<'a>(
        &'a mut self,
        _arguments: &'a [OsString],
        status: i32,
    ) -> ConsoleFuture<'a, ()> {
        Box::pin(facades::scope(
            self.application.container_handle(),
            self.deferred.invoke(&self.application, status == 0),
        ))
    }

    fn register_command(&mut self, command: Box<dyn Command>) -> Result<(), ConsoleError> {
        self.artisan.add_command(command)
    }

    fn call<'a>(
        &'a mut self,
        command: &'a str,
        input: &'a Input,
        output: Option<&'a mut Output>,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(facades::scope(
            self.application.container_handle(),
            async move {
                self.bootstrap()
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                let output = match output {
                    Some(output) => output,
                    None => {
                        self.captured = Output::default();
                        &mut self.captured
                    }
                };
                with_custom_artisan(
                    self.register_planned,
                    &self.application,
                    &self.artisan,
                    Box::pin(within_console_lifecycle(
                        &self.application,
                        self.artisan.call(&self.application, command, input, output),
                    )),
                )
                .await
            },
        ))
    }

    fn output(&mut self) -> String {
        std::mem::take(&mut self.captured.stdout)
    }
}
