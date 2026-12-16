use std::{collections::BTreeMap, path::Path};

use crate::{
    config::{CLOUD_CONFIG, ConfigError, Environment, Repository, Value},
    contracts::config::Repository as _,
};

pub(crate) type ConfigLoader =
    fn(&Path, &Environment) -> Result<BTreeMap<String, Value>, ConfigError>;

/// Loads application configuration into the repository.
pub struct LoadConfiguration;

impl LoadConfiguration {
    pub fn bootstrap(
        base_path: &Path,
        env: &Environment,
        load: ConfigLoader,
    ) -> Result<Repository, ConfigError> {
        let cloud = env.managed_cloud()?;
        let values = load(base_path, env)?;
        #[cfg(feature = "sanctum")]
        let values = crate::sanctum::with_default_configuration(values, env)?;
        #[cfg(feature = "opentelemetry")]
        let values = {
            let mut values = values;
            if let std::collections::btree_map::Entry::Vacant(entry) =
                values.entry("opentelemetry".to_owned())
            {
                entry.insert(serde_json::json!(
                    crate::config::opentelemetry::OpenTelemetry::from_env(env)?
                ));
            }
            values
        };
        let repository = Repository::new(values);
        if repository.get(CLOUD_CONFIG).is_none() {
            repository.set(CLOUD_CONFIG, Value::Bool(cloud))?;
        }
        Ok(repository)
    }
}
