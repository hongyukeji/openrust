use std::{ffi::OsString, io, path::PathBuf, process::Stdio, time::Duration};

use indexmap::IndexMap;

use super::{
    Error, Factory, FactoryProcessResult, InvokedProcess, OutputStream, RecordedProcess, Result,
    child::ChildGroup,
    invoked_process::{Options, OutputCallback},
};

/// A shell script or an executable followed by its literal arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    Shell(OsString),
    Arguments(Vec<OsString>),
}

impl Command {
    pub(super) fn display(&self) -> String {
        match self {
            Self::Shell(script) => script.to_string_lossy().into_owned(),
            Self::Arguments(arguments) => {
                let words = arguments
                    .iter()
                    .map(|value| value.to_string_lossy())
                    .collect::<Vec<_>>();
                shlex::try_join(words.iter().map(AsRef::as_ref)).unwrap_or_else(|_| words.join(" "))
            }
        }
    }

    pub fn arguments(arguments: impl IntoIterator<Item = impl Into<OsString>>) -> Self {
        Self::Arguments(arguments.into_iter().map(Into::into).collect())
    }

    pub(crate) fn native(&self) -> Result<tokio::process::Command> {
        match self {
            Self::Shell(script) if !script.is_empty() => {
                #[cfg(unix)]
                let (shell, option) = ("/bin/sh", "-c");
                #[cfg(windows)]
                let (shell, option) = ("cmd.exe", "/C");
                let mut command = tokio::process::Command::new(shell);
                command.arg(option);
                #[cfg(windows)]
                command.raw_arg(script);
                #[cfg(unix)]
                command.arg(script);
                Ok(command)
            }
            Self::Arguments(arguments) => {
                let (program, args) = arguments.split_first().ok_or(Error::InvalidCommand)?;
                if program.is_empty() {
                    return Err(Error::InvalidCommand);
                }
                let mut command = tokio::process::Command::new(program);
                command.args(args);
                Ok(command)
            }
            _ => Err(Error::InvalidCommand),
        }
    }
}

impl From<&str> for Command {
    fn from(script: &str) -> Self {
        Self::Shell(script.into())
    }
}

impl From<String> for Command {
    fn from(script: String) -> Self {
        Self::Shell(script.into())
    }
}

impl<S: Into<OsString>, const N: usize> From<[S; N]> for Command {
    fn from(arguments: [S; N]) -> Self {
        Self::arguments(arguments)
    }
}

impl<S: Into<OsString>> From<Vec<S>> for Command {
    fn from(arguments: Vec<S>) -> Self {
        Self::arguments(arguments)
    }
}

/// Configuration for one process invocation.
pub struct PendingProcess {
    factory: Factory,
    command: Command,
    path: Option<PathBuf>,
    environment: IndexMap<OsString, Option<OsString>>,
    inherit_env: bool,
    input: Vec<u8>,
    input_set: bool,
    native_api: bool,
    timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
    quiet: bool,
    tty: bool,
    #[cfg(windows)]
    shutdown_pipe: bool,
}

impl PendingProcess {
    pub(super) fn invocation(&self) -> super::Invocation {
        super::Invocation::new(
            RecordedProcess {
                command: self.command.clone(),
                path: self.path.clone(),
                environment: self.environment.clone(),
                inherit_env: self.inherit_env,
                input: self.input.clone(),
                timeout: self.timeout,
                idle_timeout: self.idle_timeout,
                quiet: self.quiet,
                tty: self.tty,
            },
            self.input_set,
        )
    }
    pub(super) fn limits(&self) -> (Option<Duration>, Option<Duration>) {
        (self.timeout, self.idle_timeout)
    }
    /// 返回即将执行的字面命令，不改变工作目录、环境或参数。
    pub fn command(&self) -> &Command {
        &self.command
    }

    pub(crate) const fn captures_output(&self) -> bool {
        !self.quiet && !self.tty
    }

