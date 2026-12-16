//! Shared package resource installation under the application's source mutex.
use crate::{
    console::{ConsoleError, ConsoleFuture, Output},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
};
use std::{
    collections::BTreeMap,
    fs::File,
    path::Path,
    sync::{Arc, Mutex},
};

pub type InstallResources = for<'a> fn(
    &'a SourceInstallation<'a>,
    InstallationOptions<'a>,
    &'a mut Output,
) -> ConsoleFuture<'a, Result<(), ConsoleError>>;

#[derive(Clone, Copy)]
pub struct InstallationOptions<'a> {
    pub force: bool,
    pub extensions: &'a [String],
}

#[derive(Default)]
pub struct ExtensionInstallers(Mutex<BTreeMap<&'static str, InstallResources>>);
impl ExtensionInstallers {
    pub fn register(&self, name: &'static str, installer: InstallResources) {
        self.0
            .lock()
            .expect("extension installers lock")
            .insert(name, installer);
    }
    pub(crate) fn get(&self, name: &str) -> Option<InstallResources> {
        self.0
            .lock()
            .expect("extension installers lock")
            .get(name)
            .copied()
    }
}

/// Owns the same fail-fast source lock as the individual Artisan installers.
/// Package services receive this capability instead of acquiring nested locks.
pub struct SourceInstallation<'a> {
    app: &'a Application,
    _lock: File,
}
impl<'a> SourceInstallation<'a> {
    pub fn new(app: &'a Application) -> Result<Self, ConsoleError> {
        Ok(Self {
            app,
            _lock: super::source_edit::lock_manifest(app.base_path())?,
        })
    }
    pub(crate) fn from_lock(app: &'a Application, lock: File) -> Self {
        Self { app, _lock: lock }
    }
    pub(crate) fn into_lock(self) -> File {
        self._lock
    }
    pub fn application(&self) -> &Application {
        self.app
    }
    pub fn root(&self) -> &Path {
        self.app.base_path()
    }
    /// Wire an explicitly published `config/{name}.rs` with a `load(env)` entry.
    /// Uses the installation's existing source lock and preserves existing hooks.
    pub fn register_configuration(&self, name: &str) -> Result<(), ConsoleError> {
        Self::configuration(self.root(), name, None)
    }

    /// 仅在应用启用对应 Cargo 特性时编译发布的配置模块并读取其环境变量。
    pub fn register_optional_configuration(
        &self,
        name: &str,
        feature: &str,
    ) -> Result<(), ConsoleError> {
        Self::configuration(self.root(), name, Some(feature))
    }

    pub(super) fn configuration(
        root: &Path,
        name: &str,
        feature: Option<&str>,
    ) -> Result<(), ConsoleError> {
        if name.is_empty()
            || !name.bytes().enumerate().all(|(index, byte)| {
                byte == b'_' || byte.is_ascii_alphabetic() || (index > 0 && byte.is_ascii_digit())
            })
        {
            return Err(ConsoleError::new(
                "Configuration module must be a Rust identifier.",
            ));
        }
        let path = root.join("config/mod.rs");
        if !root.join(format!("config/{name}.rs")).is_file() {
            return Err(ConsoleError::new(format!(
                "Publish config/{name}.rs before registering its loader."
            )));
        }
        let source = super::source_edit::read(&path)?;
        let mut updated = source.clone();
        if let Some(feature) = feature {
            updated = super::source_edit::declare_module(&source, name, Some(feature))?;
        } else if !source.lines().any(|line| {
            [
                format!("mod {name};"),
                format!("pub mod {name};"),
                format!("pub(crate) mod {name};"),
            ]
            .iter()
            .any(|declaration| line.trim() == declaration)
        }) {
            updated = super::source_edit::insert_before(
                &updated,
                &path,
                &format!("mod {name};"),
                |line| line.trim() == "mod services;",
            )?;
        }
        let compact: String = source
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        if !compact.contains(&format!("(\"{name}\".")) {
            let entry = format!(r#"("{name}".to_owned(), {name}::load(env)?)"#);
            updated = if let Some(feature) = feature {
                super::source_edit::insert_before(
                    &updated,
                    &path,
                    &format!(
                        "openrust::register_extension!({feature:?}, {{ values.insert{entry}; }});"
                    ),
                    |line| line.trim() == "Ok(values)",
                )?
            } else {
                super::source_edit::insert_before(&updated, &path, &format!("{entry},"), |line| {
                    line.trim_start().starts_with("(\"services\".to_owned(),")
                })?
            };
        }
        super::source_edit::replace(&path, &source, &updated)
    }

    /// Register an explicitly installed application provider, preserving existing entries.
    pub fn register_provider(&self, qualified: &str) -> Result<(), ConsoleError> {
        self.register_provider_when(qualified, None, true)
    }

    /// 将按需安装的 Provider 绑定到应用 Cargo 特性，关闭特性时不留下悬空引用。
    pub fn register_optional_provider(
        &self,
        qualified: &str,
        feature: &str,
    ) -> Result<(), ConsoleError> {
        if feature.is_empty()
            || !feature
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(ConsoleError::new("Provider 的 Cargo 特性名称无效"));
        }
        self.register_provider_when(qualified, Some(feature), true)
    }

    /// 安装写入前检查Provider列表是否可安全装配，不修改源码。
    pub fn validate_optional_provider(
        &self,
        qualified: &str,
        feature: &str,
    ) -> Result<(), ConsoleError> {
        if feature.is_empty()
            || !feature
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(ConsoleError::new("Provider 的 Cargo 特性名称无效"));
        }
        self.register_provider_when(qualified, Some(feature), false)
    }

    fn register_provider_when(
        &self,
        qualified: &str,
        feature: Option<&str>,
        write: bool,
    ) -> Result<(), ConsoleError> {
        if qualified.split("::").any(|part| {
            part.is_empty()
                || !part.bytes().enumerate().all(|(index, byte)| {
                    byte == b'_'
                        || byte.is_ascii_alphabetic()
                        || (index > 0 && byte.is_ascii_digit())
                })
        }) {
            return Err(ConsoleError::new(
                "Provider path must contain Rust identifiers.",
            ));
        }
        let path = self.root().join("bootstrap/providers.rs");
        let previous = super::source_edit::read(&path)?;
        let compact: String = previous
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        if compact.contains(&format!("Box::new({qualified})"))
            || compact.contains(&format!("Box::new({qualified},)"))
        {
            return Ok(());
        }
        let registration = match feature {
            Some(feature) => format!("@ \"{feature}\" => Box::new({qualified}),"),
            None => format!("Box::new({qualified}),"),
        };
        let updated =
            super::provider_make_command::append_registration(&previous, &path, &registration)?;
        if write {
            super::source_edit::replace(&path, &previous, &updated)?;
        }
        Ok(())
    }

    pub async fn publish(
        &self,
        tag: &str,
        force: bool,
        output: &mut Output,
    ) -> Result<(), ConsoleError> {
        super::vendor_publish_command::publish_installation(self.app, tag, force, output).await
    }
}

pub(super) fn bind(application: &Arc<super::super::application::ApplicationState>) {
    application
        .container
        .instance(Arc::new(ExtensionInstallers::default()))
        .expect("extension installers initially unbound");
}
