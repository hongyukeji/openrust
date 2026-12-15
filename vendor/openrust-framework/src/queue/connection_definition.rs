use std::{
    any::Any,
    sync::{Arc, OnceLock},
};

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{QueueError, QueueResult};
use crate::config::queue::ConnectionConfig;

/// 单个命名连接的工厂输入。调试输出不包含驱动凭据。
#[derive(Clone)]
pub struct ConnectionDefinition {
    name: String,
    config: ConnectionConfig,
    raw: Value,
    decoded: Arc<OnceLock<Box<dyn Any + Send + Sync>>>,
}

impl ConnectionDefinition {
    pub(super) fn new(
        name: &str,
        raw: &Value,
        registered: Option<ConnectionConfig>,
    ) -> QueueResult<Self> {
        let driver = raw
            .get("driver")
            .and_then(Value::as_str)
            .ok_or(QueueError::InvalidConfiguration)?;
        let invalid = |_| QueueError::InvalidConfiguration;
        let config = match registered {
            Some(config) => config,
            None => match driver.to_ascii_lowercase().as_str() {
                "database" => ConnectionConfig::Database(
                    serde_json::from_value(raw.clone()).map_err(invalid)?,
                ),
                "redis" => {
                    ConnectionConfig::Redis(serde_json::from_value(raw.clone()).map_err(invalid)?)
                }
                "sqs" => {
                    ConnectionConfig::Sqs(serde_json::from_value(raw.clone()).map_err(invalid)?)
                }
                "cloud" => {
                    ConnectionConfig::Cloud(serde_json::from_value(raw.clone()).map_err(invalid)?)
                }
                "sync" => ConnectionConfig::Sync,
                "null" => ConnectionConfig::Discard,
                _ => {
                    let mut custom = ConnectionConfig::custom(driver);
                    if let Some(queue) = raw.get("queue").and_then(Value::as_str) {
                        custom.queue = queue.into();
                    }
                    custom.json = raw.get("settings").cloned();
                    custom.into()
                }
            },
        };
        Ok(Self {
            name: name.into(),
            config,
            raw: raw.clone(),
            decoded: Arc::default(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn config(&self) -> &ConnectionConfig {
        &self.config
    }

    pub fn raw_config(&self) -> &Value {
        &self.raw
    }

    pub fn settings<T: 'static>(&self) -> crate::Result<&T> {
        let settings = match &self.config {
            ConnectionConfig::Custom(custom) => custom.settings.as_ref(),
            _ => None,
        };
        crate::config::DriverSettings::downcast(settings, format_args!("队列连接 {}", self.name))
    }

    pub fn json_settings<T: DeserializeOwned + Send + Sync + 'static>(&self) -> QueueResult<&T> {
        let invalid = || QueueError::InvalidDriverSettings {
            connection: self.name.clone(),
            expected: std::any::type_name::<T>(),
        };
        if self.decoded.get().is_none() {
            let raw = self.raw.get("settings").ok_or_else(invalid)?;
            let settings = T::deserialize(raw).map_err(|_| invalid())?;
            let _ = self.decoded.set(Box::new(settings));
        }
        self.decoded
            .get()
            .and_then(|value| value.downcast_ref())
            .ok_or_else(invalid)
    }
}

impl std::fmt::Debug for ConnectionDefinition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionDefinition")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
