//! 类型化特性值的存储配置。

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ConfigError, ConfigSection, Environment};
use crate::contracts::config::Repository;

/// 可通过 `Section<Features>` 注入的 `features` 配置段。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Features {
    pub store: Store,
    pub connection: Option<String>,
    pub table: String,
}

impl Default for Features {
    fn default() -> Self {
        Self {
            store: Store::Database,
            connection: None,
            table: "features".into(),
        }
    }
}

impl Features {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let defaults = Self::default();
        Ok(Self {
            store: env
                .get_utf8("FEATURE_STORE")?
                .map(str::parse)
                .transpose()?
                .unwrap_or(defaults.store),
            connection: env.get_utf8("DB_FEATURE_CONNECTION")?.map(str::to_owned),
            table: env
                .get_utf8("DB_FEATURE_TABLE")?
                .map(str::to_owned)
                .unwrap_or(defaults.table),
        })
    }
}

impl ConfigSection for Features {
    const KEY: &'static str = "features";

    fn value_from(repository: &dyn Repository) -> Option<Value> {
        let configured = repository.get(Self::KEY);
        if configured.as_ref().is_some_and(|value| {
            !value.is_object() || value.get("store").is_some_and(|store| !store.is_null())
        }) {
            return configured;
        }
        if let Some(default) = repository.get("pennant.default") {
            let name = default.as_str()?;
            let store = repository.get(&format!("pennant.stores.{name}"));
            let driver = store
                .as_ref()
                .and_then(|store| store.get("driver"))
                .and_then(Value::as_str);
            return Some(match driver {
                Some("array") => json!({"store": "memory"}),
                Some("database") => {
                    let store = store.as_ref().expect("已读取数据库驱动");
                    json!({
                        "store": "database",
                        "connection": store.get("connection"),
                        "table": store.get("table").filter(|table| !table.is_null()).cloned().unwrap_or_else(|| json!("features")),
                    })
                }
                _ => json!({"store": name}),
            });
        }
        configured.map(|mut value| {
            if let Some(object) = value.as_object_mut() {
                object.remove("store");
            }
            value
        })
    }
}

/// 区分内存、数据库和应用注册的其他存储驱动。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum Store {
    Memory,
    #[default]
    Database,
    Custom(String),
}

impl Store {
    pub fn name(&self) -> &str {
        match self {
            Self::Memory => "memory",
            Self::Database => "database",
            Self::Custom(name) => name,
        }
    }
}

impl FromStr for Store {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "" => Err(ConfigError::InvalidType {
                key: "features.store".into(),
                expected: "a non-empty feature store name",
            }),
            "memory" => Ok(Self::Memory),
            "database" => Ok(Self::Database),
            name => Ok(Self::Custom(name.to_owned())),
        }
    }
}

impl TryFrom<String> for Store {
    type Error = ConfigError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Store> for String {
    fn from(value: Store) -> Self {
        match value {
            Store::Custom(name) => name,
            store => store.name().to_owned(),
        }
    }
}
