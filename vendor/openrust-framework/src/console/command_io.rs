use serde_json::{Map, Value};
use std::ffi::OsString;

use super::{CommandInput, ConsoleError, Input, Output, OutputStyle, OutputVerbosity};
use crate::support::Str;

/// 命令执行期间的输入／输出上下文，借用原输入及输出，不保存跨调用状态。
pub struct CommandIo<'a> {
    input: &'a Input,
    output: OutputStyle<'a>,
    components_output: Option<Box<OutputStyle<'a>>>,
    component_dispatch: Option<std::sync::Arc<dyn super::view::components::ComponentDispatch>>,
}
impl Input {
    pub fn io<'a>(&'a self, output: &'a mut Output) -> CommandIo<'a> {
        CommandIo::new(self, output)
    }
}
impl<'a> CommandIo<'a> {
    pub fn is_interactive(&self) -> bool {
        use std::io::{self, IsTerminal};
        !self.no_interaction()
            && self.input.is_interactive()
            && self.output.streams_to_terminal()
            && io::stdin().is_terminal()
            && io::stderr().is_terminal()
    }

    pub(super) fn can_prompt(&self) -> bool {
        self.is_interactive()
            || (!self.no_interaction()
                && self.input.is_interactive()
                && self.input.get_stream().is_some())
    }

    pub fn verbosity(&self) -> OutputVerbosity {
        self.output.get_verbosity()
    }

    pub fn is_quiet(&self) -> bool {
        self.output.is_quiet()
    }

    pub fn is_verbose(&self) -> bool {
        self.output.is_verbose()
    }

    pub fn is_very_verbose(&self) -> bool {
        self.output.is_very_verbose()
    }

    pub fn is_debug(&self) -> bool {
        self.output.is_debug()
    }

    pub fn verbose(&mut self, message: impl AsRef<str>) {
        self.output
            .diagnostic(message.as_ref(), OutputVerbosity::Verbose);
    }

    pub fn very_verbose(&mut self, message: impl AsRef<str>) {
        self.output
            .diagnostic(message.as_ref(), OutputVerbosity::VeryVerbose);
    }

    pub fn debug(&mut self, message: impl AsRef<str>) {
        self.output
            .diagnostic(message.as_ref(), OutputVerbosity::Debug);
    }

    pub(super) fn no_interaction(&self) -> bool {
        self.input.no_interaction()
    }

    pub fn trap_shutdown(&self) -> std::io::Result<super::Shutdown> {
        super::trap_stop(self).map(super::Shutdown)
    }

