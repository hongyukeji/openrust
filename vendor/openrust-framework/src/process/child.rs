use std::{io, process::ExitStatus};

use tokio::process::{Child, Command};

use super::Signal;

#[cfg(unix)]
use rustix::process::Pid;

#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
static INHERIT_PROCESS_GROUP: AtomicBool = AtomicBool::new(false);

/// Called only in the dedicated queue execution process.
#[cfg(unix)]
pub(crate) fn inherit_queue_process_group() {
    INHERIT_PROCESS_GROUP.store(true, Ordering::Relaxed);
}

pub(crate) struct ChildGroup {
    pub(super) child: Child,
    kill_on_drop: bool,
    #[cfg(windows)]
    job: Option<super::windows_job::WindowsJob>,
    #[cfg(windows)]
    shutdown: Option<super::windows_shutdown::ShutdownSender>,
    #[cfg(unix)]
    group: Option<Pid>,
    #[cfg(unix)]
    exited: tokio::signal::unix::Signal,
}

impl ChildGroup {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<Self> {
        command.kill_on_drop(false);
        #[cfg(unix)]
        {
            Self::spawn_unix(command, INHERIT_PROCESS_GROUP.load(Ordering::Relaxed))
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                child: command.spawn()?,
                kill_on_drop: true,
                #[cfg(windows)]
                job: None,
                #[cfg(windows)]
                shutdown: None,
            })
        }
    }

    pub(crate) async fn spawn_dev(command: &mut Command) -> io::Result<Self> {
        #[cfg(windows)]
        {
            let (child, job) = super::windows_job::WindowsJob::spawn_gated(command).await?;
            Ok(Self {
                child,
                kill_on_drop: true,
                job: Some(job),
                shutdown: None,
            })
        }
        #[cfg(not(windows))]
        Self::spawn(command)
    }

    #[cfg(windows)]
    pub(crate) fn spawn_with_shutdown(command: &mut Command) -> io::Result<Self> {
        let shutdown = super::windows_shutdown::ShutdownSender::attach(command)?;
        let mut group = Self::spawn(command)?;
        group.shutdown = Some(shutdown);
        Ok(group)
    }

    #[cfg(unix)]
    pub(super) fn spawn_attached(command: &mut Command) -> io::Result<Self> {
        command.kill_on_drop(false);
        // The terminal's foreground group must keep ownership of terminal reads.
        Self::spawn_unix(command, true)
    }

    #[cfg(unix)]
    fn spawn_unix(command: &mut Command, inherit: bool) -> io::Result<Self> {
        let exited = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::child())?;
        if !inherit {
            command.process_group(0);
        }
        let child = command.spawn()?;
        let group = (!inherit)
            .then(|| child.id())
            .flatten()
            .and_then(|id| i32::try_from(id).ok())
            .and_then(Pid::from_raw);
        Ok(Self {
            child,
            kill_on_drop: true,
            group,
            exited,
        })
    }

    pub(crate) fn detach(&mut self) -> io::Result<()> {
        #[cfg(windows)]
        if self.job.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "detaching a Windows job is unsupported",
            ));
        }
        #[cfg(windows)]
        if let Some(shutdown) = &mut self.shutdown {
            shutdown.close();
        }
        self.kill_on_drop = false;
        #[cfg(unix)]
        {
            self.group = None;
        }
        Ok(())
    }

    pub(crate) fn output_pipes(
        &mut self,
    ) -> (tokio::process::ChildStdout, tokio::process::ChildStderr) {
        (
            self.child.stdout.take().expect("configured stdout pipe"),
            self.child.stderr.take().expect("configured stderr pipe"),
        )
    }

    pub(crate) fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// Observe the leader without reaping it while the process group is still owned.
    pub(crate) async fn wait_until_exited(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        if let Some(group) = self.group {
            use rustix::process::{WaitId, WaitIdOptions, waitid};
            let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            loop {
                match waitid(WaitId::Pid(group), flags) {
                    Ok(Some(_)) => return Ok(()),
                    Ok(None) => {}
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(error) => return Err(error.into()),
                }
                if self.exited.recv().await.is_none() {
                    return Err(io::Error::other("child exit notifications closed"));
                }
            }
        }
        self.child.wait().await.map(|_| ())
    }

    /// 原生接口正常退出时只回收主进程。等待被取消时仍由 Drop 清理进程组。
    pub(super) async fn wait_native(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.wait().await?;
        self.kill_on_drop = false;
        #[cfg(unix)]
        {
            self.group = None;
        }
        Ok(status)
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        #[cfg(unix)]
        if self.group.is_some() {
            self.wait_until_exited().await?;
            // Reap the leader only after signalling its group so the PID cannot be reused.
            self.signal(Signal::Kill)?;
            self.group = None;
        }
        let status = self.child.wait().await?;
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.reap().await?;
        }
        Ok(status)
    }

    #[cfg(unix)]
    pub(crate) fn signal(&mut self, signal: Signal) -> io::Result<()> {
        self.signal_target(signal, self.group)
    }

    /// 仅向仍由框架持有的子进程发送信号。
    pub(crate) fn signal_leader(&mut self, signal: Signal) -> io::Result<()> {
        #[cfg(unix)]
        {
            self.signal_target(signal, None)
        }
        #[cfg(not(unix))]
        {
            self.signal(signal)
        }
    }

    #[cfg(unix)]
    fn signal_target(&mut self, signal: Signal, group: Option<Pid>) -> io::Result<()> {
        let raw = match signal {
            Signal::Interrupt => libc::SIGINT,
            Signal::Terminate => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
            Signal::Raw(raw) => raw,
        };
        if raw <= 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid process signal",
            ));
        }
        let target = match group {
            Some(group) => -group.as_raw_pid(),
            None => {
                let Some(pid) = self
                    .child
                    .id()
                    .and_then(|pid| i32::try_from(pid).ok())
                    .and_then(Pid::from_raw)
                else {
                    return Ok(());
                };
                pid.as_raw_pid()
            }
        };
        // The target is a still-owned child PID or its process group. The kernel validates the signal.
        if unsafe { libc::kill(target, raw) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ESRCH) => Ok(()),
            #[cfg(target_os = "macos")]
            Some(libc::EPERM)
                if self.group.is_some_and(|group| {
                    use rustix::process::{WaitId, WaitIdOptions, waitid};
                    waitid(
                        WaitId::Pid(group),
                        WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
                    )
                    .is_ok_and(|status| status.is_some())
                }) =>
            {
                Ok(())
            }
            _ => Err(error),
        }
    }

    #[cfg(not(unix))]
    pub(crate) fn signal(&mut self, signal: Signal) -> io::Result<()> {
        #[cfg(windows)]
        if matches!(signal, Signal::Terminate | Signal::Interrupt)
            && let Some(shutdown) = &mut self.shutdown
        {
            shutdown.close();
            return Ok(());
        }
        #[cfg(windows)]
        if let Some(job) = &self.job {
            match signal {
                Signal::Kill => return job.terminate(),
                Signal::Terminate | Signal::Interrupt => {
                    use windows_sys::Win32::System::Console::{
                        CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent,
                    };
                    if let Some(id) = self.child.id() {
                        // SAFETY: id identifies the child group this supervisor created.
                        // Without a shared console, the supervisor falls back to forced job cleanup.
                        let _ = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, id) };
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        match signal {
            Signal::Kill | Signal::Terminate => self.child.start_kill(),
            Signal::Interrupt | Signal::Raw(_) => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "process signal unavailable",
            )),
        }
    }
}

impl Drop for ChildGroup {
    fn drop(&mut self) {
        if self.kill_on_drop {
            let _ = self.signal(Signal::Kill);
        }
    }
}
