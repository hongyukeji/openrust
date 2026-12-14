//! Application log channels and structured records.

macro_rules! log_methods {
    ($($receiver:ident)?) => {
        log_methods!(@method emergency, Emergency $(, $receiver)?);
        log_methods!(@method alert, Alert $(, $receiver)?);
        log_methods!(@method critical, Critical $(, $receiver)?);
        log_methods!(@method error, Error $(, $receiver)?);
        log_methods!(@method warning, Warning $(, $receiver)?);
        log_methods!(@method notice, Notice $(, $receiver)?);
        log_methods!(@method info, Info $(, $receiver)?);
        log_methods!(@method debug, Debug $(, $receiver)?);
    };
    (@method $method:ident, $level:ident, $receiver:ident) => {
        pub fn $method(&$receiver, message: &str, context: &LogContext) -> LogResult<()> {
            $receiver.log(Level::$level, message, context)
        }
    };
    (@method $method:ident, $level:ident) => {
        pub fn $method(message: &str, context: &LogContext) -> LogResult<()> {
            Self::log(Level::$level, message, context)
        }
    };
}

pub(crate) mod browser;
pub mod formatters;
pub use browser::BrowserConsoleHandler;
mod facade;
pub(crate) mod json;
pub mod processors;
mod rotating;
mod sink;
mod writer;
mod slack;
mod syslog;
mod syslog_udp;
mod webhook;
pub use facade::Log;
pub use sink::{FormattableHandler, RecordHandler};

pub mod context;
pub mod events;
mod log_manager;
mod log_service_provider;
mod logger;

pub use log_manager::{LogManager, StackChannel};
pub use log_service_provider::LogServiceProvider;
pub use logger::{Formatter, HandlerRef, LogRecord, Logger, NativeLogger, Processor};

/// Severity levels in the application logging contract.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Level {
    Debug,
    Info,
    Notice,
    Warning,
    Error,
    Critical,
    Alert,
    Emergency,
}

impl Level {
    fn parse(value: &str) -> LogResult<Self> {
        match value.to_ascii_lowercase().as_str() {
            "debug" => Ok(Self::Debug),
            "info" => Ok(Self::Info),
            "notice" => Ok(Self::Notice),
            "warn" | "warning" => Ok(Self::Warning),
            "error" => Ok(Self::Error),
            "critical" => Ok(Self::Critical),
            "alert" => Ok(Self::Alert),
            "emergency" => Ok(Self::Emergency),
            _ => Err(LogError::InvalidConfiguration),
        }
    }

    const fn code(self) -> u16 {
        match self {
            Self::Debug => 100,
            Self::Info => 200,
            Self::Notice => 250,
            Self::Warning => 300,
            Self::Error => 400,
            Self::Critical => 500,
            Self::Alert => 550,
            Self::Emergency => 600,
        }
    }
    const fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Notice => "NOTICE",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Critical => "CRITICAL",
            Self::Alert => "ALERT",
            Self::Emergency => "EMERGENCY",
        }
    }
}

/// Structured values attached to a log record.
pub type LogContext = serde_json::Map<String, serde_json::Value>;

pub type LogResult<T> = Result<T, LogError>;

#[derive(Debug)]
#[non_exhaustive]
pub enum LogError {
    UnknownChannel(String),
    InvalidConfiguration,
    CyclicStack,
    FactoryFailed,
    Unavailable(crate::contracts::container::BindingResolutionError),
    WriteFailed(Box<dyn std::error::Error + Send + Sync>),
}

impl LogError {
    fn write(error: std::io::Error) -> Self {
        Self::WriteFailed(Box::new(error))
    }
}

impl std::fmt::Display for LogError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::UnknownChannel(_) => "log channel is not defined",
            Self::InvalidConfiguration => "invalid log channel configuration",
            Self::FactoryFailed => "custom log channel factory failed",
            Self::CyclicStack => "cyclic or excessively deep log stack",
            Self::Unavailable(_) => "application log manager is unavailable",
            Self::WriteFailed(_) => "unable to write the log record",
        })
    }
}

impl std::error::Error for LogError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable(error) => Some(error),
            Self::WriteFailed(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}

mod channel_context;

impl From<crate::contracts::container::BindingResolutionError> for LogError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}

impl From<std::io::Error> for LogError {
    fn from(source: std::io::Error) -> Self {
        Self::write(source)
    }
}
