use std::{any::TypeId, error::Error, fmt, io, path::PathBuf};

use crate::{config::ConfigError, console::ConsoleError, routing::RoutingError};

/// A failure while creating or booting the application.
#[derive(Debug)]
#[non_exhaustive]
pub enum BootstrapError {
    ExecutablePathUnavailable {
        source: io::Error,
    },
    InvalidBasePath {
        path: PathBuf,
        source: io::Error,
    },
    ContainerFailed {
        source: crate::contracts::container::BindingResolutionError,
    },
    ConfigurationFailed {
        source: ConfigError,
    },
    LocalizationFailed {
        source: crate::localization::TranslationError,
    },
    RoutingFailed {
        source: RoutingError,
    },
    AuthenticationFailed {
        problems: Vec<String>,
    },
    GrpcRegistrationFailed {
        source: Box<dyn Error + Send + Sync>,
    },
    CommandRegistrationFailed {
        source: ConsoleError,
    },
    ServiceDiscoveryFailed {
        source: Box<dyn Error + Send + Sync>,
    },
    SeedOnceWithoutRefresh,
    Seeders(String),
    Ticks(String),
    Schedule(String),
    Migrations(String),
    Env(ConfigError),
    RefreshDatabase(String),
    Queue(String),
    Workflow(String),
    Search(String),
    Cache(String),
    Session(String),
    Mail(String),
    Sms(String),
    Broadcast(String),
    Hashing(String),
    Features(String),
    ProviderRegistrationFailed {
        provider: TypeId,
        name: &'static str,
        source: Box<dyn Error + Send + Sync>,
    },
    ProviderBootFailed {
        provider: TypeId,
        name: &'static str,
        source: Box<dyn Error + Send + Sync>,
    },
    LifecycleFailed {
        source: Box<dyn Error + Send + Sync>,
    },
    PreviousBootFailed,
}

impl fmt::Display for BootstrapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExecutablePathUnavailable { source } => {
                write!(
                    f,
                    "cannot determine the application executable directory: {source}"
                )
            }
            Self::InvalidBasePath { path, source } => {
                write!(f, "invalid application root {}: {source}", path.display())
            }
            Self::ContainerFailed { .. } => f.write_str("service container failed"),
            Self::ConfigurationFailed { source } => write!(f, "configuration failed: {source}"),
            Self::LocalizationFailed { source } => write!(f, "无法加载应用词条：{source}"),
            Self::RoutingFailed { source } => write!(f, "route registration failed: {source}"),
            Self::AuthenticationFailed { problems } => {
                write!(f, "认证页面配置有误：{}", problems.join("；"))
            }
            Self::GrpcRegistrationFailed { .. } => f.write_str("gRPC service registration failed"),
            Self::CommandRegistrationFailed { source } => {
                write!(f, "command registration failed: {source}")
            }
            Self::ServiceDiscoveryFailed { source } => write!(f, "服务工厂发现失败：{source}"),
            Self::SeedOnceWithoutRefresh => f.write_str("seed_once 需要启用 refresh_database"),
            Self::Seeders(message) => write!(f, "播种配置无效：{message}"),
            Self::Ticks(message) => write!(f, "周期任务配置无效：{message}"),
            Self::Schedule(message) => write!(f, "调度配置无效：{message}"),
            Self::Migrations(message) => write!(f, "迁移配置无效：{message}"),
            Self::Env(source) => write!(f, "应用环境配置无效：{source}"),
            Self::RefreshDatabase(name) => {
                write!(f, "refresh_database 仅用于测试环境，当前环境为 {name}")
            }
            Self::Queue(message) => write!(f, "队列配置无效：{message}"),
            Self::Workflow(message) => write!(f, "工作流配置无效：{message}"),
            Self::Search(message) => write!(f, "搜索配置无效：{message}"),
            Self::Cache(message) => write!(f, "缓存配置无效：{message}"),
            Self::Session(message) => write!(f, "会话配置无效：{message}"),
            Self::Mail(message) => write!(f, "邮件配置无效：{message}"),
            Self::Sms(message) => write!(f, "短信配置无效：{message}"),
            Self::Broadcast(message) => write!(f, "广播配置无效：{message}"),
            Self::Hashing(message) => write!(f, "密码哈希配置无效：{message}"),
            Self::Features(message) => write!(f, "功能开关配置无效：{message}"),
            Self::ProviderRegistrationFailed { name, source, .. } => {
                write!(f, "provider {name} failed during register: {source}")
            }
            Self::ProviderBootFailed { name, source, .. } => {
                write!(f, "provider {name} failed during boot: {source}")
            }
            Self::LifecycleFailed { source } => write!(f, "应用生命周期回调失败：{source}"),
            Self::PreviousBootFailed => f.write_str("application startup failed previously"),
        }
    }
}

impl Error for BootstrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ExecutablePathUnavailable { source } => Some(source),
            Self::InvalidBasePath { source, .. } => Some(source),
            Self::ContainerFailed { source } => Some(source),
            Self::ConfigurationFailed { source } | Self::Env(source) => Some(source),
            Self::LocalizationFailed { source } => Some(source),
            Self::RoutingFailed { source } => Some(source),
            Self::CommandRegistrationFailed { source } => Some(source),
            Self::LifecycleFailed { source }
            | Self::ServiceDiscoveryFailed { source }
            | Self::ProviderRegistrationFailed { source, .. }
            | Self::GrpcRegistrationFailed { source }
            | Self::ProviderBootFailed { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

impl From<crate::contracts::container::BindingResolutionError> for BootstrapError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::ContainerFailed { source }
    }
}

impl From<ConfigError> for BootstrapError {
    fn from(source: ConfigError) -> Self {
        Self::ConfigurationFailed { source }
    }
}

impl From<RoutingError> for BootstrapError {
    fn from(source: RoutingError) -> Self {
        Self::RoutingFailed { source }
    }
}
