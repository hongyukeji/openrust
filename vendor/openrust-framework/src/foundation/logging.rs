use std::{fmt, sync::Arc};

use tracing_log::{AsLog, AsTrace};
use tracing_subscriber::{Layer, Registry, layer::SubscriberExt};

use super::Application;
use crate::{
    contracts::{container::Container as _, foundation::Application as _},
    log::LogManager,
};

mod channel;
#[cfg(feature = "opentelemetry")]
mod telemetry;
#[cfg(feature = "opentelemetry")]
use opentelemetry_sdk::trace::SdkTracerProvider;

struct LogBridge;

impl log::Log for LogBridge {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        // SQLx 可能只探测级别而不发事件，不能在这里触发各层的事件过滤。
        metadata.level().as_trace() <= tracing::level_filters::LevelFilter::current()
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let _ = tracing_log::format_trace(record);
        }
    }

    fn flush(&self) {}
}

/// 依次收集扩展和应用注册的 tracing 层。
#[derive(Default)]
pub struct LogLayers {
    layers: Vec<Box<dyn Layer<Registry> + Send + Sync>>,
    #[cfg(feature = "opentelemetry")]
    tracer_provider: Option<SdkTracerProvider>,
}

impl LogLayers {
    #[cfg(feature = "opentelemetry")]
    pub fn tracer_provider(&mut self, provider: SdkTracerProvider) -> &mut Self {
        self.tracer_provider = Some(provider);
        self
    }

    fn is_empty(&self) -> bool {
        #[cfg(feature = "opentelemetry")]
        if self.tracer_provider.is_some() {
            return false;
        }
        self.layers.is_empty()
    }

    pub fn layer<L: Layer<Registry> + Send + Sync + 'static>(&mut self, layer: L) -> &mut Self {
        self.layers.push(Box::new(layer));
        self
    }
}

impl fmt::Debug for LogLayers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogLayers")
            .field("layers", &self.layers.len())
            .finish()
    }
}

#[derive(Debug)]
pub enum LoggingError {
    AlreadyInstalled,
    InvalidFilter(crate::config::InvalidLogLevel),
    #[cfg(feature = "opentelemetry")]
    OpenTelemetry,
}

impl fmt::Display for LoggingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInstalled => f.write_str("进程已安装 tracing 订阅器"),
            Self::InvalidFilter(error) => fmt::Display::fmt(error, f),
            #[cfg(feature = "opentelemetry")]
            Self::OpenTelemetry => f.write_str("无法初始化 OpenTelemetry 追踪导出器"),
        }
    }
}

impl std::error::Error for LoggingError {}

#[must_use]
pub struct LogGuard {
    _dispatch: tracing::Dispatch,
    manager: Option<Arc<LogManager>>,
    #[cfg(feature = "opentelemetry")]
    tracer_provider: Option<SdkTracerProvider>,
}

impl fmt::Debug for LogGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogGuard").finish_non_exhaustive()
    }
}

impl LogGuard {
    pub fn flush(&self) -> crate::log::LogResult<()> {
        #[cfg(feature = "opentelemetry")]
        let export = self.tracer_provider.as_ref().map_or(Ok(()), |provider| {
            provider
                .force_flush()
                .map_err(|error| crate::log::LogError::WriteFailed(Box::new(error)))
        });
        let result = self
            .manager
            .as_ref()
            .map_or(Ok(()), |manager| manager.flush());
        #[cfg(feature = "opentelemetry")]
        return export.and(result);
        #[cfg(not(feature = "opentelemetry"))]
        result
    }
}

impl Drop for LogGuard {
    fn drop(&mut self) {
        #[cfg(feature = "opentelemetry")]
        if let Some(provider) = self.tracer_provider.take() {
            telemetry::shutdown(provider);
        }
        if let Err(error) = self.flush() {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr(), "日志刷新失败：{error}");
        }
    }
}

