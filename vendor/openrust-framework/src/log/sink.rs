use std::{
    cell::OnceCell,
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use std::borrow::Cow;

use super::{Formatter, Level, LogRecord, rotating::RotatingFile};
use crate::contracts::log::Logger;

pub(super) type Handlers = Arc<[Arc<Handler>]>;

/// Receives a structured log record and its formatted output.
pub type RecordHandler = dyn Fn(&LogRecord<'_>, &str) -> super::LogResult<()> + Send + Sync;

/// 声明自带文字格式器的处理器能力，输出仍由现有处理链调用。
pub trait FormattableHandler: Send + Sync {
    fn get_default_formatter(&self) -> super::LogResult<Arc<Formatter>>;
    fn write(&self, record: &LogRecord<'_>, formatted: &str) -> super::LogResult<()>;
}

pub(super) enum Handler {
    File {
        options: FileOptions,
        file: Mutex<Option<File>>,
        level: Level,
        bubble: bool,
    },
    Rotating {
        file: RotatingFile,
        level: Level,
        bubble: bool,
    },
    Custom {
        logger: Arc<dyn Logger>,
        level: Level,
        bubble: bool,
    },
    Errorlog {
        level: Level,
    },
    Stderr {
        level: Level,
        bubble: bool,
    },
    Stdout {
        level: Level,
        bubble: bool,
    },
    Registered {
        write: Arc<RecordHandler>,
        level: Level,
        bubble: bool,
    },
    Buffered(Buffer),
    Filtered {
        writer: super::writer::Writer,
        directive: crate::config::LogLevel,
        targets: Option<tracing_subscriber::filter::Targets>,
        handler: Arc<Handler>,
    },
    Null(Level),
    IgnoreFailures(Handlers),
    Formatted {
        handler: Arc<Handler>,
        formatter: Arc<Formatter>,
    },
}

pub(super) struct Buffer {
    target: Arc<Handler>,
    action_level: Level,
    stop_buffering: bool,
    state: Mutex<BufferState>,
}

struct BufferState {
    buffering: bool,
    records: Vec<BufferedRecord>,
}

type BufferedRecord = (LogRecord<'static>, Option<Arc<Formatter>>);

#[derive(Default)]
struct RecordText<'a> {
    message: OnceCell<Cow<'a, str>>,
    line: OnceCell<String>,
}

impl<'a> RecordText<'a> {
    fn message(&self, record: &'a LogRecord<'_>) -> &str {
        self.message.get_or_init(|| record.message())
    }

    fn line(&self, record: &'a LogRecord<'_>) -> &str {
        self.line
            .get_or_init(|| record.format_line(self.message(record)))
    }
}

impl Buffer {
    fn accept(
        &self,
        record: &LogRecord<'_>,
        formatter: Option<&Arc<Formatter>>,
    ) -> Option<Vec<BufferedRecord>> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !state.buffering {
            return None;
        }
        state.records.push((record.owned(), formatter.cloned()));
        if record.level < self.action_level {
            return Some(Vec::new());
        }
        state.buffering = !self.stop_buffering;
        Some(std::mem::take(&mut state.records))
    }
}

pub(super) struct FileOptions {
    pub path: PathBuf,
    pub permission: Option<u32>,
    pub locking: bool,
}

impl FileOptions {
    fn open(&self, path: &Path) -> io::Result<File> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        options.create(true);
        if cfg!(windows) && self.locking {
            options.write(true);
        } else {
            options.append(true);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(self.permission.unwrap_or(0o644));
        }
        let file = options.open(path)?;
        #[cfg(not(unix))]
        let _ = self.permission;
        #[cfg(unix)]
        if let Some(permission) = self.permission {
            use std::os::unix::fs::PermissionsExt as _;
            file.set_permissions(fs::Permissions::from_mode(permission))?;
        }
        Ok(file)
    }

    pub(super) fn write(
        &self,
        path: &Path,
        cached: &mut Option<File>,
        bytes: &[u8],
    ) -> io::Result<()> {
        let mut file = match cached.take() {
            Some(file) => file,
            None => self.open(path)?,
        };
        if self.locking {
            file.lock()?;
            #[cfg(windows)]
            {
                use std::io::{Seek as _, SeekFrom};
                // Windows cannot lock an append-only handle.
                file.seek(SeekFrom::End(0))?;
            }
        }
        file.write_all(bytes)?;
        if self.locking {
            file.unlock()?;
        }
        *cached = Some(file);
        Ok(())
    }
}

impl Handler {
    pub(super) fn flush(&self) -> io::Result<()> {
        match self {
            Self::File { file, .. } => {
                let mut file = file
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                file.as_mut().map_or(Ok(()), |file| file.flush())
            }
            Self::Rotating { file, .. } => file.flush(),
            Self::Stdout { .. } => io::stdout().flush(),
            Self::Stderr { .. } | Self::Errorlog { .. } => io::stderr().flush(),
            Self::Filtered {
                writer, handler, ..
            } => writer.drain().and(handler.flush()),
            Self::Formatted { handler, .. } => handler.flush(),
            // 未触发的告警缓冲区不是待写队列。
            Self::Buffered(buffer) => buffer.target.flush(),
            Self::IgnoreFailures(handlers) => {
                for handler in handlers.iter() {
                    let _ = handler.flush();
                }
                Ok(())
            }
            Self::Custom { .. } | Self::Registered { .. } | Self::Null(_) => Ok(()),
        }
    }

    fn accepts(&self, level: Level) -> bool {
        match self {
            Self::File { level: minimum, .. }
            | Self::Rotating { level: minimum, .. }
            | Self::Custom { level: minimum, .. }
            | Self::Errorlog { level: minimum }
            | Self::Stderr { level: minimum, .. }
            | Self::Stdout { level: minimum, .. }
            | Self::Registered { level: minimum, .. }
            | Self::Null(minimum) => level >= *minimum,
            Self::Buffered(_) => true,
            Self::IgnoreFailures(handlers) => accepts(handlers, level),
            Self::Filtered { handler, .. } => handler.accepts(level),
            Self::Formatted { handler, .. } => handler.accepts(level),
        }
    }

    pub(super) fn buffered(self, action_level: Level, stop_buffering: bool) -> Self {
        Self::Buffered(Buffer {
            target: Arc::new(self),
            action_level,
            stop_buffering,
            state: Mutex::new(BufferState {
                buffering: true,
                records: Vec::new(),
            }),
        })
    }

    pub fn file(
        path: PathBuf,
        permission: Option<u32>,
        locking: bool,
        level: Level,
        bubble: bool,
    ) -> Self {
        Self::File {
            options: FileOptions {
                path,
                permission,
                locking,
            },
            file: Mutex::default(),
            level,
            bubble,
        }
    }

    pub(super) fn write_line(&self, at: jiff::Timestamp, bytes: &[u8]) -> io::Result<()> {
        match self {
            Self::File { options, file, .. } => {
                let mut file = file
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                options.write(&options.path, &mut file, bytes)
            }
            Self::Rotating { file, .. } => {
                file.write(at.to_zoned(jiff::tz::TimeZone::UTC).date(), bytes)
            }
            Self::Stdout { .. } => io::stdout().lock().write_all(bytes),
            Self::Stderr { .. } => io::stderr().lock().write_all(bytes),
            Self::Errorlog { .. } => {
                let mut stderr = io::stderr().lock();
                stderr.write_all(bytes)?;
                stderr.write_all(b"\n")
            }
            _ => Err(io::Error::other("日志处理器不支持文本写入")),
        }
    }

    fn write<'a>(
        self: &Arc<Self>,
        record: &'a LogRecord<'_>,
        text: &RecordText<'a>,
        formatter: Option<&Arc<Formatter>>,
        writer: Option<&super::writer::Writer>,
    ) -> io::Result<bool> {
        let level = record.level;
        let output = || match formatter {
            Some(formatter) => formatter(record).map(Cow::Owned).map_err(io::Error::other),
            None => Ok(Cow::Borrowed(text.line(record))),
        };
        let write_line = || {
            let line = output()?;
            if let Some(writer) = writer.filter(|_| record.matched_filter.is_some()) {
                writer.write(self.clone(), record.at, line.into_owned())
            } else {
                self.write_line(record.at, line.as_bytes())
            }
        };
        match self.as_ref() {
            Self::File {
                level: minimum,
                bubble,
                ..
            }
            | Self::Rotating {
                level: minimum,
                bubble,
                ..
            }
            | Self::Stderr {
                level: minimum,
                bubble,
            }
            | Self::Stdout {
                level: minimum,
                bubble,
            } if level >= *minimum => {
                write_line()?;
                Ok(!bubble)
            }
            Self::Errorlog { level: minimum } if level >= *minimum => {
                write_line()?;
                Ok(false)
            }
            Self::Custom {
                logger,
                level: minimum,
                bubble,
            } if level >= *minimum => {
                let message = text.message(record);
                let result = match &record.exception {
                    Some(error) => logger.log_with_exception(
                        level,
                        message,
                        &record.context,
                        Some(&record.extra),
                        error,
                    ),
                    None => logger.log_with_context(level, message, &record.context, &record.extra),
                };
                result.map_err(io::Error::other)?;
                Ok(!bubble)
            }
            Self::Registered {
                write,
                level: minimum,
                bubble,
            } if level >= *minimum => {
                write(record, &output()?).map_err(io::Error::other)?;
                Ok(!bubble)
            }
            Self::Buffered(buffer) => {
                if let Some(batch) = buffer.accept(record, formatter) {
                    for (record, formatter) in batch {
                        buffer.target.write(
                            &record,
                            &RecordText::default(),
                            formatter.as_ref(),
                            writer,
                        )?;
                    }
                } else {
                    buffer.target.write(record, text, formatter, writer)?;
                }
                Ok(false)
            }
            Self::Filtered {
                directive,
                targets,
                handler,
                writer,
            } => {
                // 同一指令已在活跃 span 中匹配，静态目标表无法重放动态选择器。
                if let Some(filters) = &record.matched_filter {
                    if filters.iter().any(|rule| rule.as_ref() == directive) {
                        return handler.write(record, text, formatter, Some(writer));
                    }
                    return Ok(false);
                }
                let Some(targets) = targets else {
                    return handler.write(record, text, formatter, Some(writer));
                };
                let target = record
                    .context
                    .get("target")
                    .and_then(|v| v.as_str())
                    .unwrap_or(record.channel.as_ref());
                let severity = match level {
                    Level::Debug
                        if record.context.get("tracing.level").and_then(|v| v.as_str())
                            == Some("TRACE") =>
                    {
                        tracing::Level::TRACE
                    }
                    Level::Debug => tracing::Level::DEBUG,
                    Level::Info | Level::Notice => tracing::Level::INFO,
                    Level::Warning => tracing::Level::WARN,
                    _ => tracing::Level::ERROR,
                };
                if targets.would_enable(target, &severity) {
                    handler.write(record, text, formatter, Some(writer))
                } else {
                    Ok(false)
                }
            }
            Self::Null(minimum) => Ok(level >= *minimum),
            Self::IgnoreFailures(handlers) => {
                for handler in handlers.iter() {
                    let _ = handler.write(record, text, formatter, writer);
                }
                Ok(false)
            }
            Self::Formatted {
                handler,
                formatter: default,
            } => handler.write(record, text, formatter.or(Some(default)), writer),
            _ => Ok(false),
        }
    }
}

pub(super) fn accepts(handlers: &[Arc<Handler>], level: Level) -> bool {
    handlers.iter().any(|handler| handler.accepts(level))
}

pub(super) fn write(handlers: &[Arc<Handler>], record: &LogRecord<'_>) -> io::Result<()> {
    let text = RecordText::default();
    let mut result = Ok(());
    for handler in handlers {
        match handler.write(record, &text, None, None) {
            Ok(true) => break,
            Ok(false) => {}
            Err(error)
                if record.matched_filter.is_some() && error.kind() == io::ErrorKind::WouldBlock =>
            {
                result = result.and(Err(error));
            }
            Err(error) => return Err(error),
        }
    }
    result
}