    pub(super) fn new(factory: Factory, command: Command) -> Self {
        Self {
            factory,
            command,
            path: None,
            environment: IndexMap::new(),
            inherit_env: true,
            input: Vec::new(),
            input_set: false,
            native_api: false,
            timeout: Some(Duration::from_secs(60)),
            idle_timeout: None,
            quiet: false,
            tty: false,
            #[cfg(windows)]
            shutdown_pipe: false,
        }
    }

    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn env<K, V>(mut self, environment: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: Into<OsString>,
        V: Into<OsString>,
    {
        self.environment.extend(
            environment
                .into_iter()
                .map(|(key, value)| (key.into(), Some(value.into()))),
        );
        self
    }

    pub fn remove_env(mut self, key: impl Into<OsString>) -> Self {
        self.environment.insert(key.into(), None);
        self
    }

    pub fn without_inheriting_env(mut self) -> Self {
        self.inherit_env = false;
        self
    }

    pub(super) fn in_application(mut self, factory: Factory, root: PathBuf) -> Self {
        self.factory = factory;
        self.native_api = true;
        self.path = Some(match self.path.take() {
            Some(path) if path.is_absolute() => path,
            Some(path) => root.join(path),
            None => root,
        });
        self
    }

    pub fn input(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.input = bytes.into();
        self.input_set = true;
        self
    }

    pub fn timeout(mut self, timeout: impl Into<crate::time::ExactDuration>) -> Self {
        let timeout = Duration::from(timeout.into());
        self.timeout = (!timeout.is_zero()).then_some(timeout);
        self
    }

    pub fn idle_timeout(mut self, timeout: impl Into<crate::time::ExactDuration>) -> Self {
        let timeout = Duration::from(timeout.into());
        self.idle_timeout = (!timeout.is_zero()).then_some(timeout);
        self
    }

    pub fn forever(mut self) -> Self {
        self.timeout = None;
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn tty(mut self, enabled: bool) -> Self {
        self.tty = enabled;
        self
    }

    /// 将子进程的标准输入保留给关停通知，父进程退出时同样关闭管道。
    #[cfg(windows)]
    pub fn with_shutdown_pipe(mut self) -> Self {
        self.shutdown_pipe = true;
        self
    }

    pub async fn run(self) -> Result<FactoryProcessResult> {
        self.start()?.wait().await
    }

    pub async fn run_with_output(
        self,
        callback: impl FnMut(OutputStream, &[u8]) + Send + 'static,
    ) -> Result<FactoryProcessResult> {
        self.start_with_output(callback)?.wait().await
    }

    pub fn start(self) -> Result<InvokedProcess> {
        self.spawn(None, true)
    }

    pub fn start_with_output(
        self,
        callback: impl FnMut(OutputStream, &[u8]) + Send + 'static,
    ) -> Result<InvokedProcess> {
        self.spawn(Some(Box::new(callback)), true)
    }

    /// 将子进程输出送给回调，进程结果不保留输出。
    pub fn start_with_streamed_output(
        self,
        callback: impl FnMut(OutputStream, &[u8]) + Send + 'static,
    ) -> Result<InvokedProcess> {
        self.spawn(Some(Box::new(callback)), false)
    }

    fn spawn(
        self,
        callback: Option<OutputCallback>,
        retain_output: bool,
    ) -> Result<InvokedProcess> {
        tokio::runtime::Handle::try_current().map_err(io::Error::other)?;
        if self.quiet && self.idle_timeout.is_some() && !self.native_api {
            return Err(Error::InvalidTimeout);
        }
        #[cfg(windows)]
        if self.shutdown_pipe && (!self.input.is_empty() || self.tty) {
            return Err(Error::InvalidCommand);
        }
        let piped = self.captures_output() || self.native_api;
        let capture = self.captures_output() && retain_output;
        let callback = callback.filter(|_| piped);
        let mut native = self.command.native()?;
        let recorded = || RecordedProcess {
            command: self.command.clone(),
            path: self.path.clone(),
            environment: self.environment.clone(),
            inherit_env: self.inherit_env,
            input: self.input.clone(),
            timeout: self.timeout,
            idle_timeout: self.idle_timeout,
            quiet: self.quiet,
            tty: self.tty,
        };
        if let Some(recording) = self.factory.scoped_fakes.active() {
            let (result, timed_out) =
                recording.intercept(recorded(), self.input_set, self.native_api)?;
            let idle = self.timeout.is_none() && self.idle_timeout.is_some();
            return Ok(InvokedProcess::fake(
                self.command,
                result,
                callback,
                capture,
                Some((timed_out, idle)),
                self.native_api,
            ));
        }
        if let Some(result) = self.factory.resolve_fake(recorded)? {
            return Ok(InvokedProcess::fake(
                self.command,
                result?,
                callback,
                capture,
                None,
                self.native_api,
            ));
        }
        if let Some(path) = &self.path {
            native.current_dir(path);
        }
        if !self.inherit_env {
            native.env_clear();
        }
        for (key, value) in &self.environment {
            if let Some(value) = value {
                native.env(key, value);
            } else {
                native.env_remove(key);
            }
        }
        let attached = self.tty && !self.quiet;
        #[cfg(windows)]
        let mut streamed_pipes = None;
        let child = if attached {
            #[cfg(unix)]
            {
                let tty = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open("/dev/tty")
                    .map_err(|_| Error::TtyUnavailable)?;
                native
                    .stdin(tty.try_clone()?)
                    .stdout(tty.try_clone()?)
                    .stderr(tty);
                ChildGroup::spawn_attached(&mut native)?
            }
            #[cfg(not(unix))]
            return Err(Error::TtyUnavailable);
        } else {
            native.stdin(
                if self.input.is_empty() && !(self.native_api && self.input_set) {
                    Stdio::null()
                } else {
                    Stdio::piped()
                },
            );
            if self.quiet && !self.native_api {
                native.stdout(Stdio::null()).stderr(Stdio::null());
            } else {
                #[cfg(windows)]
                if !retain_output {
                    streamed_pipes = Some(super::windows_output::attach(&mut native)?);
                } else {
                    native.stdout(Stdio::piped()).stderr(Stdio::piped());
                }
                #[cfg(not(windows))]
                native.stdout(Stdio::piped()).stderr(Stdio::piped());
            }
            #[cfg(windows)]
            {
                if self.shutdown_pipe {
                    ChildGroup::spawn_with_shutdown(&mut native)?
                } else {
                    ChildGroup::spawn(&mut native)?
                }
            }
            #[cfg(not(windows))]
            {
                ChildGroup::spawn(&mut native)?
            }
        };
        Ok(InvokedProcess::spawn(
            self.command,
            child,
            Options {
                input: self.input,
                timeout: self.timeout,
                idle_timeout: self.idle_timeout,
                callback,
                capture,
                native_api: self.native_api,
                #[cfg(windows)]
                streamed_pipes,
            },
        ))
    }
}

impl Command {
    pub(super) fn matches(&self, pattern: &str) -> bool {
        match self {
            Self::Shell(script) => {
                crate::support::Str::is(&[pattern], &script.to_string_lossy(), false)
            }
            Self::Arguments(arguments) => {
                let command = arguments
                    .iter()
                    .map(|argument| argument.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                crate::support::Str::is(&[pattern], &command, false)
            }
        }
    }
}

impl<C: Into<Command>> From<C> for PendingProcess {
    fn from(command: C) -> Self {
        Factory::new().command(command)
    }
}