impl Application {
    pub(crate) fn register_log_layers(&self, layers: LogLayers) -> Result<(), LoggingError> {
        let mut slot = self.shared.log_layers.lock().expect("日志层注册锁中毒");
        let pending = slot.as_mut().ok_or(LoggingError::AlreadyInstalled)?;
        pending.layers.extend(layers.layers);
        #[cfg(feature = "opentelemetry")]
        if let Some(provider) = layers.tracer_provider {
            pending.tracer_provider(provider);
        }
        Ok(())
    }

    /// 嵌入式应用在注册完成后显式安装；全局订阅器在进程内只能安装一次。
    pub fn init_logging(&self) -> Result<LogGuard, LoggingError> {
        let manager = self.container().make::<LogManager>().ok();
        self.install_layers(manager, false)?
            .ok_or(LoggingError::AlreadyInstalled)
    }

    fn install_layers(
        &self,
        manager: Option<Arc<LogManager>>,
        automatic: bool,
    ) -> Result<Option<LogGuard>, LoggingError> {
        let config = self.config().ok();
        #[cfg(feature = "opentelemetry")]
        let settings = config
            .as_ref()
            .and_then(|config| config.get("opentelemetry"));
        let slot = self.shared.log_layers.lock().expect("日志层注册锁中毒");
        let optional = automatic && slot.as_ref().is_none_or(LogLayers::is_empty);
        #[cfg(feature = "opentelemetry")]
        let optional = optional && !settings.as_ref().is_some_and(|s| s["endpoint"].is_string());
        if optional && (slot.is_none() || manager.is_none()) {
            return Ok(None);
        }
        drop(slot);
        let level = config
            .as_ref()
            .and_then(|config| config.get("logging.level"))
            .map(|value| {
                value
                    .as_str()
                    .unwrap_or_default()
                    .parse::<crate::config::LogLevel>()
            })
            .unwrap_or_else(|| "debug".parse())
            .map_err(LoggingError::InvalidFilter)?;
        let mut slot = self.shared.log_layers.lock().expect("日志层注册锁中毒");
        let mut pending = slot.take().ok_or(LoggingError::AlreadyInstalled)?;
        drop(slot);
        #[cfg(feature = "opentelemetry")]
        if pending.tracer_provider.is_none()
            && let Some(settings) = settings
        {
            let settings =
                serde_json::from_value(settings).map_err(|_| LoggingError::OpenTelemetry)?;
            let name = config
                .as_ref()
                .and_then(|config| config.get("app.name"))
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "OpenRust".into());
            pending.tracer_provider = telemetry::exporter(settings, name)?;
        }
        #[cfg(feature = "opentelemetry")]
        if let Some(provider) = &pending.tracer_provider {
            pending.layers.push(telemetry::layer(provider, &level));
        }
        if let Some(manager) = &manager {
            let channel = channel::Channel::new(manager, level);
            pending.layers.insert(0, Box::new(channel));
        }
        let dispatch = tracing::Dispatch::new(tracing_subscriber::registry().with(pending.layers));
        if tracing::dispatcher::set_global_default(dispatch.clone()).is_err() {
            return if optional {
                Ok(None)
            } else {
                Err(LoggingError::AlreadyInstalled)
            };
        }
        if log::set_logger(&LogBridge).is_ok() {
            log::set_max_level(tracing::level_filters::LevelFilter::current().as_log());
        }
        Ok(Some(LogGuard {
            _dispatch: dispatch,
            manager,
            #[cfg(feature = "opentelemetry")]
            tracer_provider: pending.tracer_provider,
        }))
    }

    pub(super) fn install_process_logging(&self) -> Result<(), LoggingError> {
        let manager = self.container().make::<LogManager>().ok();
        if let Some(guard) = self.install_layers(manager, true)? {
            let _ = self.shared.log_guard.set(guard);
        }
        Ok(())
    }
}
