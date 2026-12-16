use std::{error::Error, fmt, io, path::PathBuf};

use crate::contracts::container::BindingResolutionError;

/// A configuration failure without the original configuration value.
#[derive(Debug)]
#[non_exhaustive]
pub enum ConfigError {
    Unavailable(BindingResolutionError),
    InvalidKey {
        key: String,
    },
    InvalidType {
        key: String,
        expected: &'static str,
    },
    ProviderConfiguration {
        name: &'static str,
        source: Box<dyn Error + Send + Sync>,
    },
    UnknownMacro(String),
    DuplicateSection(&'static str),
    MissingEnvironment(&'static str),
    MacroType {
        name: String,
        expected: &'static str,
        actual: &'static str,
    },
    MacroContextUnavailable,
    TestKeyGeneration(crate::encryption::EncryptException),
    InvalidEnvironmentName,
    InvalidEnvironmentFile {
        path: PathBuf,
    },
    InvalidCache {
        path: PathBuf,
    },
    ReadFailed {
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(source) => write!(f, "configuration unavailable: {source}"),
            Self::InvalidKey { key } => write!(f, "invalid configuration key {key}"),
            Self::InvalidType { key, expected } => write!(f, "{key} must be {expected}"),
            Self::ProviderConfiguration { name, source } => {
                write!(f, "服务提供者 {name} 的配置失败：{source}")
            }
            Self::UnknownMacro(name) => write!(f, "配置宏 {name} 未注册"),
            Self::DuplicateSection(key) => write!(f, "配置段 {key} 重复声明"),
            Self::MissingEnvironment(key) => write!(f, "缺少必填环境变量 {key}"),
            Self::MacroType {
                name,
                expected,
                actual,
            } => write!(
                f,
                "配置宏 {name} 类型不匹配：需要 {expected}，实际 {actual}"
            ),
            Self::MacroContextUnavailable => f.write_str("配置宏需要应用上下文或独立仓储"),
            Self::TestKeyGeneration(_) => f.write_str("生成测试应用密钥失败"),
            Self::InvalidEnvironmentName => f.write_str("invalid environment name"),
            Self::InvalidEnvironmentFile { path } => {
                write!(f, "invalid environment file syntax in {}", path.display())
            }
            Self::InvalidCache { path } => {
                write!(f, "invalid configuration cache in {}", path.display())
            }
            Self::ReadFailed { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
        }
    }
}

impl Error for ConfigError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable(source) => Some(source),
            Self::ProviderConfiguration { source, .. } => Some(source.as_ref()),
            Self::TestKeyGeneration(source) => Some(source),
            Self::ReadFailed { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<BindingResolutionError> for ConfigError {
    fn from(error: BindingResolutionError) -> Self {
        Self::Unavailable(error)
    }
}
