use std::{
    any::TypeId,
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io::{self, IsTerminal as _},
    sync::{Arc, OnceLock},
    time::Duration,
};

use clap::{Arg, ArgAction, ArgMatches, Command as Syntax, error::ErrorKind};
use tracing::Instrument as _;

use crate::contracts::foundation::Application as _;
use crate::{cache::Cache, foundation::Application as FoundationApplication};

use super::{
    ArtisanCommand as Command, ClosureCommand, CommandDefinition, ConsoleError,
    DebugFormatterHelper, DefaultQuestionHelper, FormatterHelper, HelperSet, Input, Output,
    ProcessHelper, descriptor, help_command, list_command, localization,
    task_command::{self, TaskCommand},
};

#[derive(Clone)]
enum Entry {
    Completion(CommandDefinition),
    List(CommandDefinition),
    Help(CommandDefinition),
    Tasks(TaskCommand, CommandDefinition),
    Planned(CommandDefinition),
    Closure(ClosureCommand),
    Command(Arc<dyn Command>, HelperSet),
}

impl Entry {
    fn helper_set(&self) -> Option<&HelperSet> {
        match self {
            Self::Closure(command) => command.get_helper_set(),
            Self::Command(_, helpers) => Some(helpers),
            _ => None,
        }
    }

    fn definition(&self) -> &CommandDefinition {
        match self {
            Self::Completion(definition)
            | Self::List(definition)
            | Self::Help(definition)
            | Self::Tasks(_, definition)
            | Self::Planned(definition) => definition,
            Self::Closure(command) => command.definition(),
            Self::Command(command, _) => command.definition(),
        }
    }
}

#[derive(Clone, Copy)]
struct Invocation<'a> {
    verbosity: u8,
    invoked: &'a str,
    matches: &'a clap::ArgMatches,
    input: Option<&'a Input>,
    execution: super::CommandExecution,
}

/// Owns the command registry, name resolution, and dispatch.
#[derive(Clone)]
pub struct Application {
    commands: BTreeMap<String, Entry>,
    command_types: BTreeMap<TypeId, String>,
    helper_set: Arc<OnceLock<HelperSet>>,
    executable: Option<&'static str>,
}

impl Default for Application {
    fn default() -> Self {
        let mut console = Self {
            commands: BTreeMap::new(),
            command_types: BTreeMap::new(),
            helper_set: Arc::default(),
            executable: None,
        };
        for entry in [
            Entry::List(CommandDefinition::new(list_command::command())),
            Entry::Help(CommandDefinition::new(help_command::command())),
        ] {
            console
                .commands
                .insert(entry.definition().name().to_owned(), entry);
        }
        console
    }
}

impl Application {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn register_completion(&mut self) -> Result<(), ConsoleError> {
        self.add(Entry::Completion(CommandDefinition::new(
            super::completion_command::command(),
        )))?;
        Ok(())
    }

    /// 用可执行文件名显示单命令工具的调用方式。
    pub fn for_executable(name: &'static str) -> Self {
        Self {
            executable: Some(name),
            ..Self::default()
        }
    }

    /// 按首次查询或注册的需要建立当前应用自己的默认助手集合。
    pub fn get_helper_set(&self) -> HelperSet {
        self.helper_set
            .get_or_init(|| {
                let helpers = HelperSet::new();
                helpers.set(Arc::new(FormatterHelper::new()), None);
                helpers.set(Arc::new(DebugFormatterHelper::new()), None);
                helpers.set(Arc::new(ProcessHelper::new()), None);
                helpers.set(Arc::new(DefaultQuestionHelper::new()), None);
                helpers
            })
            .clone()
    }

    /// 新注册命令继承此集合。已登记命令保留登记时取得的同一集合。
    pub fn set_helper_set(&mut self, helpers: HelperSet) {
        self.helper_set = Arc::new(OnceLock::from(helpers));
    }

    pub fn add_command(&mut self, command: Box<dyn Command>) -> Result<(), ConsoleError> {
        self.add_shared_command(Arc::from(command))
    }

    pub(crate) fn add_shared_command(
        &mut self,
        command: Arc<dyn Command>,
    ) -> Result<(), ConsoleError> {
        let helpers = self.get_helper_set();
        self.add(Entry::Command(command, helpers)).map(|_| ())
    }

    pub(crate) fn add_resolved_command_type(
        &mut self,
        id: TypeId,
        command: Arc<dyn Command>,
    ) -> Result<(), ConsoleError> {
        let name = command.definition().name().to_owned();
        if self.command_types.contains_key(&id) {
            return Err(ConsoleError::new(format!("命令类型已注册：{name}")));
        }
        let helpers = self.get_helper_set();
        self.add(Entry::Command(command, helpers))?;
        self.command_types.insert(id, name);
        Ok(())
    }

    pub(crate) fn resolve_command_type(
        &self,
        id: TypeId,
        type_name: &str,
    ) -> Result<&str, ConsoleError> {
        self.command_types
            .get(&id)
            .map(String::as_str)
            .ok_or_else(|| ConsoleError::new(format!("未注册命令类型：{type_name}")))
    }

    pub fn get_command_helper_set(&self, name: &str) -> Result<Option<HelperSet>, ConsoleError> {
        let name = self.resolve(name)?;
        Ok(self.commands[name].helper_set().cloned())
    }

    /// 显式覆盖登记命令的集合，别名解析到同一登记项。
    pub fn set_command_helper_set(
        &mut self,
        name: &str,
        helpers: HelperSet,
    ) -> Result<(), ConsoleError> {
        let name = self.resolve(name)?.to_owned();
        match self.commands.get_mut(&name) {
            Some(Entry::Command(_, set)) => *set = helpers,
            Some(Entry::Closure(command)) => command.set_helper_set(helpers),
            _ => {
                return Err(ConsoleError::new(format!(
                    "命令不提供可覆盖的控制台助手集合：{name}"
                )));
            }
        }
        Ok(())
    }

