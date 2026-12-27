use std::{
    fmt,
    future::Future,
    panic::Location,
    pin::Pin,
    task::{Context, Poll},
};

use futures_util::stream::{Stream, StreamExt};
use tokio::sync::mpsc;

use super::{Error, FactoryProcessResult, InvokedProcess, Output, ProcessResult, ProcessTimedOut};
use crate::Result;

/// 原生进程句柄及其单个输出流。
#[must_use = "释放运行中进程的句柄会终止进程"]
pub struct RunningProcess {
    command: String,
    process: InvokedProcess,
    chunks: Option<Chunks>,
    limits: (Option<std::time::Duration>, Option<std::time::Duration>),
}

impl RunningProcess {
    pub(super) fn new(
        command: String,
        process: InvokedProcess,
        receiver: Option<mpsc::UnboundedReceiver<Output>>,
        limits: (Option<std::time::Duration>, Option<std::time::Duration>),
    ) -> Self {
        Self {
            command,
            process,
            chunks: receiver.map(Chunks),
            limits,
        }
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn id(&self) -> Option<u32> {
        self.process.operating_system_id()
    }

    pub fn running(&self) -> bool {
        self.process.running()
    }

    #[track_caller]
    pub fn chunks(&mut self) -> Chunks {
        self.chunks.take().expect("进程的输出流已经被取走")
    }

    pub async fn wait_until(&mut self, mut predicate: impl FnMut(&Output) -> bool) -> bool {
        let chunks = self.chunks.as_mut().expect("进程的输出流已经被取走");
        while let Some(output) = chunks.next().await {
            if predicate(&output) {
                return true;
            }
        }
        false
    }

    #[cfg(unix)]
    #[track_caller]
    pub fn signal(&self, signal: crate::console::Signal) -> Result<()> {
        let number = signal.number();
        // sigaddset 验证系统支持的信号编号，且仅写入本地集合。
        let valid = number > 0
            && unsafe {
                let mut set = std::mem::zeroed();
                libc::sigemptyset(&mut set);
                libc::sigaddset(&mut set, number) == 0
            };
        if !valid {
            return Err(
                std::io::Error::new(std::io::ErrorKind::InvalidInput, "无效的进程信号").into(),
            );
        }
        Ok(self.process.queue_signal(super::Signal::Raw(number))?)
    }

    #[track_caller]
    pub fn stop(
        self,
        grace: impl Into<crate::time::ZonedDateTimeArithmetic>,
    ) -> impl Future<Output = Result<ProcessResult>> + Send {
        let caller = Location::caller();
        let grace = crate::task::exact_duration(grace);
        drop(self.chunks);
        async move {
            let result = self.process.stop(grace).await;
            native_result(result, self.limits).map_err(|error| error.at(caller))
        }
    }

    #[track_caller]
    pub fn wait(self) -> impl Future<Output = Result<ProcessResult>> + Send {
        let caller = Location::caller();
        drop(self.chunks);
        async move {
            native_result(self.process.wait().await, self.limits).map_err(|error| error.at(caller))
        }
    }
}

fn native_result(
    result: super::Result<FactoryProcessResult>,
    limits: (Option<std::time::Duration>, Option<std::time::Duration>),
) -> Result<ProcessResult> {
    match result {
        Ok(result) => Ok(ProcessResult::from_factory(result)),
        Err(Error::TimedOut { idle, result }) => {
            let timeout = if idle { limits.1 } else { limits.0 }.unwrap_or_default();
            Err(ProcessTimedOut::new(*result, timeout, idle).into())
        }
        Err(Error::Io(error)) => Err(error.into()),
        Err(error) => Err(error.into()),
    }
}

impl fmt::Debug for RunningProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunningProcess")
            .field("command", &self.command)
            .field("id", &self.id())
            .field("running", &self.running())
            .finish_non_exhaustive()
    }
}

/// 按读取顺序返回标准输出及标准错误的异步流。
pub struct Chunks(mpsc::UnboundedReceiver<Output>);

impl Stream for Chunks {
    type Item = Output;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(context)
    }
}

impl fmt::Debug for Chunks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Chunks").finish_non_exhaustive()
    }
}
