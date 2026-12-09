use std::{error::Error, fmt};

use crate::{broadcasting::BroadcastException, config::ConfigError};

/// An invalid route registration or middleware reference.
#[derive(Debug)]
#[non_exhaustive]
pub enum RoutingError {
    NoRegistrationScope,
    ExtensionRegistration {
        source: Box<dyn Error + Send + Sync>,
    },
    RegistrationBorrowed,
    ContainerFailed {
        source: crate::contracts::container::BindingResolutionError,
    },
    BroadcastRegistration {
        source: BroadcastException,
    },
    InvalidUri {
        uri: String,
    },
    InvalidRedirectTarget {
        uri: String,
        target: String,
        reason: String,
    },
    EmptyStaticDirectory,
    ConflictingStorageRoute {
        uri: String,
    },
    DuplicateRoute {
        method: String,
        uri: String,
        domain: Option<String>,
        first: &'static std::panic::Location<'static>,
        second: &'static std::panic::Location<'static>,
    },
    ConflictingRouteShape {
        first_uri: String,
        second_uri: String,
        domain: Option<String>,
        first: &'static std::panic::Location<'static>,
        second: &'static std::panic::Location<'static>,
    },
    ConflictingHealthRoute {
        uri: String,
    },
    StaticMountConfiguration {
        source: ConfigError,
    },
    MissingMethods,
    UnsupportedMethod {
        method: crate::http::Method,
    },
    MissingResourceAction {
        resource: String,
        action: &'static str,
    },
    SingletonResourceIndex {
        resource: String,
    },
    UnknownResourceSegment {
        resource: String,
        segment: String,
    },
    InvalidAction,
    UnknownRouteParameter {
        name: String,
        uri: String,
    },
    InvalidConstraint {
        parameter: String,
        expression: String,
    },
    InvalidRoutePattern {
        uri: String,
        source: regex::Error,
    },
    InvalidPcreRoutePattern {
        uri: String,
        source: pcre2::Error,
    },
    UnknownMiddleware {
        name: String,
    },
    MiddlewareGroupCycle {
        name: String,
    },
}

impl fmt::Display for RoutingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedMethod { method } => write!(f, "路由不支持 HTTP 方法 {method}"),
            Self::ExtensionRegistration { source } => write!(f, "路由扩展注册失败：{source}"),
            Self::ContainerFailed { .. } => {
                f.write_str("service container failed during route registration")
            }
            Self::NoRegistrationScope => f.write_str("no active route registration scope"),
            Self::RegistrationBorrowed => {
                f.write_str("use the router provided to the route group callback")
            }
            Self::BroadcastRegistration { source } => {
                write!(f, "broadcast channel registration failed: {source}")
            }
            Self::InvalidUri { uri } => write!(f, "invalid route URI {uri:?}"),
            Self::InvalidRedirectTarget {
                uri,
                target,
                reason,
            } => {
                write!(f, "路由 `{uri}` 重定向到 `{target}` 失败：{reason}")
            }
            Self::ConflictingStorageRoute { uri } => {
                write!(f, "multiple served disks share {uri:?}")
            }
            Self::DuplicateRoute {
                method,
                uri,
                domain,
                first,
                second,
            } => {
                write!(f, "重复注册路由 {method} {uri:?}")?;
                if let Some(domain) = domain {
                    write!(f, "（域名 {domain:?}）")?;
                }
                write!(f, "，注册位置为 {first} 和 {second}")
            }
            Self::ConflictingRouteShape {
                first_uri,
                second_uri,
                domain,
                first,
                second,
            } => {
                write!(f, "路由 {first_uri:?} 和 {second_uri:?} 匹配同一路径形状")?;
                if let Some(domain) = domain {
                    write!(f, "（域名 {domain:?}）")?;
                }
                write!(f, "，注册位置为 {first} 和 {second}")
            }
            Self::ConflictingHealthRoute { uri } => {
                write!(
                    f,
                    "健康检查与已注册的 GET 或 HEAD 路由使用了相同路径 {uri:?}"
                )
            }
            Self::EmptyStaticDirectory => f.write_str("a static mount requires a directory"),
            Self::StaticMountConfiguration { source } => source.fmt(f),
            Self::InvalidConstraint {
                parameter,
                expression,
            } => {
                write!(
                    f,
                    "invalid route constraint {expression:?} for parameter {parameter:?}"
                )
            }
            Self::InvalidRoutePattern { uri, source } => {
                write!(f, "invalid pattern for route {uri:?}: {source}")
            }
            Self::InvalidPcreRoutePattern { uri, source } => {
                write!(f, "invalid PCRE pattern for route {uri:?}: {source}")
            }
            Self::UnknownRouteParameter { name, uri } => {
                write!(f, "unknown parameter {name:?} on route {uri:?}")
            }
            Self::InvalidAction => f.write_str("invalid route action identifier"),
            Self::MissingMethods => f.write_str("a route requires at least one HTTP method"),
            Self::MissingResourceAction { resource, action } => {
                write!(f, "resource {resource:?} has no {action} action")
            }
            Self::SingletonResourceIndex { resource } => {
                write!(f, "单例资源 {resource:?} 不能登记 index 动作")
            }
            Self::UnknownResourceSegment { resource, segment } => {
                write!(f, "资源 {resource:?} 没有路径段 {segment:?}")
            }
            Self::UnknownMiddleware { name } => write!(f, "unknown middleware {name:?}"),
            Self::MiddlewareGroupCycle { name } => write!(f, "middleware group cycle at {name:?}"),
        }
    }
}

impl Error for RoutingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::ExtensionRegistration { source } => Some(source.as_ref()),
            Self::ContainerFailed { source } => Some(source),
            Self::InvalidRoutePattern { source, .. } => Some(source),
            Self::InvalidPcreRoutePattern { source, .. } => Some(source),
            Self::BroadcastRegistration { source } => Some(source),
            Self::StaticMountConfiguration { source } => Some(source),
            _ => None,
        }
    }
}

impl From<crate::contracts::container::BindingResolutionError> for RoutingError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::ContainerFailed { source }
    }
}