    /// 注册Isolatable类型，自动装配可选隔离开关。
    pub fn add_isolatable_command(
        &mut self,
        command: Box<dyn crate::contracts::console::Isolatable>,
    ) -> Result<(), ConsoleError> {
        self.add_command(Box::new(super::IsolatedCommand::new(command)))
    }

    pub(crate) fn register_task_commands(&mut self) -> Result<(), ConsoleError> {
        for operation in [
            TaskCommand::Reload,
            TaskCommand::Optimize,
            TaskCommand::OptimizeClear,
        ] {
            self.add(Entry::Tasks(
                operation,
                CommandDefinition::new(operation.command()),
            ))?;
        }
        Ok(())
    }

    /// Registers a closure as an Artisan command.
    pub fn command(
        &mut self,
        signature: &'static str,
        callback: impl Fn(&mut Output) + Send + Sync + 'static,
    ) -> Result<&mut ClosureCommand, ConsoleError> {
        self.command_with(signature, callback)
    }

    /// 注册可读取输入或异步解析应用依赖的命令闭包。
    pub fn command_with<Arguments>(
        &mut self,
        signature: &'static str,
        callback: impl super::IntoCommandCallback<Arguments>,
    ) -> Result<&mut ClosureCommand, ConsoleError> {
        let entry = self.add(Entry::Closure(ClosureCommand {
            definition: CommandDefinition::from_signature(signature)?,
            callback: callback.into_command_callback(),
            helper_set: Some(self.get_helper_set()),
        }))?;
        let Entry::Closure(command) = entry else {
            unreachable!("registered closure command");
        };
        Ok(command)
    }

    pub fn add_planned(&mut self, syntax: Syntax) -> Result<(), ConsoleError> {
        self.add(Entry::Planned(CommandDefinition::new(syntax.after_help(
            "This command is planned and is not implemented yet.",
        ))))
        .map(|_| ())
    }

    pub(crate) fn set_closure_purpose(
        &mut self,
        name: &str,
        definition: &std::sync::Weak<Syntax>,
        description: &'static str,
    ) -> Result<(), ConsoleError> {
        self.active_closure(name, definition)?.purpose(description);
        Ok(())
    }

    pub(crate) fn set_closure_ticks(
        &mut self,
        name: &str,
        definition: &std::sync::Weak<Syntax>,
    ) -> Result<(), ConsoleError> {
        self.active_closure(name, definition)?.with_ticks();
        Ok(())
    }

    pub(crate) fn set_closure_long_running(
        &mut self,
        name: &str,
        definition: &std::sync::Weak<Syntax>,
    ) -> Result<(), ConsoleError> {
        self.active_closure(name, definition)?.long_running();
        Ok(())
    }

    pub(crate) fn set_closure_help_namespace(
        &mut self,
        name: &str,
        definition: &std::sync::Weak<Syntax>,
        namespace: &'static str,
    ) -> Result<(), ConsoleError> {
        let command = self.active_closure(name, definition)?;
        command.definition = command.definition.clone().with_help_namespace(namespace);
        Ok(())
    }

    fn active_closure(
        &mut self,
        name: &str,
        definition: &std::sync::Weak<Syntax>,
    ) -> Result<&mut ClosureCommand, ConsoleError> {
        match self.commands.get_mut(name) {
            Some(Entry::Closure(command)) if command.registration_key().ptr_eq(definition) => {
                Ok(command)
            }
            _ => Err(ConsoleError::new(format!(
                "Command '{name}' is no longer active in this registration scope."
            ))),
        }
    }

    fn validate_global_options(command: &Syntax) -> Result<(), ConsoleError> {
        let long = |name: &str| matches!(name, "quiet" | "verbose" | "no-interaction");
        let short = |name: char| matches!(name, 'q' | 'v' | 'n');
        for arg in command.get_arguments() {
            if long(arg.get_id().as_str())
                || arg.get_long().is_some_and(long)
                || arg.get_short().is_some_and(short)
                || arg.get_all_aliases().into_iter().flatten().any(long)
                || arg.get_all_short_aliases().into_iter().flatten().any(short)
            {
                return Err(ConsoleError::new(format!(
                    "命令 `{}` 的参数 `{}` 与 Artisan 全局选项冲突，请直接使用全局选项。",
                    command.get_name(),
                    arg.get_id(),
                )));
            }
        }
        for child in command.get_subcommands() {
            Self::validate_global_options(child)?;
        }
        Ok(())
    }

    fn add(&mut self, entry: Entry) -> Result<&mut Entry, ConsoleError> {
        let definition = entry.definition();
        Self::validate_global_options(&definition.syntax)?;
        let name = definition.name();
        let mut names = std::collections::HashSet::new();
        for candidate in std::iter::once(name).chain(definition.syntax.get_all_aliases()) {
            if !names.insert(candidate)
                || self.commands.values().any(|registered| {
                    let syntax = &registered.definition().syntax;
                    syntax.get_name() != name
                        && (syntax.get_name() == candidate
                            || syntax.get_all_aliases().any(|alias| alias == candidate))
                })
            {
                return Err(ConsoleError::new(format!(
                    "Command name or alias '{candidate}' is already in use."
                )));
            }
        }
        Ok(self
            .commands
            .entry(name.to_owned())
            .insert_entry(entry)
            .into_mut())
    }

    pub fn all(&self) -> Vec<&CommandDefinition> {
        self.commands.values().map(Entry::definition).collect()
    }

    pub(crate) fn has_exact_name(&self, name: &str) -> bool {
        self.commands.contains_key(name)
    }

    pub(super) fn is_implemented(&self, name: &str) -> bool {
        !matches!(self.commands.get(name), Some(Entry::Planned(_)))
    }

