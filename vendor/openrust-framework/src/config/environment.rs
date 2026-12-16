use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Weak,
};

use super::ConfigError;

/// The immutable environment snapshot for one application bootstrap.
#[derive(Clone)]
pub struct Environment {
    pub(crate) paths: Weak<crate::foundation::Paths>,
    pub(crate) file: PathBuf,
    pub(crate) values: HashMap<String, OsString>,
}

impl<K: Into<String>, V: Into<OsString>> FromIterator<(K, V)> for Environment {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(values: T) -> Self {
        Self {
            paths: Weak::new(),
            file: PathBuf::new(),
            values: values
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct EnvironmentOptions {
    pub(crate) source: EnvironmentSource,
    pub(crate) overrides: HashMap<String, OsString>,
}

#[derive(Clone, Default)]
pub(crate) enum EnvironmentSource {
    #[default]
    Inherited,
    Testing,
    Replaced(Environment),
}

impl Environment {
    /// Resolves configuration paths using this snapshot's owning application.
    /// Standalone snapshots fall back to their own environment and supplied base.
    pub fn storage_path(&self, base: &Path, path: &str) -> PathBuf {
        let root = self.paths.upgrade().map_or_else(
            || {
                self.values
                    .get("APP_STORAGE_PATH")
                    .map_or_else(|| base.join("storage"), PathBuf::from)
            },
            |paths| paths.storage_path_for(self, ""),
        );
        crate::foundation::paths::join(&root, path)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).and_then(|value| value.to_str())
    }

    /// 返回当前应用环境快照中的变量名。
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// 与固定上游的托管环境开关共用布尔语义。非法值不能开启默认代理信任。
    pub(crate) fn managed_cloud(&self) -> Result<bool, ConfigError> {
        let (key, raw) = match self.get_utf8(super::CLOUD_ENV)? {
            Some(value) => (super::CLOUD_ENV, value),
            None => match self.get_utf8(super::PLATFORM_CLOUD_ENV)? {
                Some(value) => (super::PLATFORM_CLOUD_ENV, value),
                None => return Ok(false),
            },
        };
        let value = ['"', '\'']
            .into_iter()
            .find_map(|quote| raw.strip_prefix(quote)?.strip_suffix(quote))
            .unwrap_or(raw);
        match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" | "(true)" => Ok(true),
            "0" | "false" | "off" | "no" | "(false)" | "" | "null" | "(null)" | "empty"
            | "(empty)" => Ok(false),
            _ => Err(ConfigError::InvalidType {
                key: key.to_owned(),
                expected: "a boolean",
            }),
        }
    }

    pub fn get_utf8(&self, key: &str) -> Result<Option<&str>, ConfigError> {
        self.values
            .get(key)
            .map(|value| {
                value.to_str().ok_or_else(|| ConfigError::InvalidType {
                    key: key.to_owned(),
                    expected: "valid UTF-8",
                })
            })
            .transpose()
    }
}
