use std::{io, ops::Deref, sync::Arc};

use serde::de::DeserializeOwned;

use crate::{
    container::{__ServiceDependency, Container},
    contracts::{
        config::Repository,
        container::{BindingResolutionError, Container as _},
    },
};

/// 将配置仓库中的键关联到可反序列化的类型。
pub trait ConfigSection: DeserializeOwned + Send + Sync + 'static {
    const KEY: &'static str;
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
        let config = container.get::<dyn Repository>("config")?;
        let failure = |source: io::Error| BindingResolutionError::FactoryFailed {
            service: std::any::type_name::<Self>(),
            source: Box::new(source),
        };
        let value = config.get(T::KEY).ok_or_else(|| {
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
        Ok(Self(Arc::new(section)))
    }
}
