use std::{borrow::Cow, ffi::OsString, fmt, path::PathBuf};

use crate::support::facades::{App, Facade};

use super::{
    Command, Factory, OutputStream, PendingProcess, ProcessFacade, ProcessResult, RunningProcess,
};
use crate::Result;

pub use super::OutputStream as OutputKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Output {
    pub(super) kind: OutputKind,
    pub(super) bytes: Vec<u8>,
}

impl Output {
    pub fn kind(&self) -> OutputKind {
        self.kind
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn text(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.bytes)
    }
}

type OnOutput = Box<dyn FnMut(&Output) + Send + 'static>;

/// 应用进程的字面参数和执行选项。
#[must_use = "进程仅在 run 或 start 时执行"]
pub struct Process {
    pending: PendingProcess,
    callback: Option<OnOutput>,
}

impl fmt::Debug for Process {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Process")
            .field("invocation", &self.pending.invocation())
            .field("quietly", &!self.pending.captures_output())
            .finish_non_exhaustive()
    }
}

impl Process {
    fn from_command(command: Command) -> Self {
        Self {
            pending: Factory::new().command(command),
            callback: None,
        }
    }

    pub fn new<I>(command: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<OsString>,
    {
        Self::from_command(Command::arguments(command))
    }

    pub fn shell(script: impl Into<String>) -> Self {
        Self::from_command(Command::Shell(script.into().into()))
    }
    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.pending = self.pending.path(path);
        self
    }
    pub fn timeout(mut self, limit: impl Into<crate::time::ZonedDateTimeArithmetic>) -> Self {
        self.pending = self
            .pending
            .timeout(super::super::task::exact_duration(limit));
        self
    }
    pub fn idle_timeout(mut self, limit: impl Into<crate::time::ZonedDateTimeArithmetic>) -> Self {
        self.pending = self
            .pending
            .idle_timeout(super::super::task::exact_duration(limit));
        self
    }
    pub fn forever(mut self) -> Self {
        self.pending = self.pending.forever();
        self
    }
    pub fn env(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.pending = self.pending.env([(name, value)]);
        self
    }
    pub fn envs<I, K, V>(mut self, variables: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<OsString>,
        V: Into<OsString>,
    {
        self.pending = self.pending.env(variables);
        self
    }
    pub fn remove_env(mut self, name: impl Into<OsString>) -> Self {
        self.pending = self.pending.remove_env(name);
        self
    }
    pub fn without_inheriting_env(mut self) -> Self {
        self.pending = self.pending.without_inheriting_env();
        self
    }
    pub fn input(mut self, input: impl Into<Vec<u8>>) -> Self {
        self.pending = self.pending.input(input);
        self
    }
    pub fn quietly(mut self) -> Self {
        self.pending = self.pending.quietly();
        self
    }
    pub fn on_output(mut self, callback: impl FnMut(&Output) + Send + 'static) -> Self {
        self.callback = Some(Box::new(callback));
        self
    }

    pub fn start(self) -> Result<RunningProcess> {
        let factory = ProcessFacade::get_facade_root()?;
        let pending = self
            .pending
            .in_application((*factory).clone(), App::base_path("")?);
        let command = pending.command().display();
        let invocation = pending.invocation();
        let limits = pending.limits();
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut callback = self.callback;
        let process = pending
            .start_with_output(move |kind: OutputStream, bytes| {
                let output = Output {
                    kind,
                    bytes: bytes.to_vec(),
                };
                if let Some(callback) = &mut callback {
                    callback(&output);
                }
                let _ = sender.send(output);
            })
            .map_err(|error| match error {
                super::Error::Io(error) => {
                    let hint = if invocation
                        .program()
                        .to_string_lossy()
                        .contains(char::is_whitespace)
                    {
                        "，请将程序与参数分别传入"
                    } else {
                        ""
                    };
                    crate::Error::from(error).context(format!(
                        "无法在 `{}` 启动命令 `{}`{hint}",
                        invocation.path().display(),
                        invocation.command()
                    ))
                }
                error => crate::Error::from(error),
            })?;
        process.finish_fake_output();
        Ok(RunningProcess::new(command, process, receiver, limits))
    }

    pub async fn run(self) -> Result<ProcessResult> {
        self.start()?.wait().await
    }
}

pub async fn run<I>(command: I) -> Result<ProcessResult>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    Process::new(command).run().await
}
