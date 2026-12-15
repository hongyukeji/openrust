// 改编自 Laravel Rust 7837d40d8 console/progress.rs，许可见 console/markup/LICENSE-UPSTREAM.md。
use std::io;
use std::sync::{Mutex, PoisonError};

use super::{CommandIo, OutputVerbosity};

// 隐藏命令输入的借用期，使组内任务只借用本次进度会话。
trait ProgressConsole: Send {
    fn animates_progress(&mut self) -> bool;
    fn write_status(&mut self, message: &str) -> io::Result<()>;
}

impl ProgressConsole for CommandIo<'_> {
    fn animates_progress(&mut self) -> bool {
        use io::IsTerminal;

        !self.no_interaction()
            && !self.is_quiet()
            && self.get_output().streams_to_terminal()
            && self.get_output().get_output().error_decorated
            && io::stderr().is_terminal()
            && std::env::var_os("TERM").as_deref() != Some(std::ffi::OsStr::new("dumb"))
    }

    fn write_status(&mut self, message: &str) -> io::Result<()> {
        self.get_output()
            .diagnostic(message, OutputVerbosity::Normal);
        self.ensure_written()
    }
}

mod update;
pub use update::ProgressUpdate;

#[must_use = "keep the progress handle alive until the operation completes"]
pub struct Progress<'a> {
    output: ProgressOutput<'a>,
    updates: ProgressUpdate,
}

impl std::fmt::Debug for Progress<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("updates", &self.updates)
            .finish_non_exhaustive()
    }
}

impl CommandIo<'_> {
    pub fn spinner(&mut self, message: impl Into<String>) -> io::Result<Progress<'_>> {
        Progress::new(self, None, message.into())
    }

    pub fn progress(&mut self, total: u64, message: impl Into<String>) -> io::Result<Progress<'_>> {
        Progress::new(self, Some(total), message.into())
    }

    pub async fn spin<T, F, Fut>(&mut self, message: impl Into<String>, work: F) -> crate::Result<T>
    where
        F: FnOnce() -> Fut + Send,
        Fut: Future<Output = crate::Result<T>> + Send,
    {
        let message = message.into();
        let spinner = self.spinner(message.clone())?;

        match work().await {
            Ok(value) => {
                spinner.finish(message)?;

                Ok(value)
            }
            Err(error) => {
                spinner.finish_with_error(&message, &error);

                Err(error)
            }
        }
    }

    pub async fn progress_each<I, F, Fut, T>(
        &mut self,
        message: impl Into<String>,
        items: I,
        mut work: F,
    ) -> crate::Result<Vec<T>>
    where
        I: IntoIterator + Send,
        I::IntoIter: ExactSizeIterator + Send,
        I::Item: Send,
        F: FnMut(I::Item, ProgressUpdate) -> Fut + Send,
        Fut: Future<Output = crate::Result<T>> + Send,
        T: Send,
    {
        let message = message.into();
        let items = items.into_iter();
        let mut progress = self.progress(items.len() as u64, message.clone())?;
        let mut results = Vec::new();

        for item in items {
            match work(item, progress.updates.copy()).await {
                Ok(result) => {
                    progress.advance(1);
                    results.push(result);
                }
                Err(error) => {
                    let message = progress.updates.current_message();
                    progress.finish_with_error(&message, &error);

                    return Err(error);
                }
            }
        }

        progress.finish(message)?;

        Ok(results)
    }

    pub fn progress_group(&mut self, message: impl Into<String>) -> io::Result<ProgressGroup<'_>> {
        ProgressGroup::new(self, message.into())
    }
}

impl<'a> Progress<'a> {
    fn new(
        console: &'a mut dyn ProgressConsole,
        length: Option<u64>,
        message: String,
    ) -> io::Result<Self> {
        let display = if console.animates_progress() {
            let display = length.map_or_else(cliclack::spinner, cliclack::progress_bar);
            display.start(&message);
            Some(display)
        } else {
            console.write_status(&message)?;
            None
        };

        Ok(Self {
            output: ProgressOutput::Console(console),
            updates: ProgressUpdate::new(display, length, message),
        })
    }

    pub fn advance(&mut self, amount: u64) {
        self.updates.advance(amount);
    }

    pub fn message(&mut self, message: impl Into<String>) -> &mut Self {
        self.updates.message(message);

        self
    }

    pub fn hint(&mut self, hint: impl Into<String>) -> &mut Self {
        self.updates.hint(hint);

        self
    }

    #[must_use]
    pub fn position(&self) -> u64 {
        self.updates.position()
    }

    #[must_use]
    pub fn length(&self) -> Option<u64> {
        self.updates.length()
    }

