use std::{ffi::OsString, future::Future};

use crate::Application;

/// 从测试调用应用的 Artisan 内核并捕获退出状态和输出。
pub trait MakesConsoleRequests {
    /// 将命令行按引号和转义规则拆分为参数，直接交给 Artisan 内核。
    ///
    /// # Panics
    ///
    /// 命令行含未闭合的引号或未完成的转义时会 panic。
    #[track_caller]
    fn command(&self, command: &str) -> impl Future<Output = TestCommand> + Send {
        let arguments = shlex::split(command).expect("Artisan 测试命令的引号或转义未闭合");
        self.command_args(arguments)
    }

    /// 将操作系统原生参数直接交给 Artisan，首项为命令名。
    fn command_args(
        &self,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> impl Future<Output = TestCommand> + Send;
}

impl MakesConsoleRequests for Application {
    fn command_args(
        &self,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> impl Future<Output = TestCommand> + Send {
        let arguments = arguments.into_iter().map(Into::into).collect();
        let app = self.share();
        async move {
            match try_run_artisan(app, arguments).await {
                Ok(command) => command,
                Err(error) => std::panic::panic_any(error),
            }
        }
    }
}

pub(super) async fn try_run_artisan(
    app: Application,
    arguments: Vec<OsString>,
) -> Result<TestCommand, crate::contracts::debug::SharedException> {
    super::exception_handler_fake::catch_reported(super::app::run_artisan(app, arguments)).await
}

/// The exit code and console streams captured during an Artisan invocation.
#[derive(Debug)]
pub struct TestCommand {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl TestCommand {
    #[track_caller]
    pub fn assert_exit_code(&self, expected: i32) -> &Self {
        assert_eq!(self.status, expected, "Artisan stderr: {}", self.stderr);
        self
    }

    #[track_caller]
    pub fn assert_successful(&self) -> &Self {
        self.assert_exit_code(0)
    }

    #[track_caller]
    pub fn expects_output(&self, expected: &str) -> &Self {
        assert!(
            self.stdout.lines().any(|line| line == expected),
            "expected Artisan output line {expected:?}, got {:?}",
            self.stdout
        );
        self
    }
}