    pub(super) fn resolve_exact(&self, name: &str) -> Option<&str> {
        self.commands.iter().find_map(|(canonical, entry)| {
            (canonical == name
                || entry
                    .definition()
                    .syntax
                    .get_all_aliases()
                    .any(|alias| alias == name))
            .then_some(canonical.as_str())
        })
    }

    pub(super) fn resolve(&self, name: &str) -> Result<&str, ConsoleError> {
        let matches = |candidate: &str| {
            candidate.starts_with(name)
                || (candidate.split(':').count() == name.split(':').count()
                    && candidate
                        .split(':')
                        .zip(name.split(':'))
                        .all(|(segment, prefix)| !prefix.is_empty() && segment.starts_with(prefix)))
        };
        let mut candidates = Vec::new();
        for (canonical, entry) in &self.commands {
            let syntax = &entry.definition().syntax;
            if canonical == name || syntax.get_all_aliases().any(|alias| alias == name) {
                return Ok(canonical);
            }
            if !syntax.is_hide_set()
                && (matches(canonical) || syntax.get_visible_aliases().any(matches))
            {
                candidates.push(canonical.as_str());
            }
        }
        match candidates.as_slice() {
            [canonical] => Ok(canonical),
            [] => Err(ConsoleError::new(
                localization::text("command_missing", "Command ':name' is not defined.")
                    .replace(":name", name),
            )),
            _ => Err(ConsoleError::new(
                localization::text(
                    "command_ambiguous",
                    "Command ':name' is ambiguous: :choices",
                )
                .replace(":choices", &candidates.join(", "))
                .replace(":name", name),
            )),
        }
    }

    pub(crate) fn syntax(&self, version: &'static str) -> Syntax {
        Syntax::new("artisan")
            .about("应用命令行接口")
            .disable_help_subcommand(true)
            .version(version)
            .propagate_version(true)
            .arg(
                Arg::new("quiet")
                    .long("quiet")
                    .short('q')
                    .conflicts_with("verbose")
                    .global(true)
                    .action(ArgAction::SetTrue)
                    .help("Suppress normal output"),
            )
            .arg(
                Arg::new("silent")
                    .long("silent")
                    .global(true)
                    .action(ArgAction::SetTrue)
                    .help("Suppress output and errors"),
            )
            .arg(
                Arg::new("verbose")
                    .long("verbose")
                    .short('v')
                    .global(true)
                    .action(ArgAction::Count)
                    .help("Increase verbosity"),
            )
            .arg(
                Arg::new("no-interaction")
                    .long("no-interaction")
                    .short('n')
                    .global(true)
                    .action(ArgAction::SetTrue)
                    .help("Do not ask interactive questions"),
            )
            .arg(
                Arg::new("ansi")
                    .long("ansi")
                    .global(true)
                    .action(ArgAction::SetTrue)
                    .help("Force ANSI output"),
            )
            .arg(
                Arg::new("no-ansi")
                    .long("no-ansi")
                    .global(true)
                    .action(ArgAction::SetTrue)
                    .help("Disable ANSI output"),
            )
            .arg(
                Arg::new("env")
                    .long("env")
                    .global(true)
                    .action(ArgAction::Append)
                    .value_name("ENV")
                    .help("The environment the command should run under"),
            )
            .subcommands(self.commands.values().map(|entry| {
                let syntax = entry.definition().presentation();
                match self.executable {
                    Some(name) => syntax.override_usage(format!("{name} [OPTIONS]")),
                    None => syntax,
                }
            }))
    }

