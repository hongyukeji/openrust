use std::{borrow::Cow, fmt, time::Duration};

use super::FactoryProcessResult;

/// 进程执行结束后的退出状态与捕获输出。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessResult {
    command: String,
    exit_code: Option<i32>,
    output: Vec<u8>,
    error_output: Vec<u8>,
}

impl ProcessResult {
    pub(super) fn from_factory(result: FactoryProcessResult) -> Self {
        Self {
            command: result.command.display(),
            exit_code: result.actual_exit_code,
            output: result.stdout,
            error_output: result.stderr,
        }
    }

    pub fn command(&self) -> &str {
        &self.command
    }
    pub fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }
    pub fn successful(&self) -> bool {
        self.exit_code == Some(0)
    }
    pub fn failed(&self) -> bool {
        !self.successful()
    }
    pub fn output(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.output)
    }
    pub fn output_bytes(&self) -> &[u8] {
        &self.output
    }
    pub fn error_output(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.error_output)
    }
    pub fn error_output_bytes(&self) -> &[u8] {
        &self.error_output
    }
    pub fn see_in_output(&self, text: &str) -> bool {
        self.output().contains(text)
    }
    pub fn see_in_error_output(&self, text: &str) -> bool {
        self.error_output().contains(text)
    }

    pub fn ensure_successful(self) -> Result<Self, ProcessFailed> {
        if self.successful() {
            Ok(self)
        } else {
            Err(ProcessFailed {
                result: Box::new(self),
            })
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ProcessFailed {
    result: Box<ProcessResult>,
}

impl ProcessFailed {
    pub fn result(&self) -> &ProcessResult {
        &self.result
    }
    pub fn into_result(self) -> ProcessResult {
        *self.result
    }
}

impl fmt::Display for ProcessFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.result.exit_code {
            Some(code) => write!(f, "命令 `{}` 退出，状态码为 {code}", self.result.command)?,
            None => write!(f, "命令 `{}` 被信号终止", self.result.command)?,
        }
        write_output(f, &self.result)
    }
}

impl fmt::Debug for ProcessFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProcessFailed")
            .field("command", &self.result.command)
            .field("exit_code", &self.result.exit_code)
            .finish_non_exhaustive()
    }
}
impl std::error::Error for ProcessFailed {}

#[derive(Clone, PartialEq, Eq)]
pub struct ProcessTimedOut {
    result: Box<ProcessResult>,
    timeout: Duration,
    idle: bool,
}

impl ProcessTimedOut {
    pub(super) fn new(result: FactoryProcessResult, timeout: Duration, idle: bool) -> Self {
        let mut result = ProcessResult::from_factory(result);
        result.exit_code = None;
        Self {
            result: Box::new(result),
            timeout,
            idle,
        }
    }
    pub fn result(&self) -> &ProcessResult {
        &self.result
    }
    pub fn timeout(&self) -> crate::time::ExactDuration {
        self.timeout.into()
    }
    pub fn is_idle(&self) -> bool {
        self.idle
    }
}

impl fmt::Display for ProcessTimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.idle {
            write!(
                f,
                "命令 `{}` 在 {} 内未产生输出，已终止",
                self.result.command,
                self.timeout()
            )?;
        } else {
            write!(
                f,
                "命令 `{}` 超过 {} 执行时限，已终止",
                self.result.command,
                self.timeout()
            )?;
        }
        write_output(f, &self.result)
    }
}

impl fmt::Debug for ProcessTimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProcessTimedOut")
            .field("command", &self.result.command)
            .field("timeout", &self.timeout)
            .field("idle", &self.idle)
            .finish_non_exhaustive()
    }
}
impl std::error::Error for ProcessTimedOut {}

fn write_output(f: &mut fmt::Formatter<'_>, result: &ProcessResult) -> fmt::Result {
    for (title, output) in [
        ("标准输出", result.output()),
        ("标准错误", result.error_output()),
    ] {
        let output = output.trim_end();
        if !output.is_empty() {
            let mut start = output.len().saturating_sub(2000);
            while !output.is_char_boundary(start) {
                start += 1;
            }
            write!(
                f,
                "\n\n{title}:\n{}{}",
                if start > 0 { "…" } else { "" },
                &output[start..]
            )?;
        }
    }
    Ok(())
}
