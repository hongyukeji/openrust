use openrust::config::{ConfigError, Environment, Value, search::Search};

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Search::from_env(env)?.into_value()
}
