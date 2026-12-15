use std::sync::Arc;

use crate::{container::ServiceKey, support::facades::Facade};

use super::{RedisManager, RedisResult, Value, connections::Connection};

/// Resolves a Redis connection in the current application.
pub struct Redis;

impl Facade for Redis {
    type Service = RedisManager;

    fn get_facade_accessor() -> ServiceKey {
        "redis".into()
    }
}

impl Redis {
    pub fn add_connection(
        name: impl Into<String>,
        connection: crate::config::redis::ConnectionConfig,
    ) -> RedisResult<()> {
        let name = name.into();
        if name.is_empty() || matches!(name.as_str(), "client" | "options" | "clusters") {
            return Err(super::RedisError::InvalidConfiguration);
        }
        connection
            .definition()
            .map_err(|_| super::RedisError::InvalidConfiguration)?;
        Self::get_facade_root()?.add_connection(name, connection);
        Ok(())
    }

    pub fn remove_connection(name: &str) -> RedisResult<()> {
        Self::get_facade_root()?.remove_connection(name);
        Ok(())
    }

    pub fn default_connection() -> RedisResult<Arc<Connection>> {
        Self::connection(None)
    }

    pub fn purge(name: Option<&str>) -> RedisResult<()> {
        Self::get_facade_root()?.purge_raw(name);
        Ok(())
    }

    pub fn extend(
        driver: impl Into<String>,
        callback: impl Fn(&serde_json::Value, &str) -> RedisResult<Connection> + Send + Sync + 'static,
    ) -> RedisResult<()> {
        Self::get_facade_root()?.extend(driver, callback);
        Ok(())
    }

    pub fn connection(name: Option<&str>) -> RedisResult<Arc<Connection>> {
        Self::get_facade_root()?.raw_connection(name)
    }

    pub async fn command(method: &str, parameters: &[&[u8]]) -> RedisResult<Value> {
        Self::connection(None)?.command(method, parameters).await
    }

    pub async fn get(key: &str) -> RedisResult<Option<Vec<u8>>> {
        Self::connection(None)?.get(key).await
    }

    pub async fn set(key: &str, value: &[u8]) -> RedisResult<()> {
        Self::connection(None)?.set(key, value).await
    }

    pub async fn set_ex(
        key: &str,
        value: &[u8],
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> RedisResult<()> {
        Self::connection(None)?.set_ex(key, value, ttl).await
    }

    pub async fn expire(
        key: &str,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> RedisResult<bool> {
        Self::connection(None)?.expire(key, ttl).await
    }

    pub async fn ttl(key: &str) -> RedisResult<i64> {
        Self::connection(None)?.ttl(key).await
    }
}