    pub fn shutdown(&self) -> impl Future<Output = ()> + Send + 'static {
        let terminal = self.output.streams_to_terminal();
        async move {
            if terminal {
                super::shutdown_signal().await;
            } else {
                std::future::pending().await
            }
        }
    }

    /// 一次注册一个或多个信号，共享可变回调。
    pub fn trap(
        &self,
        signals: impl Into<super::Signals>,
        callback: impl FnMut(super::CommandSignal) + Send + 'static,
    ) -> std::io::Result<()> {
        super::command_signals::trap(signals.into().0, callback)
    }

    /// 用同一个回调处理多个信号。每种信号先执行最新注册的回调。
    pub fn trap_many(
        &self,
        signals: impl IntoIterator<Item = super::CommandSignal>,
        callback: impl Fn(super::CommandSignal) + Send + Sync + 'static,
    ) -> Result<(), ConsoleError> {
        super::command_signals::trap(signals, callback).map_err(ConsoleError::from_source)
    }

    /// 清除本次命令注册的回调，保留外层命令的注册。
    pub fn untrap(&self) {
        super::command_signals::untrap();
    }

    /// 手动失败使用执行期间绑定的组件输出及 Artisan 退出码。
    pub fn fail<T>(&self, message: impl Into<String>) -> Result<T, ConsoleError> {
        self.input.fail(message)
    }

    pub fn fail_default<T>(&self) -> Result<T, ConsoleError> {
        self.input.fail_default()
    }

    pub fn get_helper_set(&self) -> Option<&super::HelperSet> {
        self.input.get_helper_set()
    }

    pub fn get_helper(
        &self,
        name: &str,
    ) -> Result<std::sync::Arc<dyn super::HelperInterface>, ConsoleError> {
        self.input.get_helper(name)
    }

    pub fn new(input: &'a Input, output: &'a mut Output) -> Self {
        Self {
            input,
            output: OutputStyle::new(input, output),
            components_output: None,
            component_dispatch: input.component_dispatch.clone(),
        }
    }
    pub fn has_argument(&self, name: &str) -> bool {
        self.input.has_argument(name)
    }
    pub fn has_option(&self, name: &str) -> bool {
        self.input.has_option(name)
    }
    pub fn input_value(&self, key: &str, default: Value) -> Value {
        self.input.input_value(key, default)
    }
    pub fn argument(&self, name: &str) -> Option<Value> {
        self.input.argument(name)
    }
    pub fn option(&self, name: &str) -> Option<Value> {
        self.input.option(name)
    }
    pub fn arguments(&self) -> Map<String, Value> {
        self.input.arguments()
    }
    pub fn options(&self) -> Map<String, Value> {
        self.input.options()
    }
    pub fn input(&self) -> CommandInput {
        self.input.input()
    }

    /// 组件工厂绑定创建时的样式；后续set_output仅更换普通输出入口。
    pub fn components(&mut self) -> super::view::components::Factory<'_, OutputStyle<'a>> {
        let output = self
            .components_output
            .as_deref_mut()
            .unwrap_or(&mut self.output);
        super::view::components::Factory::with_dispatch(output, self.component_dispatch.clone())
    }
    pub fn output_components(&mut self) -> super::view::components::Factory<'_, OutputStyle<'a>> {
        self.components()
    }

    /// 调用子命令，沿用当前输出和父命令可继承的全局选项。
    pub async fn call(
        &mut self,
        command: &str,
        arguments: &[OsString],
    ) -> Result<i32, ConsoleError> {
        let arguments = self.child_arguments(arguments);
        Self::call_child(
            command,
            super::command_arguments::CommandArguments::Tokens(&arguments),
            &mut self.output,
        )
        .await
    }

    /// 按具名参数调用子命令，显式子参数优先于继承的同名选项。
    pub async fn call_named(
        &mut self,
        command: &str,
        arguments: &[(&str, Value)],
    ) -> Result<i32, ConsoleError> {
        let mut merged = self.inherited_options();
        merged.retain(|(name, _)| {
            !arguments
                .iter()
                .any(|(provided, _)| option_overrides(name, provided))
        });
        merged.extend_from_slice(arguments);
        Self::call_child(
            command,
            super::command_arguments::CommandArguments::Named(&merged),
            &mut self.output,
        )
        .await
    }

    /// 调用子命令并丢弃它的输出，保留退出值。
    pub async fn call_silently(
        &mut self,
        command: &str,
        arguments: &[OsString],
    ) -> Result<i32, ConsoleError> {
        let arguments = self.child_arguments(arguments);
        Self::call_child(
            command,
            super::command_arguments::CommandArguments::Tokens(&arguments),
            &mut Output::default(),
        )
        .await
    }

    async fn call_child(
        command: &str,
        arguments: super::command_arguments::CommandArguments<'_>,
        output: &mut impl super::AsOutput,
    ) -> Result<i32, ConsoleError> {
        use crate::foundation::console::{CommandTarget, call_with_output};
        Box::pin(call_with_output(
            CommandTarget::Name(command),
            arguments,
            output.as_output(),
            super::CommandExecution::Child,
        ))
        .await
    }

    fn inherited_options(&self) -> Vec<(&'static str, Value)> {
        [
            ("--ansi", "ansi"),
            ("--no-ansi", "no-ansi"),
            ("--no-interaction", "no-interaction"),
            ("--quiet", "quiet"),
        ]
        .into_iter()
        .filter_map(|(flag, key)| {
            self.input
                .matches()
                .try_get_one::<bool>(key)
                .ok()
                .flatten()
                .copied()
                .unwrap_or(false)
                .then_some((flag, Value::Bool(true)))
        })
        .chain(
            self.input
                .matches()
                .try_get_one::<u8>("verbose")
                .ok()
                .flatten()
                .copied()
                .filter(|value| *value > 0)
                .map(|value| ("--verbose", Value::from(value))),
        )
        .collect()
    }

    fn child_arguments(&self, arguments: &[OsString]) -> Vec<OsString> {
        let mut merged = Vec::new();
        for (flag, value) in self.inherited_options() {
            if arguments
                .iter()
                .take_while(|arg| arg.as_os_str() != "--")
                .filter_map(|arg| arg.to_str())
                .any(|provided| {
                    option_overrides(flag, provided.split('=').next().unwrap_or(provided))
                })
            {
                continue;
            }
            if flag == "--verbose" {
                merged
                    .push(format!("-{}", "v".repeat(value.as_u64().unwrap_or(0) as usize)).into());
            } else {
                merged.push(flag.into());
            }
        }
        merged.extend_from_slice(arguments);
        merged
    }

    pub fn get_output(&mut self) -> &mut OutputStyle<'a> {
        &mut self.output
    }
    pub fn set_output(&mut self, output: OutputStyle<'a>) {
        let previous = std::mem::replace(&mut self.output, output);
        if self.components_output.is_none() {
            self.components_output = Some(Box::new(previous));
        }
    }
    pub fn set_input(&mut self, input: &'a Input) {
        self.input = input;
    }

    pub fn markup(&mut self, message: impl AsRef<str>) {
        if self.verbosity() < OutputVerbosity::Normal {
            return;
        }
        let output = self.output.get_output();
        if !output.stdout_closed {
            let line = super::markup::line(
                message.as_ref(),
                output.streams_to_terminal() && output.is_decorated(),
            );
            self.write_stdout(&line);
        }
    }

    pub fn ensure_written(&mut self) -> std::io::Result<()> {
        self.output
            .get_output()
            .output
            .write_failure
            .take()
            .map_or(Ok(()), Err)
    }

    fn write_stdout(&mut self, text: &str) {
        let output = self.output.get_output();
        if let Err(error) = output.write_raw(text) {
            output.output.stdout_closed = true;
            output.output.write_failure.get_or_insert(error);
        }
    }

    pub fn line(&mut self, message: impl AsRef<str>) {
        if self.verbosity() >= OutputVerbosity::Normal && !self.output.get_output().stdout_closed {
            self.write_stdout(&format!("{}\n", message.as_ref()));
        }
    }
    pub fn line_with(
        &mut self,
        message: &str,
        style: Option<&str>,
        verbosity: Option<OutputVerbosity>,
    ) -> Result<(), ConsoleError> {
        let wrapped = style.filter(|style| !style.is_empty()).map_or_else(
            || message.to_owned(),
            |style| format!("<{style}>{message}</{style}>"),
        );
        self.output
            .writeln(wrapped.as_str(), verbosity.unwrap_or_default())
    }
    pub fn info(&mut self, message: impl AsRef<str>) {
        self.status(message.as_ref(), '●', 34, OutputVerbosity::Normal);
    }

    pub fn success(&mut self, message: impl AsRef<str>) {
        self.status(message.as_ref(), '◆', 32, OutputVerbosity::Normal);
    }

    pub fn step(&mut self, message: impl AsRef<str>) {
        self.status(message.as_ref(), '◇', 32, OutputVerbosity::Normal);
    }

    pub fn note(&mut self, title: impl AsRef<str>, message: impl AsRef<str>) {
        self.info(format!("{}\n{}", title.as_ref(), message.as_ref()));
    }

    fn status(&mut self, message: &str, marker: char, color: u8, minimum: OutputVerbosity) {
        use std::io::{self, IsTerminal};
        if self.verbosity() < minimum {
            return;
        }
        if !self.output.streams_to_terminal()
            || !io::stderr().is_terminal()
            || std::env::var_os("TERM").is_some_and(|term| term == "dumb")
        {
            self.output.diagnostic(message, minimum);
            return;
        }
        let mut marked = if self.output.get_output().error_decorated {
            format!("\x1b[{color}m{marker}\x1b[39m")
        } else {
            marker.to_string()
        };
        for (index, line) in message.lines().enumerate() {
            if index > 0 {
                marked.push('\n');
            }
            if !line.is_empty() {
                marked.push_str(if index == 0 { " " } else { "  " });
                marked.push_str(line);
            }
        }
        self.output.diagnostic(&marked, minimum);
    }
    pub fn info_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        self.line_with(message, Some("info"), Some(verbosity))
    }
    pub fn comment(&mut self, message: &str) -> Result<(), ConsoleError> {
        self.comment_with(message, OutputVerbosity::Normal)
    }
    pub fn comment_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        self.line_with(message, Some("comment"), Some(verbosity))
    }
    pub fn question(&mut self, message: &str) -> Result<(), ConsoleError> {
        self.question_with(message, OutputVerbosity::Normal)
    }
    pub fn question_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        self.line_with(message, Some("question"), Some(verbosity))
    }
    pub fn warn(&mut self, message: impl AsRef<str>) {
        self.status(message.as_ref(), '▲', 33, OutputVerbosity::Normal);
    }
    pub fn warn_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        self.output.get_output().formatter().register_warning();
        self.line_with(message, Some("warning"), Some(verbosity))
    }
    pub fn error(&mut self, message: impl AsRef<str>) {
        self.status(message.as_ref(), '■', 31, OutputVerbosity::Quiet);
    }
    pub fn error_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        self.line_with(message, Some("error"), Some(verbosity))
    }
    pub fn alert(&mut self, message: &str) -> Result<(), ConsoleError> {
        self.alert_with(message, OutputVerbosity::Normal)
    }
    pub fn alert_with(
        &mut self,
        message: &str,
        verbosity: OutputVerbosity,
    ) -> Result<(), ConsoleError> {
        let border = "*".repeat(Str::of(message).strip_tags(&[]).length() + 12);
        self.comment_with(&border, verbosity)?;
        self.comment_with(&format!("*     {message}     *"), verbosity)?;
        self.comment_with(&border, verbosity)?;
        self.comment_with("", verbosity)
    }
    pub fn new_line(&mut self) {
        self.line("");
    }

    pub fn new_lines(&mut self, count: usize) -> Result<&mut Self, ConsoleError> {
        self.output.new_line(count)?;
        Ok(self)
    }
}

fn option_overrides(name: &str, provided: &str) -> bool {
    if name == provided {
        return true;
    }
    let short = provided.strip_prefix('-').filter(|value| {
        !value.starts_with('-') && value.chars().all(|flag| matches!(flag, 'q' | 'n' | 'v'))
    });
    match name {
        "--ansi" | "--no-ansi" => matches!(provided, "--ansi" | "--no-ansi"),
        "--quiet" => short.is_some_and(|flags| flags.contains('q')),
        "--no-interaction" => short.is_some_and(|flags| flags.contains('n')),
        "--verbose" => short.is_some_and(|flags| flags.contains('v')),
        _ => false,
    }
}
