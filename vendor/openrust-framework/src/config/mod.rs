//! Environment snapshot and application configuration repository.

pub mod broadcasting;
pub mod cache;
mod driver_settings;
pub use driver_settings::DriverSettings;
pub mod database;
mod environment;
mod environment_file;
mod error;
pub mod features;
pub mod filesystems;
mod key;
pub mod logging;
pub mod mail;
#[cfg(feature = "opentelemetry")]
pub mod opentelemetry;
pub mod queue;
pub mod redis;
pub use logging::{InvalidLogLevel, LogLevel};
pub(crate) mod macros;
pub use macros::{ConfigMacro, ConfigMacroArguments, ConfigMacroOutput, ConfigMacroRegistry};
pub(crate) mod typed;
pub use key::ConfigKey;
mod repository;
pub mod search;
mod section;
pub mod slack;
pub mod social;
pub mod workflow;

/// 仅跟踪当前路径上的节点，允许多个组合驱动共享后备节点。
pub(crate) fn dependency_cycle<'a>(
    edges: &std::collections::HashMap<&'a str, Vec<&'a str>>,
) -> Option<&'a str> {
    let mut visited = std::collections::HashSet::new();
    let mut active = std::collections::HashSet::new();
    let mut roots = edges.keys().copied().collect::<Vec<_>>();
    roots.sort_unstable();
    for root in roots {
        let mut stack = vec![(root, false)];
        while let Some((node, exiting)) = stack.pop() {
            if exiting {
                active.remove(node);
                visited.insert(node);
            } else if !visited.contains(node)
                && let Some(targets) = edges.get(node)
            {
                if !active.insert(node) {
                    return Some(node);
                }
                stack.push((node, true));
                stack.extend(targets.iter().rev().map(|&target| (target, false)));
            }
        }
    }
    None
}

#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::{Section, section};
pub(crate) use section::load_sections;
#[doc(hidden)]
pub use section::{
    __SectionRegistration, __read_section_duration, __read_section_env, __read_section_list,
    __serialize_section,
};
pub use section::{ConfigSection, Section};

pub use environment::Environment;
pub use environment::Environment as Env;
pub(crate) use environment::{EnvironmentOptions, EnvironmentSource};
pub(crate) use environment_file::render_environment;
pub use environment_file::{
    EnvironmentDocument, EnvironmentEditor, EnvironmentFile, EnvironmentFileError,
    EnvironmentPosition, EnvironmentWriteOptions,
};
pub use error::ConfigError;
pub(crate) use repository::LocaleOverrides;
pub use repository::Repository;
/// 启动回调共享的应用配置。
pub type Config = dyn crate::contracts::config::Repository;
pub use serde_json::Value;

pub(crate) const CLOUD_ENV: &str = "MANAGED_CLOUD";
pub(crate) const PLATFORM_CLOUD_ENV: &str = "LARAVEL_CLOUD";
pub(crate) const CLOUD_CONFIG: &str = "app.managed_cloud";

impl EnvironmentFile {
    /// 使用应用实际绑定的 env.file，不猜测环境名或重新搜索 .env。
    pub fn for_application(
        app: &crate::foundation::Application,
    ) -> Result<Self, EnvironmentFileError> {
        use crate::contracts::{container::Container as _, foundation::Application as _};
        let path = app
            .container()
            .get::<std::path::PathBuf>("env.file")
            .map_err(|_| EnvironmentFileError::Unbound)?;
        Self::open(path.as_ref())
    }
}