    pub fn finish(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Success)
    }

    pub fn cancel(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Cancelled)
    }

    pub fn fail(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Failed)
    }

    fn finish_with_error(mut self, message: &str, error: &crate::Error) {
        let (label, end) = match error.downcast_ref::<super::PromptError>() {
            Some(super::PromptError::Cancelled) => ("Cancelled", End::Cancelled),
            _ => ("Failed", End::Failed),
        };

        let _ = self.end(&format!("{label}: {message}"), end);
    }

    fn end(&mut self, message: &str, end: End) -> io::Result<()> {
        if !self.updates.close() {
            return Ok(());
        }

        if let ProgressOutput::Group(group) = &self.output {
            group.record(end);
        }

        if let Some(display) = self.updates.display() {
            match end {
                End::Success => display.stop(message),
                End::Cancelled => display.cancel(message),
                End::Failed => display.error(message),
            }
            Ok(())
        } else {
            self.output.write(message)
        }
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        let message = format!("Cancelled: {}", self.updates.current_message());
        let _ = self.end(&message, End::Cancelled);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Success,
    Cancelled,
    Failed,
}

enum ProgressOutput<'a> {
    Console(&'a mut dyn ProgressConsole),
    Group(&'a dyn GroupOutput),
}

impl ProgressOutput<'_> {
    fn write(&mut self, message: &str) -> io::Result<()> {
        match self {
            Self::Console(console) => console.write_status(message),
            Self::Group(group) => group.write(message),
        }
    }
}

trait GroupOutput: Send + Sync {
    fn write(&self, message: &str) -> io::Result<()>;
    fn record(&self, end: End);
}

#[must_use = "keep the group alive until its operations complete"]
pub struct ProgressGroup<'a> {
    console: Mutex<&'a mut dyn ProgressConsole>,
    display: Option<cliclack::MultiProgress>,
    message: String,
    outcome: Mutex<End>,
    finished: bool,
}

impl std::fmt::Debug for ProgressGroup<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressGroup")
            .field("message", &self.message)
            .field("finished", &self.finished)
            .finish_non_exhaustive()
    }
}

impl<'a> ProgressGroup<'a> {
    fn new(console: &'a mut dyn ProgressConsole, message: String) -> io::Result<Self> {
        let display = if console.animates_progress() {
            Some(cliclack::multi_progress(&message))
        } else {
            console.write_status(&message)?;
            None
        };

        Ok(Self {
            console: Mutex::new(console),
            display,
            message,
            outcome: Mutex::new(End::Success),
            finished: false,
        })
    }

    pub fn spinner(&self, message: impl Into<String>) -> io::Result<Progress<'_>> {
        self.add(None, message.into())
    }

    pub fn progress(&self, total: u64, message: impl Into<String>) -> io::Result<Progress<'_>> {
        self.add(Some(total), message.into())
    }

    fn add(&self, length: Option<u64>, message: String) -> io::Result<Progress<'_>> {
        let display = if let Some(group) = &self.display {
            let bar = length.map_or_else(cliclack::spinner, cliclack::progress_bar);
            let bar = group.add(bar);
            bar.start(&message);
            Some(bar)
        } else {
            self.write(&message)?;
            None
        };

        Ok(Progress {
            output: ProgressOutput::Group(self),
            updates: ProgressUpdate::new(display, length, message),
        })
    }

    pub fn finish(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Success)
    }

    pub fn cancel(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Cancelled)
    }

    pub fn fail(mut self, message: impl AsRef<str>) -> io::Result<()> {
        self.end(message.as_ref(), End::Failed)
    }

    fn end(&mut self, message: &str, end: End) -> io::Result<()> {
        self.finished = true;
        self.record(end);

        if let Some(display) = &self.display {
            let outcome = *self
                .outcome
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner);
            let marker = match outcome {
                End::Success => {
                    display.stop();
                    "◆"
                }
                End::Cancelled => {
                    display.cancel();
                    "▲"
                }
                End::Failed => {
                    display.cancel();
                    "■"
                }
            };
            console::Term::stderr()
                .write_line(&format!("{marker} {message}"))
                .map_err(super::OutputClosed::mark)
        } else {
            self.write(message)
        }
    }
}

impl GroupOutput for ProgressGroup<'_> {
    fn write(&self, message: &str) -> io::Result<()> {
        self.console
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_status(message)
    }

    fn record(&self, end: End) {
        let mut outcome = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
        *outcome = (*outcome).max(end);
    }
}

impl Drop for ProgressGroup<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let message = format!("Cancelled: {}", self.message);
            let _ = self.end(&message, End::Cancelled);
        }
    }
}
