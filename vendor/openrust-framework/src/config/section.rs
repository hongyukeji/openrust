use std::{io, ops::Deref, sync::Arc};

use serde::{Serialize, de::DeserializeOwned};

use super::{ConfigError, Environment, Value};

use crate::{
    container::{__ServiceDependency, Container},
    contracts::{config::Repository, container::BindingResolutionError},
};

/// 将配置仓库中的键关联到可反序列化的类型。
pub trait ConfigSection: DeserializeOwned + Send + Sync + 'static {
    const KEY: &'static str;

    /// 从配置仓库读取此段的反序列化输入。
    fn value_from(repository: &dyn Repository) -> Option<Value> {
        repository.get(Self::KEY)
    }
}

pub struct __SectionRegistration {
    pub crate_name: &'static str,
    pub key: &'static str,
    pub replace: bool,
    pub load: fn(&Environment) -> Result<Value, ConfigError>,
}

inventory::collect!(__SectionRegistration);

pub fn __read_section_env<T: std::str::FromStr>(
    environment: &Environment,
    keys: &[&str],
) -> Result<Option<T>, ConfigError> {
    read_env(environment, keys, std::any::type_name::<T>(), |value| {
        value.parse().ok()
    })
}

pub fn __read_section_list(
    environment: &Environment,
    keys: &[&str],
    separator: &str,
) -> Result<Option<Vec<String>>, ConfigError> {
    read_env(environment, keys, "a list", |value| {
        Some(
            value
                .split(separator)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    })
}

pub fn __read_section_duration(
    environment: &Environment,
    keys: &[&str],
    multiplier: u64,
) -> Result<Option<std::time::Duration>, ConfigError> {
    read_env(environment, keys, "a non-negative duration", |value| {
        value
            .parse::<u64>()
            .ok()?
            .checked_mul(multiplier)
            .map(std::time::Duration::from_secs)
    })
}

fn read_env<T>(
    environment: &Environment,
    keys: &[&str],
    expected: &'static str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, ConfigError> {
    for key in keys {
        if let Some(value) = environment.get_utf8(key)? {
            return parse(value)
                .map(Some)
                .ok_or_else(|| super::typed::invalid(key, expected));
        }
    }
    Ok(None)
}

pub fn __serialize_section(key: &str, section: impl Serialize) -> Result<Value, ConfigError> {
    serde_json::to_value(section).map_err(|_| super::typed::invalid(key, "serializable"))
}

pub(crate) fn load_sections(
    repository: &dyn Repository,
    environment: &Environment,
    crates: &[&str],
) -> Result<(), ConfigError> {
    let mut sections: Vec<_> = inventory::iter::<__SectionRegistration>
        .into_iter()
        .filter(|entry| crates.contains(&entry.crate_name))
        .collect();
    sections.sort_unstable_by_key(|entry| entry.key);
    for pair in sections.windows(2) {
        if pair[0].key == pair[1].key {
            return Err(ConfigError::DuplicateSection(pair[0].key));
        }
    }
    for section in sections {
        if section.replace || !repository.has(section.key) {
            repository.set(section.key, (section.load)(environment)?)?;
        }
    }
    Ok(())
}

/// 当前应用配置段的类型化快照。
#[derive(Debug)]
pub struct Section<T>(Arc<T>);

impl<T> Clone for Section<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Deref for Section<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: ConfigSection> __ServiceDependency for Section<T> {
    async fn resolve(container: &Container) -> Result<Self, BindingResolutionError> {
        container.config()?.section::<T>()
    }
}

impl dyn Repository + '_ {
    /// 按配置段声明读取类型化快照。
    pub fn section<T: ConfigSection>(&self) -> Result<Section<T>, BindingResolutionError> {
        let failure = |source: io::Error| BindingResolutionError::FactoryFailed {
            service: std::any::type_name::<Section<T>>(),
            source: Box::new(source),
        };
        let value = T::value_from(self).ok_or_else(|| {
            failure(io::Error::new(
                io::ErrorKind::NotFound,
                format!("配置段 {} 未设置", T::KEY),
            ))
        })?;
        let section = serde_json::from_value(value).map_err(|_| {
            failure(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("配置段 {} 与声明的类型不匹配", T::KEY),
            ))
        })?;
        Ok(Section(Arc::new(section)))
    }
}
