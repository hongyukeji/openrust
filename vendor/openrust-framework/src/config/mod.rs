//! Environment snapshot and application configuration repository.

pub(crate) mod cache;
pub mod database;
mod environment;
mod environment_file;
mod error;
pub mod features;
mod key;
pub(crate) mod macros;
pub use macros::{ConfigMacro, ConfigMacroArguments, ConfigMacroOutput, ConfigMacroRegistry};
pub(crate) mod typed;
pub use key::ConfigKey;
mod repository;
mod section;
pub mod social;
pub mod workflow;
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
pub use serde_json::Value;

pub(crate) const CLOUD_ENV: &str = "LARAVEL_CLOUD";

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
