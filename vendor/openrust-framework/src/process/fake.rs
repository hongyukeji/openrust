use std::{
    collections::VecDeque,
    ffi::{OsStr, OsString},
    fmt, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::support::facades::Facade;

use super::{
    Command, Error, Factory, FactoryProcessResult, ProcessFacade, RecordedProcess, Result,
};

#[derive(Clone)]
pub struct Invocation {
    command: String,
    arguments: Vec<OsString>,
    program: OsString,
    path: PathBuf,
    input_set: bool,
    recorded: RecordedProcess,
}

impl Invocation {
    pub(super) fn new(recorded: RecordedProcess, input_set: bool) -> Self {
        let (command, program, arguments) = match &recorded.command {
            Command::Arguments(arguments) => {
                let command = recorded.command.display();
                let (program, arguments) = arguments
                    .split_first()
                    .map_or((OsString::new(), Vec::new()), |(program, arguments)| {
                        (program.clone(), arguments.to_vec())
                    });
                (command, program, arguments)
            }
            Command::Shell(script) => {
                let (program, flag) = if cfg!(windows) {
                    ("cmd", "/C")
                } else {
                    ("sh", "-c")
                };
                (
                    script.to_string_lossy().into_owned(),
                    program.into(),
                    vec![flag.into(), script.clone()],
                )
            }
        };
        Self {
            command,
            program,
            arguments,
            path: recorded.path.clone().unwrap_or_default(),
            input_set,
            recorded,
        }
    }

    pub fn command(&self) -> &str {
        &self.command
    }
    pub fn program(&self) -> &OsStr {
        &self.program
    }
    pub fn arguments(&self) -> &[OsString] {
        &self.arguments
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn timeout(&self) -> Option<crate::time::ExactDuration> {
        self.recorded.timeout()
    }
    pub fn idle_timeout(&self) -> Option<crate::time::ExactDuration> {
        self.recorded.idle_timeout()
    }
    pub fn env(&self, name: impl AsRef<OsStr>) -> Option<&OsStr> {
        self.recorded
            .environment
            .get(name.as_ref())
            .and_then(|value| value.as_deref())
    }
    pub fn inherits_env(&self) -> bool {
        self.recorded.inherit_env
    }
    pub fn input(&self) -> Option<&[u8]> {
        self.input_set.then_some(self.recorded.input.as_slice())
    }
}

impl fmt::Debug for Invocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Invocation")
            .field("command", &self.command)
            .field("path", &self.path)
            .field("timeout", &self.recorded.timeout)
            .field("idle_timeout", &self.recorded.idle_timeout)
            .field("env", &self.recorded.environment.keys().collect::<Vec<_>>())
            .field("inherit_env", &self.recorded.inherit_env)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeResult {
    output: Vec<u8>,
    error_output: Vec<u8>,
    exit_code: i32,
    timeout: bool,
    start_error: Option<io::ErrorKind>,
}

pub fn result() -> FakeResult {
    FakeResult::default()
}

impl FakeResult {
    pub fn output(mut self, output: impl Into<Vec<u8>>) -> Self {
        self.output = output.into();
        self
    }
    pub fn error_output(mut self, output: impl Into<Vec<u8>>) -> Self {
        self.error_output = output.into();
        self
    }
    pub fn exit_code(mut self, code: i32) -> Self {
        self.exit_code = code;
        self
    }
    pub fn timed_out(mut self) -> Self {
        self.timeout = true;
        self.start_error = None;
        self
    }
    pub fn failed_to_start(mut self, kind: io::ErrorKind) -> Self {
        self.start_error = Some(kind);
        self.timeout = false;
        self
    }
    fn finish(
        self,
        invocation: Invocation,
        native_api: bool,
    ) -> Result<(FactoryProcessResult, bool)> {
        if let Some(kind) = self.start_error {
            return Err(Error::Io(kind.into()));
        }
        let mut result = Factory::result(self.output, self.error_output, self.exit_code);
        result.command = invocation.recorded.command;
        if !native_api && (invocation.recorded.quiet || invocation.recorded.tty) {
            result.stdout.clear();
            result.stderr.clear();
        }
        Ok((result, self.timeout))
    }
}

impl From<&str> for FakeResult {
    fn from(value: &str) -> Self {
        result().output(value)
    }
}
impl From<String> for FakeResult {
    fn from(value: String) -> Self {
        result().output(value)
    }
}

#[derive(Debug)]
pub struct FakeSequence(Mutex<VecDeque<FakeResult>>);

pub fn sequence<I>(values: I) -> FakeSequence
where
    I: IntoIterator,
    I::Item: Into<FakeResult>,
{
    FakeSequence(Mutex::new(values.into_iter().map(Into::into).collect()))
}

type Handler = dyn Fn(&Invocation) -> Result<FakeResult> + Send + Sync;

#[derive(Clone)]
pub struct FakeHandler(Arc<Handler>);
impl fmt::Debug for FakeHandler {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FakeHandler")
            .finish_non_exhaustive()
    }
}
impl From<FakeResult> for FakeHandler {
    fn from(value: FakeResult) -> Self {
        Self(Arc::new(move |_| Ok(value.clone())))
    }
}
impl From<&str> for FakeHandler {
    fn from(value: &str) -> Self {
        FakeResult::from(value).into()
    }
}
impl From<String> for FakeHandler {
    fn from(value: String) -> Self {
        FakeResult::from(value).into()
    }
}
impl From<FakeSequence> for FakeHandler {
    fn from(value: FakeSequence) -> Self {
        Self(Arc::new(move |_| {
            value
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .ok_or(Error::SequenceExhausted)
        }))
    }
}
impl<F, R> From<F> for FakeHandler
where
    F: Fn(&Invocation) -> R + Send + Sync + 'static,
    R: Into<FakeResult>,
{
    fn from(value: F) -> Self {
        Self(Arc::new(move |invocation| Ok(value(invocation).into())))
    }
}

#[derive(Default)]
pub(super) struct Fakes(Mutex<Vec<Arc<Recording>>>);
impl Fakes {
    pub(super) fn active(&self) -> Option<Arc<Recording>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

#[derive(Default)]
pub(super) struct Recording(Mutex<State>);
#[derive(Default)]
struct State {
    handlers: Vec<(String, FakeHandler)>,
    ran: Vec<Invocation>,
    prevent_stray: bool,
}
impl Recording {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub(super) fn intercept(
        &self,
        recorded: RecordedProcess,
        input_set: bool,
        native_api: bool,
    ) -> Result<(FactoryProcessResult, bool)> {
        let invocation = Invocation::new(recorded, input_set);
        let (handler, prevent_stray) = {
            let state = self.state();
            (
                state
                    .handlers
                    .iter()
                    .find(|(pattern, _)| {
                        crate::support::Str::is(&[pattern], invocation.command(), false)
                    })
                    .map(|(_, handler)| handler.clone()),
                state.prevent_stray,
            )
        };
        let fake = match handler {
            Some(handler) => (handler.0)(&invocation)?,
            None if prevent_stray => return Err(Error::StrayProcess),
            None => FakeResult::default(),
        };
        self.state().ran.push(invocation.clone());
        fake.finish(invocation, native_api)
    }
}

#[must_use = "持有进程替身直到测试操作结束"]
pub struct ProcessFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl fmt::Debug for ProcessFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProcessFake")
            .field(
                "ran",
                &self
                    .ran()
                    .iter()
                    .map(Invocation::command)
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

#[track_caller]
pub fn fake() -> ProcessFake {
    let stack = ProcessFacade::get_facade_root()
        .expect("process::fake 需要应用上下文")
        .scoped_fakes
        .clone();
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    ProcessFake { stack, recording }
}

impl Drop for ProcessFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl ProcessFake {
    pub fn with(self, pattern: &str, handler: impl Into<FakeHandler>) -> Self {
        self.recording
            .state()
            .handlers
            .push((pattern.into(), handler.into()));
        self
    }
    pub fn prevent_stray_processes(self) -> Self {
        self.recording.state().prevent_stray = true;
        self
    }
    pub fn ran(&self) -> Vec<Invocation> {
        self.recording.state().ran.clone()
    }
    #[track_caller]
    pub fn assert_ran(&self, command: &str) -> &Self {
        self.assert_ran_where(|invocation| invocation.command() == command)
    }
    #[track_caller]
    pub fn assert_ran_where(&self, predicate: impl Fn(&Invocation) -> bool) -> &Self {
        assert!(self.ran().iter().any(predicate), "未找到符合预期的进程");
        self
    }
    #[track_caller]
    pub fn assert_ran_times(&self, command: &str, times: usize) -> &Self {
        assert_eq!(
            self.ran()
                .iter()
                .filter(|invocation| invocation.command() == command)
                .count(),
            times
        );
        self
    }
    #[track_caller]
    pub fn assert_not_ran(&self, command: &str) -> &Self {
        self.assert_ran_times(command, 0)
    }
    #[track_caller]
    pub fn assert_ran_in_order<I>(&self, expected: I) -> &Self
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let commands: Vec<_> = self
            .ran()
            .into_iter()
            .map(|invocation| invocation.command)
            .collect();
        let expected: Vec<_> = expected
            .into_iter()
            .map(|value| value.as_ref().to_owned())
            .collect();
        assert_eq!(commands, expected);
        self
    }
    #[track_caller]
    pub fn assert_nothing_ran(&self) -> &Self {
        assert!(self.ran().is_empty());
        self
    }
}
