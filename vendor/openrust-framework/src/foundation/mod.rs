//! Application assembly and lifecycle.

mod application;
pub mod auth;
pub(crate) mod background;
pub mod bootstrap;
mod bootstrap_error;
#[cfg(feature = "sqs")]
pub mod cloud;
pub mod configuration;
pub mod console;
mod dev_commands;
mod entry;
mod logging;
pub use logging::{LogGuard, LogLayers, LoggingError};
mod environment_detector;
pub(crate) use environment_detector::console_environment;
pub mod events;
pub mod exceptions;
pub mod http;
mod inspiring;
mod locale;
pub mod maintenance;
pub mod observability;
mod package_manifest;
pub(crate) mod paths;
mod precognition;
mod provider_repository;
pub mod providers;
mod runner;
mod runner_pattern;
pub mod starter;
pub mod support;
pub mod vite;

pub use application::Application;
#[doc(hidden)]
pub use application::ScopeCallback;
pub use bootstrap_error::BootstrapError;
pub use bootstrap_error::BootstrapError as StartupError;
pub use configuration::ApplicationBuilder;
pub use dev_commands::{DevCommand, DevCommandMode, DevCommands, DevProcess};
pub(crate) use entry::console_exit_code;
pub use entry::run_application;
pub use inspiring::Inspiring;
pub use maintenance::MaintenanceModeManager;
pub use package_manifest::{DiscoveredPackage, PackageManifest};
pub use paths::Paths;
pub use precognition::Precognition;
pub use providers::{ProviderRegistrar, Providers};
pub use runner::{Runner, RunnerContext, RunningService, RuntimeResult, wait_for_shutdown};
pub use vite::Vite;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    Server,
    Worker {
        connection: String,
        queues: Vec<String>,
    },
    Command(String),
}

impl Host {
    pub const fn is_server(&self) -> bool {
        matches!(self, Self::Server)
    }
    pub const fn is_worker(&self) -> bool {
        matches!(self, Self::Worker { .. })
    }
    pub const fn is_command(&self) -> bool {
        matches!(self, Self::Command(_))
    }
}

pub fn host() -> Option<Host> {
    use crate::contracts::container::Container as _;
    crate::support::facades::current_container()?
        .make::<crate::task::ticks::Registry>()
        .ok()?
        .host()
        .cloned()
}
