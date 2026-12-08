use std::{
    collections::VecDeque,
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use indexmap::IndexMap;

use super::{
    Command, Error, FactoryProcessResult, FakeProcessDescription, InvokedProcess, PendingProcess,
    Pool, ProcessPoolResults, Result,
};

type Fake = dyn Fn(&RecordedProcess) -> Option<Result<FactoryProcessResult>> + Send + Sync;

/// The process builder and testing state owned by one application.
#[derive(Clone, Default)]
pub struct Factory {
    testing: Arc<Mutex<Testing>>,
    pub(super) scoped_fakes: Arc<super::fake::Fakes>,
}

#[derive(Default)]
struct Testing {
    fakes: IndexMap<String, Arc<Fake>>,
    prevent_stray: bool,
    recorded: Vec<(RecordedProcess, Option<FactoryProcessResult>)>,
}

#[derive(Clone)]
pub struct RecordedProcess {
    pub command: Command,
    pub path: Option<PathBuf>,
    pub environment: IndexMap<OsString, Option<OsString>>,
    pub inherit_env: bool,
    pub input: Vec<u8>,
    pub timeout: Option<Duration>,
    pub idle_timeout: Option<Duration>,
    pub quiet: bool,
    pub tty: bool,
}

impl RecordedProcess {
    /// 返回记录的总超时时长。
    pub fn timeout(&self) -> Option<crate::time::ExactDuration> {
        self.timeout.map(Into::into)
    }

    /// 返回记录的空闲超时时长。
    pub fn idle_timeout(&self) -> Option<crate::time::ExactDuration> {
        self.idle_timeout.map(Into::into)
    }
}

impl Factory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn command(&self, command: impl Into<Command>) -> PendingProcess {
        PendingProcess::new(self.clone(), command.into())
    }

    pub async fn run(&self, command: impl Into<Command>) -> Result<FactoryProcessResult> {
        self.command(command).run().await
    }

    pub fn start(&self, command: impl Into<Command>) -> Result<InvokedProcess> {
        self.command(command).start()
    }

    pub fn pool(&self, configure: impl FnOnce(&mut Pool)) -> Pool {
        let mut pool = Pool::new(self.clone());
        configure(&mut pool);
        pool
    }

    pub async fn concurrently(
        &self,
        configure: impl FnOnce(&mut Pool),
    ) -> Result<ProcessPoolResults> {
        self.pool(configure).run().await
    }

    pub async fn pipe<C: Into<Command>>(
        &self,
        commands: impl IntoIterator<Item = C>,
    ) -> Result<FactoryProcessResult> {
        let mut commands = commands.into_iter();
        let command = commands.next().ok_or(Error::InvalidCommand)?;
        let mut result = self.run(command).await?;
        for command in commands {
            if result.failed() {
                break;
            }
            result = self.command(command).input(result.stdout).run().await?;
        }
        Ok(result)
    }

    pub fn describe() -> FakeProcessDescription {
        FakeProcessDescription::default()
    }

    pub fn result(
        output: impl Into<Vec<u8>>,
        error_output: impl Into<Vec<u8>>,
        exit_code: i32,
    ) -> FactoryProcessResult {
        FactoryProcessResult {
            command: Command::Arguments(Vec::new()),
            exit_code,
            actual_exit_code: Some(exit_code),
            stdout: output.into(),
            stderr: error_output.into(),
            description: None,
        }
    }

    pub fn fake(
        &self,
        callback: impl Fn(&RecordedProcess) -> Option<Result<FactoryProcessResult>>
        + Send
        + Sync
        + 'static,
    ) {
        let mut testing = self.testing();
        testing.fakes.clear();
        testing.fakes.insert("*".into(), Arc::new(callback));
    }

    pub fn fake_command(&self, pattern: impl Into<String>, result: FactoryProcessResult) {
        self.testing()
            .fakes
            .insert(pattern.into(), Arc::new(move |_| Some(Ok(result.clone()))));
    }

    pub fn fake_sequence(
        &self,
        pattern: impl Into<String>,
        results: impl IntoIterator<Item = Result<FactoryProcessResult>>,
    ) {
        let queue = Mutex::new(results.into_iter().collect::<VecDeque<_>>());
        self.testing().fakes.insert(
            pattern.into(),
            Arc::new(move |_| {
                Some(
                    queue
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .pop_front()
                        .unwrap_or(Err(Error::SequenceExhausted)),
                )
            }),
        );
    }

    pub fn prevent_stray_processes(&self, prevent: bool) {
        self.testing().prevent_stray = prevent;
    }

    pub fn recorded(&self) -> Vec<(RecordedProcess, Option<FactoryProcessResult>)> {
        self.testing().recorded.clone()
    }

    #[track_caller]
    pub fn assert_ran(
        &self,
        predicate: impl Fn(&RecordedProcess, Option<&FactoryProcessResult>) -> bool,
    ) -> &Self {
        assert!(
            self.recorded()
                .iter()
                .any(|(process, result)| predicate(process, result.as_ref())),
            "未找到符合预期的进程"
        );
        self
    }

    #[track_caller]
    pub fn assert_not_ran(
        &self,
        predicate: impl Fn(&RecordedProcess, Option<&FactoryProcessResult>) -> bool,
    ) -> &Self {
        assert!(
            !self
                .recorded()
                .iter()
                .any(|(process, result)| predicate(process, result.as_ref())),
            "发现不应执行的进程"
        );
        self
    }

    #[track_caller]
    pub fn assert_didnt_run(
        &self,
        predicate: impl Fn(&RecordedProcess, Option<&FactoryProcessResult>) -> bool,
    ) -> &Self {
        self.assert_not_ran(predicate)
    }

    #[track_caller]
    pub fn assert_nothing_ran(&self) -> &Self {
        assert!(self.recorded().is_empty(), "发现不应执行的进程");
        self
    }

    /// 顺序断言同时检查记录总量，回调可以核对命令与执行结果。
    #[track_caller]
    pub fn assert_ran_in_order(&self, callbacks: &[&ProcessAssertion<'_>]) -> &Self {
        let recorded = self.recorded();
        assert_eq!(recorded.len(), callbacks.len(), "执行进程数量不匹配");
        for (index, ((process, result), callback)) in recorded.iter().zip(callbacks).enumerate() {
            assert!(
                callback(process, result.as_ref()),
                "第 {} 个进程不符合预期",
                index + 1
            );
        }
        self
    }

    #[track_caller]
    pub fn assert_ran_times(
        &self,
        predicate: impl Fn(&RecordedProcess, Option<&FactoryProcessResult>) -> bool,
        expected: usize,
    ) -> &Self {
        assert_eq!(
            self.recorded()
                .iter()
                .filter(|(process, result)| predicate(process, result.as_ref()))
                .count(),
            expected
        );
        self
    }

    pub(super) fn resolve_fake(
        &self,
        process: impl FnOnce() -> RecordedProcess,
    ) -> Result<Option<Result<FactoryProcessResult>>> {
        let (fakes, prevent_stray) = {
            let testing = self.testing();
            (testing.fakes.clone(), testing.prevent_stray)
        };
        if fakes.is_empty() {
            return if prevent_stray {
                Err(Error::StrayProcess)
            } else {
                Ok(None)
            };
        }
        let process = process();
        if let Some(mut result) = fakes
            .iter()
            .find(|(pattern, _)| process.command.matches(pattern))
            .and_then(|(_, fake)| fake(&process))
        {
            if let Ok(result) = &mut result {
                result.command = process.command.clone();
                if process.quiet || process.tty {
                    result.stdout.clear();
                    result.stderr.clear();
                }
            }
            self.testing()
                .recorded
                .push((process, result.as_ref().ok().cloned()));
            return Ok(Some(result));
        }
        if prevent_stray {
            Err(Error::StrayProcess)
        } else {
            Ok(None)
        }
    }

    fn testing(&self) -> MutexGuard<'_, Testing> {
        self.testing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 进程断言可同时读取记录和已完成结果；失败记录的结果可能为空。
pub type ProcessAssertion<'a> =
    dyn Fn(&RecordedProcess, Option<&FactoryProcessResult>) -> bool + 'a;