    pub(crate) fn validate_definitions(&self, version: &'static str) -> Result<(), ConsoleError> {
        // Clap 用 panic 报告定义错误；在注册表进入缓存前转换为命令注册错误。
        let check = |name: &str, definition: Syntax| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| definition.debug_assert()))
                .map_err(|payload| {
                    let reason = payload
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| payload.downcast_ref::<&str>().copied())
                        .unwrap_or("Clap 无法解析命令定义");
                    ConsoleError::new(format!("命令 `{name}` 定义无效：{reason}"))
                })
        };
        for (name, entry) in &self.commands {
            check(name, entry.definition().syntax.as_ref().clone())?;
        }
        check("artisan", self.syntax(version))
    }

    pub(crate) fn parsing_syntax(&self, version: &'static str) -> Syntax {
        let mut syntax = self.syntax(version);
        for (name, entry) in &self.commands {
            if let Entry::Command(command, _) = entry
                && command.prompting().is_some()
            {
                syntax = syntax.mut_subcommand(name, super::prompting::relaxed);
            }
        }
        syntax
    }

    pub(crate) async fn handle(
        &self,
        application: &FoundationApplication,
        arguments: &[OsString],
        output: &mut Output,
    ) -> i32 {
        self.handle_with_shutdown(application, arguments, output, None)
            .await
    }

    pub(crate) async fn handle_with_shutdown(
        &self,
        application: &FoundationApplication,
        arguments: &[OsString],
        output: &mut Output,
        shutdown: Option<tokio_util::sync::CancellationToken>,
    ) -> i32 {
        let flags = || arguments.iter().take_while(|argument| *argument != "--");
        let silent = flags().any(|argument| argument == "--silent");
        let quiet = flags().any(|argument| quiet_flag(argument));
        let stdout_start = output.stdout.len();
        let stderr_start = output.stderr.len();
        let status =
            Box::pin(self.handle_arguments(application, arguments, output, shutdown)).await;
        if quiet || silent {
            output.suppress_stdout_since(stdout_start);
        }
        if silent {
            output.stderr.truncate(stderr_start);
        }
        status
    }

    async fn handle_arguments(
        &self,
        application: &FoundationApplication,
        arguments: &[OsString],
        output: &mut Output,
        shutdown: Option<tokio_util::sync::CancellationToken>,
    ) -> i32 {
        let mut syntax = self.syntax(application.version());
        syntax.build();
        let position = command_position(arguments);
        let mut normalized = arguments.to_vec();
        let mut command = None;
        if let Some(position) = position
            && let Some(name) = arguments[position].to_str()
        {
            match self.resolve(name) {
                Ok(name) => {
                    normalized[position] = name.into();
                    command = Some(name);
                }
                Err(error) => {
                    application.render_console_exception(output, error).await;
                    return 1;
                }
            }
        }
        let parse = |syntax: &mut Syntax, arguments: &[OsString]| {
            parse_command(
                syntax,
                std::iter::once(OsString::from("artisan")).chain(arguments.iter().cloned()),
            )
        };
        let mut parsing = local_verbosity(self.parsing_syntax(application.version()));
        let mut result = parse(&mut parsing, &normalized);
        if matches!(&result, Err(error) if error.kind() == ErrorKind::MissingRequiredArgument)
            && output.streams_to_terminal()
            && io::stdin().is_terminal()
            && let (Some(name), Some(position)) = (command, position)
        {
            match self.prompt_for_missing_argument(application, name, &normalized) {
                Ok(Some(arguments)) => {
                    normalized.splice(position + 1..position + 1, arguments);
                    result = parse(&mut parsing, &normalized);
                }
                Ok(None) => {}
                Err(error) => {
                    application.render_console_exception(output, error).await;
                    return 1;
                }
            }
        }
        let (mut matches, verbosity) = match result {
            Ok(matches) => matches,
            Err(error) if error.use_stderr() => {
                let message = localization::argument_error(&error);
                let failure = ConsoleError::arguments(message.clone());
                let status = failure.command_exit_code();
                if let Some(command) = command {
                    let _ = self
                        .rejected_arguments(
                            application,
                            command,
                            &normalized,
                            output,
                            super::CommandExecution::Application,
                            failure,
                        )
                        .await;
                }
                output.stderr.push_str(&message);
                return status;
            }
            Err(help) if help.kind() == clap::error::ErrorKind::DisplayHelp => {
                let target = command
                    .and_then(|name| syntax.find_subcommand(name))
                    .unwrap_or(&syntax);
                let mut target = target.clone();
                if let Some(name) = command {
                    target = target.bin_name(
                        self.executable
                            .map_or_else(|| format!("artisan {name}"), str::to_owned),
                    );
                }
                let flags = || arguments.iter().take_while(|argument| *argument != "--");
                let decorated = flags().any(|argument| argument == "--ansi")
                    || (output.is_decorated() && !flags().any(|argument| argument == "--no-ansi"));
                let input = help_command::event_matches(command.unwrap_or("list"));
                return match self
                    .observe_builtin(
                        application,
                        "help",
                        &input,
                        output,
                        super::CommandExecution::Application,
                        |output| {
                            output
                                .stdout
                                .push_str(&descriptor::help(&target, decorated));
                            0
                        },
                    )
                    .await
                {
                    Ok(code) => code,
                    Err(error) => {
                        let code = error.command_exit_code();
                        application.render_console_exception(output, error).await;
                        code
                    }
                };
            }
            Err(version) => {
                return observe_shortcut(application, "version", || {
                    output.stdout.push_str(&version.to_string());
                    0
                })
                .await;
            }
        };

        if matches.get_flag("ansi") {
            output.set_decorated(true);
        } else if matches.get_flag("no-ansi") {
            output.set_decorated(false);
        }

        let parsed_quiet = matches.get_flag("quiet");
        let parsed_silent = matches.get_flag("silent");
        let stdout_start = output.stdout.len();
        let stderr_start = output.stderr.len();
        let result = if let Some((name, matches)) = matches.remove_subcommand() {
            let entry = &self.commands[&name];
            Box::pin(
                self.dispatch(
                    entry,
                    application,
                    Invocation {
                        verbosity,
                        invoked: position
                            .and_then(|p| arguments[p].to_str())
                            .unwrap_or(&name),
                        matches: &matches,
                        input: None,
                        execution: super::CommandExecution::Application,
                    },
                    &syntax,
                    output,
                    shutdown,
                ),
            )
            .await
        } else {
            self.observe_builtin(
                application,
                "list",
                &matches,
                output,
                super::CommandExecution::Application,
                |output| list_command::run(self, &syntax, None, output),
            )
            .await
        };
        let status = match result {
            Ok(status) => status,
            Err(error) => {
                let status = error.command_exit_code();
                application.render_console_exception(output, error).await;
                status
            }
        };
        if parsed_quiet || parsed_silent {
            output.suppress_stdout_since(stdout_start);
        }
        if parsed_silent {
            output
                .stderr
                .truncate(stderr_start.min(output.stderr.len()));
        }
        status
    }

    fn prompt_for_missing_argument(
        &self,
        application: &FoundationApplication,
        command: &str,
        arguments: &[OsString],
    ) -> Result<Option<Vec<OsString>>, ConsoleError> {
        let Some((argument, prompt)) = &self.commands[command].definition().missing_argument else {
            return Ok(None);
        };
        let relaxed = self
            .syntax(application.version())
            .mut_subcommand(command, |syntax| {
                syntax.mut_arg(*argument, |arg| arg.required(false))
            });
        let Ok(matches) = relaxed.try_get_matches_from(
            std::iter::once(OsString::from("artisan")).chain(arguments.iter().cloned()),
        ) else {
            return Ok(None);
        };
        let input: &ArgMatches = matches
            .subcommand_matches(command)
            .expect("resolved command");
        if input.contains_id(argument)
            || ["no-interaction", "quiet", "silent"]
                .into_iter()
                .any(|flag| matches.get_flag(flag))
        {
            return Ok(None);
        }
        prompt(input).map(Some)
    }

    pub(crate) async fn call(
        &self,
        application: &FoundationApplication,
        command: &str,
        input: &Input,
        output: &mut Output,
    ) -> Result<i32, ConsoleError> {
        let mut syntax = self.syntax(application.version());
        syntax.build();
        let definition = syntax
            .find_subcommand(self.resolve(command)?)
            .expect("resolved command is registered");
        let entry = &self.commands[definition.get_name()];
        if !std::sync::Arc::ptr_eq(&entry.definition().syntax, &input.syntax) {
            return Err(ConsoleError::new(format!(
                "Input was parsed for a different definition of '{}'.",
                input.syntax.get_name()
            )));
        }
        self.dispatch(
            entry,
            application,
            Invocation {
                verbosity: input.verbosity_count.max(verbosity_count(input.matches())),
                invoked: command,
                matches: input.matches(),
                input: Some(input),
                execution: super::CommandExecution::Application,
            },
            &syntax,
            output,
            None,
        )
        .await
    }

    pub(crate) fn tokens_for_named_arguments(
        &self,
        application: &FoundationApplication,
        command: &str,
        values: &[(&str, serde_json::Value)],
    ) -> Result<Vec<OsString>, ConsoleError> {
        let name = self.resolve(command)?;
        let mut parser = self.parsing_syntax(application.version());
        parser.build();
        let definition = parser.find_subcommand(name).expect("已解析的命令存在");
        super::command_arguments::named_arguments(definition, values)
    }

    pub(crate) async fn call_arguments(
        &self,
        application: &FoundationApplication,
        command: &str,
        arguments: super::command_arguments::CommandArguments<'_>,
        output: &mut Output,
        execution: super::CommandExecution,
    ) -> Result<i32, ConsoleError> {
        let name = self.resolve(command)?;
        let prepared: Vec<OsString>;
        let arguments = match arguments {
            super::command_arguments::CommandArguments::Tokens(tokens) => tokens,
            super::command_arguments::CommandArguments::Named(values) => {
                prepared = self.tokens_for_named_arguments(application, name, values)?;
                &prepared
            }
        };
        let mut syntax = self.syntax(application.version());
        syntax.build();
        let parsed = parse_command(
            &mut local_verbosity(self.parsing_syntax(application.version())),
            ["artisan", name]
                .into_iter()
                .map(OsStr::new)
                .chain(arguments.iter().map(OsString::as_os_str)),
        );
        let flags = || arguments.iter().take_while(|argument| *argument != "--");
        let suppress_stdout =
            || flags().any(|argument| argument == "--silent" || quiet_flag(argument));
        let (mut parsed, verbosity) = match parsed {
            Ok(matches) => matches,
            Err(help) if help.kind() == ErrorKind::DisplayHelp => {
                let input = help_command::event_matches(name);
                return self
                    .observe_builtin(application, "help", &input, output, execution, |output| {
                        if !suppress_stdout() {
                            let target = syntax.find_subcommand(name).expect("resolved command");
                            let decorated = flags().any(|argument| argument == "--ansi")
                                || (output.is_decorated()
                                    && !flags().any(|argument| argument == "--no-ansi"));
                            output.stdout.push_str(&descriptor::help(
                                &target.clone().bin_name(format!("artisan {name}")),
                                decorated,
                            ));
                        }
                        0
                    })
                    .await;
            }
            Err(version) if version.kind() == ErrorKind::DisplayVersion => {
                if !suppress_stdout() {
                    output.stdout.push_str(&version.to_string());
                }
                return Ok(0);
            }
            Err(error) => {
                let normalized = std::iter::once(OsString::from(name))
                    .chain(arguments.iter().cloned())
                    .collect::<Vec<_>>();
                return self
                    .rejected_arguments(
                        application,
                        name,
                        &normalized,
                        output,
                        execution,
                        ConsoleError::arguments(localization::argument_error(&error)),
                    )
                    .await;
            }
        };
        let (stdout, stderr) = (output.stdout.len(), output.stderr.len());
        let decorated = (output.is_decorated(), output.progress_is_decorated());
        let generations = (
            output.formatter_generation,
            output.error_formatter_generation,
        );
        let decoration = ScopedDecoration {
            output,
            decorated,
            generations,
        };
        let output = &mut *decoration.output;
        let (_, matches) = parsed.remove_subcommand().expect("resolved command");
        if matches.get_flag("ansi") {
            output.set_decorated(true);
        } else if matches.get_flag("no-ansi") {
            output.set_decorated(false);
        }
        let result = self
            .dispatch(
                &self.commands[name],
                application,
                Invocation {
                    verbosity,
                    invoked: command,
                    matches: &matches,
                    input: None,
                    execution,
                },
                &syntax,
                output,
                None,
            )
            .await;
        if matches.get_flag("quiet") || matches.get_flag("silent") {
            output.suppress_stdout_since(stdout);
        }
        if matches.get_flag("silent") {
            output.stderr.truncate(stderr);
        }
        result
    }

    pub(super) async fn call_task(
        &self,
        application: &FoundationApplication,
        syntax: &Syntax,
        name: &str,
        environment: Option<&String>,
    ) -> Result<i32, ConsoleError> {
        let canonical = self.resolve(name)?;
        let entry = &self.commands[canonical];
        if matches!(entry, Entry::Tasks(..)) {
            return Err(ConsoleError::new(
                "An Artisan task cannot call another task command.",
            ));
        }
        let mut arguments = vec!["artisan", canonical];
        if let Some(environment) = environment {
            arguments.extend(["--env", environment]);
        }
        let mut parsed = self
            .parsing_syntax(application.version())
            .try_get_matches_from(arguments)
            .map_err(|error| ConsoleError::new(error.to_string()))?;
        let (_, matches) = parsed.remove_subcommand().expect("resolved command");
        Box::pin(self.dispatch(
            entry,
            application,
            Invocation {
                verbosity: verbosity_count(&matches),
                invoked: name,
                matches: &matches,
                input: None,
                execution: super::CommandExecution::Child,
            },
            syntax,
            &mut Output::default(),
            None,
        ))
        .await
    }

    async fn dispatch(
        &self,
        entry: &Entry,
        application: &FoundationApplication,
        invocation: Invocation<'_>,
        syntax: &Syntax,
        output: &mut Output,
        shutdown: Option<tokio_util::sync::CancellationToken>,
    ) -> Result<i32, ConsoleError> {
        let matches = invocation.matches;
        let (verbosity, suppressed, silent) = (output.verbosity, output.suppressed, output.silent);
        let error_verbosity = output.error_verbosity;
        output.silent |= matches
            .try_get_one::<bool>("silent")
            .ok()
            .flatten()
            .copied()
            .unwrap_or(false);
        output.verbosity = verbosity.max(invocation.verbosity);
        output.suppressed = suppressed
            || ["quiet", "silent"].into_iter().any(|name| {
                matches
                    .try_get_one::<bool>(name)
                    .ok()
                    .flatten()
                    .copied()
                    .unwrap_or(false)
            });
        if invocation.verbosity > 0
            || ["quiet", "silent"].into_iter().any(|name| {
                matches
                    .try_get_one::<bool>(name)
                    .ok()
                    .flatten()
                    .copied()
                    .unwrap_or(false)
            })
        {
            output.error_verbosity = None;
        }
        let stdout_start = output.stdout.len();
        let stderr_start = output.stderr.len();
        let scope = ScopedOutput {
            output,
            stdout_start,
            stderr_start,
            verbosity,
            suppressed,
            silent,
            error_verbosity,
        };
        let output = &mut *scope.output;
        let origin = crate::log::context::Origin::enabled(application.container()).then(|| {
            match crate::log::context::Origin::current() {
                Some(origin @ crate::log::context::Origin::Http(_)) => origin,
                _ => crate::log::context::Origin::Console {
                    command: Some(entry.definition().name().to_owned()),
                },
            }
        });
        use crate::foundation::observability::{self, Operation, Outcome};
        let execution = crate::log::context::Origin::scope(
            application.container_handle(),
            origin,
            Box::pin(async {
                let execution = if matches!(entry, Entry::Planned(_)) {
                    super::CommandExecution::Child
                } else {
                    invocation.execution
                };
                let mut events = super::command_events::CommandEvents::new(
                    application,
                    entry.definition(),
                    output,
                    execution,
                )
                .await?;
                let result = match events.start(matches).await {
                    Ok(()) => {
                        Box::pin(self.execute_entry(
                            entry,
                            application,
                            invocation,
                            syntax,
                            output,
                            shutdown,
                        ))
                        .await
                    }
                    Err(error) => Err(error),
                };
                events.finish(matches, output, result).await
            }),
        );
        let execution = COMMAND_BINARY.scope(
            CommandBinary {
                owner: application.container_handle(),
                name: self.executable.unwrap_or("artisan"),
            },
            execution,
        );
        if entry.definition().long_running {
            return crate::task::with_command_span(tracing::Span::none(), execution).await;
        }
        let name = entry.definition().name();
        let parent = if matches!(invocation.execution, super::CommandExecution::Application)
            && TERMINAL_ROOT
                .try_with(std::cell::Cell::get)
                .unwrap_or(false)
        {
            observability::TraceContext::from_environment()
        } else {
            None
        };
        let operation = match &parent {
            Some(parent) => Operation::CommandWithParent { name, parent },
            None => Operation::Command { name },
        };
        let observation = observability::begin(application.container(), operation);
        trace_command(
            name,
            observation.run(execution, |result| match result {
                Ok(code) => Outcome::Command(*code),
                Err(_) => Outcome::Failed,
            }),
        )
        .await
    }
    async fn observe_builtin(
        &self,
        application: &FoundationApplication,
        name: &'static str,
        input: &clap::ArgMatches,
        output: &mut Output,
        execution: super::CommandExecution,
        render: impl FnOnce(&mut Output) -> i32,
    ) -> Result<i32, ConsoleError> {
        use crate::foundation::observability::{self, Operation, Outcome};
        trace_command(
            name,
            observability::begin(application.container(), Operation::Command { name }).run(
                async {
                    let mut events = super::command_events::CommandEvents::new(
                        application,
                        self.commands[name].definition(),
                        output,
                        execution,
                    )
                    .await?;
                    let result = events.start(input).await.map(|()| render(output));
                    events.finish(input, output, result).await
                },
                |result| match result {
                    Ok(code) => Outcome::Command(*code),
                    Err(_) => Outcome::Failed,
                },
            ),
        )
        .await
    }

    async fn rejected_arguments(
        &self,
        application: &FoundationApplication,
        name: &str,
        arguments: &[OsString],
        output: &Output,
        execution: super::CommandExecution,
        error: ConsoleError,
    ) -> Result<i32, ConsoleError> {
        let entry = &self.commands[name];
        if matches!(entry, Entry::Planned(_)) || matches!(execution, super::CommandExecution::Child)
        {
            return Err(error);
        }
        // 仅供监听器读取已识别参数；实际命令仍因第一次严格解析失败而停止。
        let input = self
            .parsing_syntax(application.version())
            .ignore_errors(true)
            .try_get_matches_from(
                [OsStr::new("artisan")]
                    .into_iter()
                    .chain(arguments.iter().map(OsString::as_os_str)),
            )
            .ok()
            .and_then(|mut matches| matches.remove_subcommand())
            .map(|(_, matches)| matches)
            .unwrap_or_default();
        let mut events = super::command_events::CommandEvents::new(
            application,
            entry.definition(),
            output,
            execution,
        )
        .await?;
        let _ = events.start(&input).await;
        events.finish(&input, output, Err(error)).await
    }

    async fn execute_entry(
        &self,
        entry: &Entry,
        application: &FoundationApplication,
        invocation: Invocation<'_>,
        syntax: &Syntax,
        output: &mut Output,
        shutdown: Option<tokio_util::sync::CancellationToken>,
    ) -> Result<i32, ConsoleError> {
        let matches = invocation.matches;
        let command: &dyn Command = match entry {
            Entry::Completion(_) => {
                return Ok(super::completion_command::run(
                    self, syntax, matches, output,
                ));
            }
            Entry::List(_) => {
                return Ok(list_command::run(self, syntax, Some(matches), output));
            }
            Entry::Help(_) => return help_command::run(self, syntax, matches, output),
            Entry::Tasks(operation, _) => {
                return task_command::run(self, application, syntax, *operation, matches, output)
                    .await;
            }
            Entry::Planned(definition) => {
                return Err(ConsoleError::new(format!(
                    "Command '{}' is not implemented yet.",
                    definition.name(),
                )));
            }
            Entry::Closure(command) => command,
            Entry::Command(command, _) => command.as_ref(),
        };
        let mut parsing = self.parsing_syntax(application.version());
        parsing.build();
        let mut input = Input {
            syntax: command.definition().syntax.clone(),
            parsing_syntax: Arc::new(
                parsing
                    .find_subcommand(command.definition().name())
                    .expect("已注册命令存在于解析定义")
                    .clone(),
            ),
            invoked_name: Some(invocation.invoked.to_owned()),
            verbosity_count: invocation.verbosity,
            matches: matches.clone(),
            shutdown: shutdown
                .or_else(|| invocation.input.and_then(|input| input.shutdown.clone())),
            interaction: invocation
                .input
                .map(|input| input.interaction.shared())
                .unwrap_or_default(),
            stream: invocation.input.and_then(|input| input.stream.clone()),
            helper_set: entry.helper_set().cloned(),
            component_dispatch: None,
        };
        if output.suppressed
            || input.option("no-interaction") == Some(serde_json::Value::Bool(true))
        {
            input.interaction.set(false);
        }
        if let Some(prompting) = command.prompting() {
            super::prompting::prompt(prompting, application, &mut input, output).await?;
        }
        let matches = input.matches();
        let definition = command.definition();
        let Some(code) = definition
            .isolated
            .then(|| matches.get_one::<i32>("isolated").copied())
            .flatten()
        else {
            return run_command(command, application, &mut input, output).await;
        };

        let name = definition.name();
        let mut key = format!("framework/command-{name}");
        let mut lease = Duration::from_secs(3600);
        if let Some(isolation) = command.isolation() {
            if let Some(id) = isolation.isolatable_id(&input)? {
                key.push('-');
                key.push_str(&id);
            }
            lease = super::isolation::lease(isolation.isolation_lock_expires_at(&input)?);
        }
        let lock_error = |error| ConsoleError::from_source(super::isolation::LockError(error));
        let lock = Cache::lock(&key, Some(lease)).map_err(lock_error)?;
        let Some(lock) = crate::cache::acquire_scoped_lock(lock, None)
            .await
            .map_err(lock_error)?
        else {
            output.comment(&format!("The [{name}] command is already running."));
            return Ok(code);
        };
        let result = run_command(command, application, &mut input, output).await;
        let released = lock.release().await.map_err(lock_error);
        result.and_then(|status| released.map(|_| status))
    }
}

