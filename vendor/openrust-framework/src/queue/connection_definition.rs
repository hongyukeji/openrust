use std::{any::Any, sync::{Arc, OnceLock}};

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{QueueError, QueueResult};

/// 单个命名连接的工厂输入。调试输出不包含驱动凭据。
#[derive(Clone)]
pub struct ConnectionDefinition {
    name: String,
    config: Value,
    decoded: Arc<OnceLock<Box<dyn Any + Send + Sync>>>,
}

impl ConnectionDefinition {
    pub(super) fn new(name: &str, config: &Value) -> Self {
        Self {
            name: name.into(),
            config: config.clone(),
            decoded: Arc::default(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn config(&self) -> &Value {
        &self.config
    }

    pub fn settings<T: DeserializeOwned + Send + Sync + 'static>(&self) -> QueueResult<&T> {
        let invalid = || QueueError::InvalidDriverSettings {
            connection: self.name.clone(),
            expected: std::any::type_name::<T>(),
        };
        if self.decoded.get().is_none() {
            let raw = self.config.get("settings").ok_or_else(invalid)?;
            let settings = T::deserialize(raw).map_err(|_| invalid())?;
            let _ = self.decoded.set(Box::new(settings));
        }
        self.decoded.get().and_then(|value| value.downcast_ref()).ok_or_else(invalid)
    }
}

impl std::fmt::Debug for ConnectionDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionDefinition").field("name", &self.name).finish_non_exhaustive()
    }
}
