use std::{collections::BTreeMap, path::Path};

use crate::config::{ConfigError, Environment, Repository, Value};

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
        Ok(Repository::new(values))
    }
}