async fn trace_command(
    name: &str,
    command: impl Future<Output = Result<i32, ConsoleError>>,
) -> Result<i32, ConsoleError> {
    let span = tracing::info_span!(
        target: "console",
        "command",
        command = name,
        otel.name = name,
        otel.status_code = tracing::field::Empty,
        process.exit.code = tracing::field::Empty,
        error.type = tracing::field::Empty,
        sentry.name = name,
        sentry.op = "console.command",
    );
    let result =
        crate::task::with_command_span(span.clone(), command.instrument(span.clone())).await;
    let code = result
        .as_ref()
        .map_or_else(ConsoleError::command_exit_code, |code| *code);
    span.record("process.exit.code", code);
    if code != 0 || result.is_err() {
        span.record("otel.status_code", "ERROR");
        #[cfg(feature = "opentelemetry")]
        crate::foundation::observability::failure::exit(&span, code);
    }
    result
}

async fn observe_shortcut(
    application: &FoundationApplication,
    name: &'static str,
    handle: impl FnOnce() -> i32,
) -> i32 {
    use crate::foundation::observability::{self, Operation, Outcome};
    observability::begin(application.container(), Operation::Command { name })
        .run(async { handle() }, |code| Outcome::Command(*code))
        .await
}

async fn run_command(
    command: &dyn Command,
    application: &FoundationApplication,
    input: &mut Input,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    use crate::console::view::components::CommandComponentFactory;
    use crate::contracts::container::Container as _;

    let container = application.container();
    if container.bound::<dyn CommandComponentFactory>() {
        let constructor = container
            .make_async::<dyn CommandComponentFactory>()
            .await
            .map_err(ConsoleError::from_source)?;
        input.component_dispatch =
            Some(constructor.make(input, super::AsOutput::as_output(output))?);
    }

    let root = TERMINAL_ROOT
        .try_with(|available| available.replace(false))
        .unwrap_or(false);
    if root && command.definition().runs_ticks() {
        application.start_ticks(crate::foundation::Host::Command(
            command.definition().name().to_owned(),
        ));
    }
    let result = TERMINAL_COMMAND
        .scope(
            root,
            super::command_signals::scope(command.handle(application, input, output)),
        )
        .await;
    if root && application.host().is_some() {
        application.begin_shutdown();
    }
    if let Some(error) = output.write_failure.take()
        && result.is_ok()
    {
        return Err(ConsoleError::from_source(error));
    }
    let status = match result {
        Ok(status) => status,
        Err(error) => {
            let Some(message) = error.manual_failure_message() else {
                return Err(error);
            };
            input.io(output).output_components().error(message)?;
            1
        }
    };
    Ok(status)
}

