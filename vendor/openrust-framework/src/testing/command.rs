use std::{
    ffi::OsString,
    fmt,
    future::{Future, IntoFuture},
    panic::Location,
    pin::Pin,
};

use zeroize::Zeroizing;

use crate::{
    Application,
    console::{
        Signal, script_signals,
        testing::{Answer, ExpectedPrompt, script_prompts},
    },
};

/// 从测试调用应用的 Artisan 内核并捕获退出状态和输出。
pub trait MakesConsoleRequests {
    /// 将命令行按引号和转义规则拆分为参数，直接交给 Artisan 内核。
    ///
    /// # Panics
    ///
    /// 命令行含未闭合的引号或未完成的转义时会 panic。
    #[track_caller]
    fn command(&self, command: &str) -> TestCommand {
        let arguments = shlex::split(command).expect("Artisan 测试命令的引号或转义未闭合");
        self.command_args(arguments)
    }

    /// 将操作系统原生参数直接交给 Artisan，首项为命令名。
    fn command_args(&self, arguments: impl IntoIterator<Item = impl Into<OsString>>)
    -> TestCommand;
}

impl MakesConsoleRequests for Application {
    #[track_caller]
    fn command_args(
        &self,
        arguments: impl IntoIterator<Item = impl Into<OsString>>,
    ) -> TestCommand {
        TestCommand {
            app: self.share(),
            arguments: arguments.into_iter().map(Into::into).collect(),
            prompts: Vec::new(),
            signals: Vec::new(),
            caller: Location::caller(),
        }
    }
}

/// 可配置的 Artisan 测试命令，等待时才执行。
#[must_use = "测试命令需要等待执行"]
pub struct TestCommand {
    app: Application,
    arguments: Vec<OsString>,
    prompts: Vec<ExpectedPrompt>,
    signals: Vec<Signal>,
    caller: &'static Location<'static>,
}

impl fmt::Debug for TestCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestCommand")
            .field(
                "questions",
                &self
                    .prompts
                    .iter()
                    .map(|prompt| &prompt.question)
                    .collect::<Vec<_>>(),
            )
            .field("signals", &self.signals)
            .field("caller", &self.caller)
            .finish_non_exhaustive()
    }
}

impl TestCommand {
    pub fn expects_question(self, question: impl Into<String>, answer: impl Into<String>) -> Self {
        self.expect(question, Answer::Text(answer.into()))
    }

    pub fn expects_confirmation(self, question: impl Into<String>, answer: bool) -> Self {
        self.expect(question, Answer::Confirmation(answer))
    }

    pub fn expects_choice<T: Send + 'static>(self, question: impl Into<String>, answer: T) -> Self {
        self.expect(question, Answer::Choice(Box::new(answer)))
    }

    pub fn expects_multiselect(
        self,
        question: impl Into<String>,
        answers: impl IntoIterator<Item = impl Send + 'static>,
    ) -> Self {
        self.expect(
            question,
            Answer::Multiple(
                answers
                    .into_iter()
                    .map(|item| Box::new(item) as _)
                    .collect(),
            ),
        )
    }

    pub fn expects_password(self, question: impl Into<String>, answer: impl Into<String>) -> Self {
        self.expect(question, Answer::Password(Zeroizing::new(answer.into())))
    }

    fn expect(mut self, question: impl Into<String>, answer: Answer) -> Self {
        self.prompts.push(ExpectedPrompt {
            question: question.into(),
            answer,
        });
        self
    }

    pub fn sends_signal(mut self, signal: Signal) -> Self {
        self.signals.push(signal);
        self
    }
}

impl IntoFuture for TestCommand {
    type Output = TestCommandResult;
    type IntoFuture = Pin<Box<dyn Future<Output = TestCommandResult> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let command = try_run_artisan(self.app, self.arguments);
            let ((result, questions, mut failures), unhandled) =
                script_signals(self.signals, script_prompts(self.prompts, command)).await;
            let mut result = result.unwrap_or_else(|error| std::panic::panic_any(error));
            result.questions = questions;
            failures.extend(
                unhandled
                    .into_iter()
                    .map(|signal| format!("命令未处理预期信号 {signal:?}")),
            );
            assert!(
                failures.is_empty(),
                "{}\n\n{}\n调用位置 {}",
                failures.join("\n"),
                result.diagnostics(),
                self.caller
            );
            result
        })
    }
}

pub(super) async fn try_run_artisan(
    app: Application,
    arguments: Vec<OsString>,
) -> Result<TestCommandResult, crate::contracts::debug::SharedException> {
    super::exception_handler_fake::catch_reported(super::app::run_artisan(app, arguments)).await
}

/// The exit code and console streams captured during an Artisan invocation.
#[derive(Debug)]
pub struct TestCommandResult {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    pub(crate) questions: Vec<String>,
}

impl TestCommandResult {
    /// 与 Artisan 进程一致的退出码；原始命令状态仍可通过 status 读取。
    pub const fn exit_code(&self) -> u8 {
        crate::foundation::console_exit_code(self.status)
    }

    fn diagnostics(&self) -> String {
        format!(
            "退出状态 {}（原始状态 {}）\n标准输出：\n{}\n标准错误：\n{}",
            self.exit_code(),
            self.status,
            self.stdout,
            self.stderr
        )
    }

    pub fn output(&self) -> &str {
        &self.stdout
    }

    pub fn error_output(&self) -> &str {
        &self.stderr
    }

    pub fn questions(&self) -> &[String] {
        &self.questions
    }

    #[track_caller]
    pub fn assert_asked(&self, expected: &str) -> &Self {
        assert!(
            self.questions.iter().any(|question| question == expected),
            "命令未询问 {expected:?}，实际问题为 {:?}\n{}",
            self.questions,
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_failed(&self) -> &Self {
        assert_ne!(
            self.exit_code(),
            0,
            "Artisan 命令应执行失败\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_output_contains(&self, expected: &str) -> &Self {
        assert!(
            self.stdout.contains(expected),
            "Artisan 标准输出缺少 {expected:?}\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_error_output_contains(&self, expected: &str) -> &Self {
        assert!(
            self.stderr.contains(expected),
            "Artisan 标准错误缺少 {expected:?}\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_output_missing(&self, unexpected: &str) -> &Self {
        assert!(
            !self.stdout.contains(unexpected),
            "Artisan 标准输出包含 {unexpected:?}\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_error_output_missing(&self, unexpected: &str) -> &Self {
        assert!(
            !self.stderr.contains(unexpected),
            "Artisan 标准错误包含 {unexpected:?}\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_no_output(&self) -> &Self {
        assert!(
            self.stdout.is_empty() && self.stderr.is_empty(),
            "Artisan 仍产生了输出\n{}",
            self.diagnostics()
        );
        self
    }

    #[track_caller]
    pub fn assert_exit_code(&self, expected: u8) -> &Self {
        assert_eq!(
            self.exit_code(),
            expected,
            "预期退出码 {expected}\n{}",
            self.diagnostics()
        );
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
            "Artisan 标准输出缺少完整行 {expected:?}\n{}",
            self.diagnostics()
        );
        self
    }
}
