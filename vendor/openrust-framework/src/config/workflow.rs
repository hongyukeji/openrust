//! 持久化工作流的具名存储配置。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ConfigError, ConfigSection, Environment};
use crate::contracts::config::Repository;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workflow {
    pub default: String,
    pub stores: BTreeMap<String, StoreConfig>,
}

impl Default for Workflow {
    fn default() -> Self {
        Self {
            default: "database".into(),
            stores: BTreeMap::from([
                ("database".into(), DatabaseStore::new().into()),
                ("memory".into(), StoreConfig::Memory),
            ]),
        }
    }
}

impl Workflow {
    pub(crate) fn read(repository: &dyn Repository) -> Result<Self, ConfigError> {
        let invalid = || super::typed::invalid(Self::KEY, "a workflow settings object");
        let Some(value @ Value::Object(_)) = repository.get(Self::KEY) else {
            return Err(invalid());
        };
        serde_json::from_value(value).map_err(|_| invalid())
    }

    pub fn from_env(env: &Environment) -> Self {
        let mut workflow = Self::default();
        if let Some(name) = env.get("WORKFLOW_STORE") {
            workflow.default = name.into();
        }
        workflow.add_store("database", DatabaseStore::from_env(env));
        workflow
    }

    pub fn add_store(
        &mut self,
        name: impl Into<String>,
        store: impl Into<StoreConfig>,
    ) -> &mut Self {
        self.stores.insert(name.into(), store.into());
        self
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.default.is_empty() || !self.stores.contains_key(&self.default) {
            return Err(ConfigError::InvalidType {
                key: "workflow.default".into(),
                expected: "a configured workflow store",
            });
        }
        for (name, store) in &self.stores {
            if name.is_empty() || store.driver().is_empty() {
                return Err(ConfigError::InvalidType {
                    key: "workflow.stores".into(),
                    expected: "non-empty store and driver names",
                });
            }
            if let StoreConfig::Database(store) = store {
                for table in [
                    &store.runs_table,
                    &store.steps_table,
                    &store.waits_table,
                    &store.resumes_table,
                    &store.attributes_table,
                ] {
                    if !table.split('.').all(|part| {
                        !part.is_empty()
                            && part
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                    }) {
                        return Err(ConfigError::InvalidType {
                            key: format!("workflow.stores.{name}"),
                            expected: "valid table identifiers",
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

impl ConfigSection for Workflow {
    const KEY: &'static str = "workflow";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "driver", rename_all = "snake_case")]
#[non_exhaustive]
pub enum StoreConfig {
    Memory,
    Database(DatabaseStore),
    Custom(CustomStore),
}

impl StoreConfig {
    pub fn custom(driver: impl Into<String>) -> CustomStore {
        CustomStore {
            driver: driver.into(),
            settings: None,
            json: None,
        }
    }

    pub fn driver(&self) -> &str {
        match self {
            Self::Memory => "memory",
            Self::Database(_) => "database",
            Self::Custom(store) => &store.driver,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomStore {
    #[serde(rename = "driver_name")]
    pub driver: String,
    #[serde(
        skip_deserializing,
        skip_serializing_if = "Option::is_none",
        serialize_with = "super::driver_settings::reject_runtime"
    )]
    pub settings: Option<super::DriverSettings>,
    #[serde(rename = "settings", skip_serializing_if = "Option::is_none")]
    pub(crate) json: Option<Value>,
}

impl CustomStore {
    pub fn settings(mut self, settings: impl std::fmt::Debug + Send + Sync + 'static) -> Self {
        self.settings = Some(super::DriverSettings::new(settings));
        self.json = None;
        self
    }

    pub fn json_settings(mut self, settings: impl Serialize) -> Result<Self, ConfigError> {
        self.settings = None;
        self.json = Some(super::__serialize_section(
            "workflow.stores.settings",
            settings,
        )?);
        Ok(self)
    }
}

impl From<CustomStore> for StoreConfig {
    fn from(store: CustomStore) -> Self {
        Self::Custom(store)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseStore {
    pub connection: Option<String>,
    pub runs_table: String,
    pub steps_table: String,
    pub waits_table: String,
    pub resumes_table: String,
    pub attributes_table: String,
}

impl DatabaseStore {
    pub fn new() -> Self {
        Self {
            connection: None,
            runs_table: "workflow_runs".into(),
            steps_table: "workflow_steps".into(),
            waits_table: "workflow_waits".into(),
            resumes_table: "workflow_resumes".into(),
            attributes_table: "workflow_attributes".into(),
        }
    }

    pub fn from_env(env: &Environment) -> Self {
        Self {
            connection: env.get("DB_WORKFLOW_CONNECTION").map(str::to_owned),
            ..Self::new()
        }
    }

    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = Some(name.into());
        self
    }

    pub fn tables(
        mut self,
        runs: impl Into<String>,
        steps: impl Into<String>,
        waits: impl Into<String>,
        resumes: impl Into<String>,
        attributes: impl Into<String>,
    ) -> Self {
        self.runs_table = runs.into();
        self.steps_table = steps.into();
        self.waits_table = waits.into();
        self.resumes_table = resumes.into();
        self.attributes_table = attributes.into();
        self
    }
}

impl Default for DatabaseStore {
    fn default() -> Self {
        Self::new()
    }
}

impl From<DatabaseStore> for StoreConfig {
    fn from(store: DatabaseStore) -> Self {
        Self::Database(store)
    }
}