// 把可执行文件名的静态生命周期固定在作用域值内，供跨线程的嵌套命令使用。
struct CommandBinary {
    owner: Arc<crate::container::Container>,
    name: &'static str,
}

tokio::task_local! {
    static COMMAND_BINARY: CommandBinary;
    static TERMINAL_ROOT: std::cell::Cell<bool>;
    static TERMINAL_COMMAND: bool;
}

pub(crate) fn command_binary(application: &FoundationApplication) -> &'static str {
    COMMAND_BINARY
        .try_with(|binary| {
            Arc::ptr_eq(&binary.owner, &application.container_handle()).then_some(binary.name)
        })
        .ok()
        .flatten()
        .unwrap_or("app")
}

pub(crate) async fn terminal_scope<F: std::future::Future>(future: F) -> F::Output {
    TERMINAL_ROOT
        .scope(std::cell::Cell::new(true), future)
        .await
}

pub(crate) fn is_terminal_command() -> bool {
    TERMINAL_COMMAND.try_with(|root| *root).unwrap_or(false)
}

// 长时间运行的命令被取消时也恢复当前调用的输出配置。
struct ScopedOutput<'a> {
    output: &'a mut Output,
    stdout_start: usize,
    stderr_start: usize,
    verbosity: u8,
    suppressed: bool,
    silent: bool,
    error_verbosity: Option<super::OutputVerbosity>,
}
impl Drop for ScopedOutput<'_> {
    fn drop(&mut self) {
        if self.output.suppressed {
            self.output.suppress_stdout_since(self.stdout_start);
        }
        if self.output.silent {
            self.output
                .stderr
                .truncate(self.stderr_start.min(self.output.stderr.len()));
        }
        self.output.verbosity = self.verbosity;
        self.output.suppressed = self.suppressed;
        self.output.silent = self.silent;
        self.output.error_verbosity = self.error_verbosity;
    }
}

