use std::{
    io,
    process::ExitStatus,
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _},
    sync::{Notify, mpsc, oneshot},
    task::JoinHandle,
    time::{Instant, sleep_until, timeout},
};

use super::{
    Command, Error, FactoryProcessResult, Result, child::ChildGroup, fake_description::FakePlayback,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Signal {
    Interrupt,
    Terminate,
    Kill,
    Raw(i32),
}

#[derive(Default)]
struct Output {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    chunks: Vec<(OutputStream, std::ops::Range<usize>)>,
}

impl Output {
    fn append(&mut self, stream: OutputStream, bytes: &[u8], index_chunks: bool) {
        let buffer = match stream {
            OutputStream::Stdout => &mut self.stdout,
            OutputStream::Stderr => &mut self.stderr,
        };
        let start = buffer.len();
        buffer.extend_from_slice(bytes);
        if index_chunks {
            self.chunks.push((stream, start..buffer.len()));
        }
    }
}

#[derive(Default)]
struct LiveOutput {
    native_api: bool,
    data: Mutex<Output>,
    changed: Notify,
    #[cfg(windows)]
    leader_exit_code: std::sync::OnceLock<i32>,
}

#[derive(Clone, Copy)]
struct Completion {
    exit_code: i32,
    actual_exit_code: Option<i32>,
    idle_timeout: Option<bool>,
}

type ProcessTask = JoinHandle<Result<Completion>>;

pub(super) type OutputCallback = Box<dyn FnMut(OutputStream, &[u8]) + Send>;
enum SignalRequest {
    Signal(Signal, bool, oneshot::Sender<io::Result<()>>),
    Detach(oneshot::Sender<io::Result<()>>),
}

pub(super) struct Options {
    pub(super) input: Vec<u8>,
    pub(super) timeout: Option<Duration>,
    pub(super) idle_timeout: Option<Duration>,
    pub(super) callback: Option<OutputCallback>,
    pub(super) capture: bool,
    pub(super) native_api: bool,
    #[cfg(windows)]
    pub(super) streamed_pipes: Option<(
        tokio::net::windows::named_pipe::NamedPipeServer,
        tokio::net::windows::named_pipe::NamedPipeServer,
    )>,
}

/// A running process and its live output. Dropping it cancels the process.
pub struct InvokedProcess {
    command: Command,
    id: Option<u32>,
    output: Arc<LiveOutput>,
    task: Option<ProcessTask>,
    completion: Option<Completion>,
    fake: Option<Mutex<FakePlayback>>,
    capture: bool,
    chunk_offset: usize,
    signals: mpsc::UnboundedSender<SignalRequest>,
    stdout_offset: usize,
    stderr_offset: usize,
}

impl InvokedProcess {
    pub(super) fn spawn(command: Command, child: ChildGroup, options: Options) -> Self {
        let id = child.child.id();
        let output = Arc::new(LiveOutput {
            native_api: options.native_api,
            ..LiveOutput::default()
        });
        let (signals, receiver) = mpsc::unbounded_channel();
        let capture = options.capture;
        let native_api = options.native_api;
        let driver = drive(child, options, Arc::clone(&output), receiver);
        let task = if native_api {
            use tracing::instrument::WithSubscriber as _;
            let program = match &command {
                Command::Arguments(arguments) => arguments
                    .first()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                Command::Shell(_) => {
                    if cfg!(windows) {
                        "cmd".to_owned()
                    } else {
                        "sh".to_owned()
                    }
                }
            };
            let started = Instant::now();
            crate::task::spawn(async move {
                let completion = driver.await?;
                if completion.idle_timeout.is_none() {
                    tracing::debug!(program = %program, exit_code = completion.actual_exit_code, elapsed = ?started.elapsed(), "Process finished");
                }
                Ok(completion)
            }.with_current_subscriber())
        } else {
            tokio::spawn(driver)
        };
        Self {
            command,
            id,
            output,
            task: Some(task),
            completion: None,
            fake: None,
            capture,
            chunk_offset: 0,
            signals,
            stdout_offset: 0,
            stderr_offset: 0,
        }
    }

    pub(super) fn fake(
        command: Command,
        result: FactoryProcessResult,
        mut callback: Option<OutputCallback>,
        capture: bool,
        native_timeout: Option<(bool, bool)>,
        native_api: bool,
    ) -> Self {
        let output = Arc::new(LiveOutput {
            native_api,
            ..LiveOutput::default()
        });
        let fake = result.description.as_ref().map(|description| {
            let deliver = capture || callback.is_some();
            Mutex::new(description.invocation(callback.take(), deliver))
        });
        if fake.is_none() {
            for (stream, bytes) in [
                (OutputStream::Stdout, result.stdout),
                (OutputStream::Stderr, result.stderr),
            ] {
                if native_timeout.is_some() {
                    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
                        record(
                            capture.then_some(output.as_ref()),
                            &mut callback,
                            stream,
                            line,
                        );
                    }
                } else if !bytes.is_empty() {
                    record(
                        capture.then_some(output.as_ref()),
                        &mut callback,
                        stream,
                        &bytes,
                    );
                }
                if native_api {
                    finish_output(&mut callback, stream);
                }
            }
        }
        let (signals, _) = mpsc::unbounded_channel();
        Self {
            command,
            id: None,
            output,
            task: None,
            completion: Some(Completion {
                exit_code: result.exit_code,
                actual_exit_code: result.actual_exit_code,
                idle_timeout: native_timeout
                    .and_then(|(timed_out, idle)| timed_out.then_some(idle)),
            }),
            fake,
            capture,
            chunk_offset: 0,
            signals,
            stdout_offset: 0,
            stderr_offset: 0,
        }
    }

    pub fn command(&self) -> &Command {
        &self.command
    }

    pub fn id(&self) -> Option<u32> {
        if let Some(fake) = self.playback() {
            return Some(fake.id);
        }
        self.running().then_some(self.id).flatten()
    }

    /// 返回启动时的进程 ID，供退出后识别该进程。
    pub fn spawned_id(&self) -> Option<u32> {
        self.playback().map(|fake| fake.id).or(self.id)
    }

    pub(super) fn operating_system_id(&self) -> Option<u32> {
        self.id
    }

    pub(super) fn finish_fake_output(&self) {
        if let Some(mut fake) = self.playback() {
            while self.publish_fake_chunk(&mut fake) {}
            fake.remaining_polls = 0;
            finish_output(&mut fake.callback, OutputStream::Stdout);
            finish_output(&mut fake.callback, OutputStream::Stderr);
            fake.callback = None;
        }
    }

    #[cfg(unix)]
    pub(super) fn queue_signal(&self, signal: Signal) -> Result<()> {
        if self.task.is_none() {
            return Ok(());
        }
        if !self.running() {
            return Err(io::Error::other("进程已经结束").into());
        }
        let (acknowledge, _) = oneshot::channel();
        self.signals
            .send(SignalRequest::Signal(signal, false, acknowledge))
            .map_err(|_| Error::Io(io::Error::other("进程已经结束")))
    }

    pub fn running(&self) -> bool {
        if let Some(mut fake) = self.playback() {
            if fake.remaining_polls == 0 {
                while self.publish_fake_chunk(&mut fake) {}
                return false;
            }
            fake.remaining_polls -= 1;
            self.publish_fake_chunk(&mut fake);
            return true;
        }
        self.id.is_some() && self.task.as_ref().is_some_and(|task| !task.is_finished())
    }

    /// 返回 Windows 子进程本身的退出码。其后代仍可能持有输出管道。
    #[cfg(windows)]
    pub fn leader_exit_code(&self) -> Option<i32> {
        self.output.leader_exit_code.get().copied()
    }

    pub fn output(&self) -> Vec<u8> {
        self.read_output().stdout.clone()
    }

    pub fn error_output(&self) -> Vec<u8> {
        self.read_output().stderr.clone()
    }

    pub fn latest_output(&mut self) -> Vec<u8> {
        let latest = self.read_output().stdout[self.stdout_offset..].to_vec();
        self.stdout_offset += latest.len();
        latest
    }

    pub fn latest_error_output(&mut self) -> Vec<u8> {
        let latest = self.read_output().stderr[self.stderr_offset..].to_vec();
        self.stderr_offset += latest.len();
        latest
    }

    pub async fn signal(&self, signal: Signal) -> Result<()> {
        self.send_signal(signal, false).await
    }

    /// 向子进程本身发送信号。Windows 使用子进程的原生关停机制。
    pub async fn signal_leader(&self, signal: Signal) -> Result<()> {
        self.send_signal(signal, true).await
    }

    async fn send_signal(&self, signal: Signal, leader_only: bool) -> Result<()> {
        if let Some(mut fake) = self.playback() {
            fake.signals.push(signal);
            return Ok(());
        }
        if self.running() {
            let (acknowledge, result) = oneshot::channel();
            if self
                .signals
                .send(SignalRequest::Signal(signal, leader_only, acknowledge))
                .is_ok()
            {
                result.await.unwrap_or(Ok(()))?;
            }
        }
        Ok(())
    }

    /// Release process ownership so a background child may finish after this runtime exits.
    /// Output should be disabled before spawning a child intended to outlive its parent.
    pub async fn detach(mut self) -> Result<()> {
        if self.playback().is_some() || !self.running() {
            return Ok(());
        }
        let (acknowledge, result) = oneshot::channel();
        self.signals
            .send(SignalRequest::Detach(acknowledge))
            .map_err(|_| io::Error::other("process control closed"))?;
        result
            .await
            .map_err(|_| io::Error::other("process detach acknowledgement closed"))??;
        // Dropping a JoinHandle detaches the task; Drop must no longer abort it.
        self.task.take();
        Ok(())
    }

    pub fn has_received_signal(&self, signal: Signal) -> bool {
        self.playback()
            .is_some_and(|fake| fake.signals.contains(&signal))
    }

    pub async fn stop(
        mut self,
        grace: impl Into<crate::time::ExactDuration>,
    ) -> Result<FactoryProcessResult> {
        let grace = Duration::from(grace.into());
        self.signal(Signal::Terminate).await?;
        if let Ok(result) = timeout(grace, self.collect()).await {
            return self.finish(result?);
        }
        self.signal(Signal::Kill).await?;
        self.wait().await
    }

    pub async fn wait(mut self) -> Result<FactoryProcessResult> {
        self.wait_ref().await
    }

    pub async fn wait_until(
        &mut self,
        mut ready: impl FnMut(OutputStream, &[u8]) -> bool,
    ) -> Result<bool> {
        if !self.capture {
            return Err(Error::OutputUnavailable);
        }
        let output = Arc::clone(&self.output);
        loop {
            while let Some((stream, bytes)) = self.next_chunk() {
                if ready(stream, &bytes) {
                    return Ok(true);
                }
            }
            if self
                .playback()
                .is_some_and(|mut fake| self.publish_fake_chunk(&mut fake))
            {
                continue;
            }
            if let Some(status) = self.completion {
                if let Some(mut fake) = self.playback() {
                    fake.remaining_polls = 0;
                }
                if status.idle_timeout.is_some() {
                    self.finish(status)?;
                }
                return Ok(false);
            }
            tokio::select! {
                result = self.collect() => { result?; }
                () = output.changed.notified() => {}
            }
        }
    }

    pub async fn ensure_not_timed_out(&mut self) -> Result<()> {
        if self.task.as_ref().is_some_and(JoinHandle::is_finished) || self.completion.is_some() {
            let status = match self.completion {
                Some(status) => status,
                None => self.collect().await?,
            };
            if status.idle_timeout.is_some() {
                self.finish(status)?;
            }
        }
        Ok(())
    }

    pub async fn wait_with_output(
        mut self,
        mut callback: impl FnMut(OutputStream, &[u8]),
    ) -> Result<FactoryProcessResult> {
        self.wait_until(|stream, bytes| {
            callback(stream, bytes);
            false
        })
        .await?;
        self.wait().await
    }

    pub(crate) async fn wait_ref(&mut self) -> Result<FactoryProcessResult> {
        let status = self.collect().await?;
        self.finish(status)
    }

    async fn collect(&mut self) -> Result<Completion> {
        if let Some(mut fake) = self.playback() {
            while self.publish_fake_chunk(&mut fake) {}
            fake.remaining_polls = 0;
        }
        if let Some(status) = self.completion {
            return Ok(status);
        }
        let task = self
            .task
            .as_mut()
            .ok_or_else(|| io::Error::other("process result unavailable"))?;
        let result = task.await;
        self.task = None;
        let status = match result {
            Ok(result) => result?,
            Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
            Err(error) => return Err(io::Error::other(error).into()),
        };
        self.completion = Some(status);
        Ok(status)
    }

    fn playback(&self) -> Option<std::sync::MutexGuard<'_, FakePlayback>> {
        self.fake.as_ref().map(|fake| {
            fake.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        })
    }

    fn publish_fake_chunk(&self, fake: &mut FakePlayback) -> bool {
        let Some((stream, bytes)) = fake.chunks.pop_front() else {
            return false;
        };
        record(
            self.capture.then_some(&*self.output),
            &mut fake.callback,
            stream,
            &bytes,
        );
        true
    }

    fn next_chunk(&mut self) -> Option<(OutputStream, Vec<u8>)> {
        let chunk = {
            let output = self.read_output();
            let (stream, range) = output.chunks.get(self.chunk_offset)?;
            let buffer = match stream {
                OutputStream::Stdout => &output.stdout,
                OutputStream::Stderr => &output.stderr,
            };
            (*stream, buffer[range.clone()].to_vec())
        };
        self.chunk_offset += 1;
        Some(chunk)
    }

    fn finish(&self, status: Completion) -> Result<FactoryProcessResult> {
        let mut output = self.read_output();
        // 原生句柄只能消费一次，工厂句柄则允许再次读取已完成的输出。
        let (stdout, stderr) = if self.output.native_api {
            (
                std::mem::take(&mut output.stdout),
                std::mem::take(&mut output.stderr),
            )
        } else {
            (output.stdout.clone(), output.stderr.clone())
        };
        let result = FactoryProcessResult {
            command: self.command.clone(),
            exit_code: status.exit_code,
            actual_exit_code: status.actual_exit_code,
            stdout,
            stderr,
            description: None,
        };
        match status.idle_timeout {
            Some(idle) => Err(Error::TimedOut {
                idle,
                result: Box::new(result),
            }),
            None => Ok(result),
        }
    }

    fn read_output(&self) -> std::sync::MutexGuard<'_, Output> {
        self.output
            .data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Drop for InvokedProcess {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

async fn drive(
    mut group: ChildGroup,
    options: Options,
    output: Arc<LiveOutput>,
    signals: mpsc::UnboundedReceiver<SignalRequest>,
) -> Result<Completion> {
    #[cfg(windows)]
    let mut options = options;
    #[cfg(windows)]
    if let Some((stdout, stderr)) = options.streamed_pipes.take() {
        return drive_with_pipes(group, options, output, signals, Some(stdout), Some(stderr)).await;
    }
    let stdout = group.child.stdout.take();
    let stderr = group.child.stderr.take();
    drive_with_pipes(group, options, output, signals, stdout, stderr).await
}

async fn drive_with_pipes(
    mut group: ChildGroup,
    mut options: Options,
    output: Arc<LiveOutput>,
    mut signals: mpsc::UnboundedReceiver<SignalRequest>,
    mut stdout: Option<impl AsyncRead + Unpin>,
    mut stderr: Option<impl AsyncRead + Unpin>,
) -> Result<Completion> {
    let stdin = group.child.stdin.take();
    let input = write_input(stdin, std::mem::take(&mut options.input));
    tokio::pin!(input);
    let mut writing = true;
    let mut status = None;
    let mut total_deadline = deadline(options.timeout)?;
    let mut draining = false;
    let mut idle_deadline = deadline(options.idle_timeout)?;
    let mut out_buffer = [0; 8192];
    let mut err_buffer = [0; 8192];
    let capture = options.capture.then_some(&*output);

    let idle_timeout = loop {
        if status.is_some() && stdout.is_none() && stderr.is_none() {
            break None;
        }
        if draining && total_deadline.is_some_and(|end| Instant::now() >= end) {
            break None;
        }
        tokio::select! {
            result = async {
                if options.native_api {
                    group.wait_native().await
                } else {
                    group.wait().await
                }
            }, if status.is_none() => {
                let exit = result?;
                #[cfg(windows)]
                let _ = output.leader_exit_code.set(exit_code(exit));
                status = Some(exit);
                if options.native_api {
                    // 主进程已回收，继承管道的其他进程不能无限延长等待。
                    signals.close();
                    writing = false;
                    draining = true;
                    total_deadline = Some(Instant::now() + Duration::from_millis(100));
                    options.idle_timeout = None;
                    idle_deadline = None;
                }
            },
            result = &mut input, if writing => {
                result?;
                writing = false;
            }
            result = read(&mut stdout, &mut out_buffer), if stdout.is_some() => {
                let count = result?;
                if count == 0 {
                    stdout = None;
                    if options.native_api { finish_output(&mut options.callback, OutputStream::Stdout); }
                } else {
                    record(capture, &mut options.callback, OutputStream::Stdout, &out_buffer[..count]);
                    idle_deadline = deadline(options.idle_timeout)?;
                }
            }
            result = read(&mut stderr, &mut err_buffer), if stderr.is_some() => {
                let count = result?;
                if count == 0 {
                    stderr = None;
                    if options.native_api { finish_output(&mut options.callback, OutputStream::Stderr); }
                } else {
                    record(capture, &mut options.callback, OutputStream::Stderr, &err_buffer[..count]);
                    idle_deadline = deadline(options.idle_timeout)?;
                }
            }
            Some(request) = signals.recv() => {
                match request {
                    SignalRequest::Signal(signal, leader_only, acknowledge) => {
                        let result = if status.is_some() {
                            Ok(())
                        } else if leader_only {
                            group.signal_leader(signal)
                        } else {
                            group.signal(signal)
                        };
                        let _ = acknowledge.send(result);
                    }
                    SignalRequest::Detach(acknowledge) => { let _ = acknowledge.send(group.detach()); }
                }
            }
            () = wait_deadline(total_deadline) => {
                break (!draining).then_some(false);
            }
            () = wait_deadline(idle_deadline) => {
                break Some(true);
            }
        }
    };
    if options.native_api {
        finish_output(&mut options.callback, OutputStream::Stdout);
        finish_output(&mut options.callback, OutputStream::Stderr);
    }
    let status = match status {
        Some(status) => status,
        None => {
            group.signal(Signal::Kill)?;
            group.wait().await?
        }
    };
    Ok(Completion {
        exit_code: exit_code(status),
        actual_exit_code: status.code(),
        idle_timeout,
    })
}

fn deadline(duration: Option<Duration>) -> Result<Option<Instant>> {
    duration
        .map(|duration| {
            Instant::now()
                .checked_add(duration)
                .ok_or(Error::InvalidTimeout)
        })
        .transpose()
}

async fn wait_deadline(deadline: Option<Instant>) {
    if let Some(deadline) = deadline {
        sleep_until(deadline).await;
    } else {
        std::future::pending().await
    }
}

async fn read(stream: &mut Option<impl AsyncRead + Unpin>, buffer: &mut [u8]) -> io::Result<usize> {
    if let Some(stream) = stream {
        stream.read(buffer).await
    } else {
        Ok(0)
    }
}

async fn write_input(stdin: Option<tokio::process::ChildStdin>, input: Vec<u8>) -> io::Result<()> {
    if let Some(mut stdin) = stdin {
        match stdin.write_all(&input).await {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
            result => result?,
        }
    }
    Ok(())
}

fn finish_output(callback: &mut Option<OutputCallback>, stream: OutputStream) {
    if let Some(callback) = callback {
        callback(stream, &[]);
    }
}

fn record(
    output: Option<&LiveOutput>,
    callback: &mut Option<OutputCallback>,
    stream: OutputStream,
    bytes: &[u8],
) {
    if let Some(output) = output {
        output
            .data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .append(stream, bytes, !output.native_api);
        if !output.native_api {
            output.changed.notify_one();
        }
    }
    if let Some(callback) = callback {
        callback(stream, bytes);
    }
}

fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        status
            .code()
            .or_else(|| status.signal().map(|signal| 128 + signal))
            .unwrap_or(1)
    }
    #[cfg(not(unix))]
    status.code().unwrap_or(1)
}
