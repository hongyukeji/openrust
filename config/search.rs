use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "engine": get(env, "SEARCH_ENGINE", "database")?,
        "prefix": get(env, "SEARCH_PREFIX", "")?,
        "queue": get(env, "SEARCH_QUEUE", false)?,
    }))
}