pub fn is_global_option(argument: &OsStr) -> bool {
    let Some(value) = argument.to_str() else {
        return false;
    };
    matches!(value, "--quiet" | "--verbose" | "--no-interaction")
        || value.strip_prefix('-').is_some_and(|flags| {
            !flags.is_empty() && flags.bytes().all(|b| matches!(b, b'q' | b'n' | b'v'))
        })
}

// clap 的全局 Count 只保留最后一层；改为每层独立计数，保留原始参数顺序。
fn local_verbosity(command: Syntax) -> Syntax {
    let verbose = command
        .get_arguments()
        .find(|arg| arg.get_id() == "verbose")
        .expect("Artisan 已定义 verbose")
        .clone()
        .global(false);
    fn configure(mut command: Syntax, verbose: &Arg) -> Syntax {
        let defined = command.get_arguments().any(|arg| arg.get_id() == "verbose");
        command = if defined {
            command.mut_arg("verbose", |arg| arg.global(false))
        } else {
            command.arg(verbose.clone())
        };
        let names: Vec<_> = command
            .get_subcommands()
            .map(|child| child.get_name().to_owned())
            .collect();
        for name in names {
            command = command.mut_subcommand(name, |child| configure(child, verbose));
        }
        command
    }
    configure(command, &verbose)
}

pub(super) fn verbosity_count(matches: &clap::ArgMatches) -> u8 {
    let count = matches
        .try_get_one::<u8>("verbose")
        .ok()
        .flatten()
        .copied()
        .unwrap_or(0);
    count.saturating_add(
        matches
            .subcommand()
            .map_or(0, |(_, child)| verbosity_count(child)),
    )
}

fn parse_command<I, T>(
    syntax: &mut Syntax,
    tokens: I,
) -> clap::error::Result<(clap::ArgMatches, u8)>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let matches = syntax.try_get_matches_from_mut(tokens)?;
    let verbosity = verbosity_count(&matches);
    if verbosity > 0 && matches.get_flag("quiet") {
        use clap::error::{ContextKind, ContextValue};
        let mut error = clap::Error::new(ErrorKind::ArgumentConflict).with_cmd(syntax);
        error.insert(
            ContextKind::InvalidArg,
            ContextValue::String("--quiet".into()),
        );
        error.insert(
            ContextKind::PriorArg,
            ContextValue::String("--verbose".into()),
        );
        return Err(error);
    }
    Ok((matches, verbosity))
}

// 帮助与版本可能在 clap 返回匹配结果之前结束，仍需识别组合短选项。
fn quiet_flag(argument: &OsStr) -> bool {
    argument == "--quiet"
        || argument.to_str().is_some_and(|value| {
            value.strip_prefix('-').is_some_and(|flags| {
                flags.contains('q')
                    && flags
                        .bytes()
                        .all(|b| matches!(b, b'q' | b'n' | b'v' | b'h' | b'V'))
            })
        })
}

fn command_position(arguments: &[OsString]) -> Option<usize> {
    let mut arguments = arguments.iter().enumerate();
    while let Some((index, argument)) = arguments.next() {
        if argument == "--" {
            return None;
        }
        if argument == "--env" {
            arguments.next();
            continue;
        }
        if !argument.as_encoded_bytes().starts_with(b"-") {
            return Some(index);
        }
    }
    None
}

/// 嵌套调用完成或取消时一并恢复两条流的装饰设置。
struct ScopedDecoration<'a> {
    output: &'a mut Output,
    decorated: (bool, bool),
    generations: (u64, u64),
}
impl Drop for ScopedDecoration<'_> {
    fn drop(&mut self) {
        if self.output.formatter_generation == self.generations.0 {
            self.output.formatter.set_decorated(self.decorated.0);
        }
        if self.output.terminal && self.output.error_formatter_generation == self.generations.1 {
            self.output.set_progress_decorated(self.decorated.1);
        }
    }
}
