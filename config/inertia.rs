use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "home": get(env, "INERTIA_HOME", false)?,
        "ssr": get(env, "INERTIA_SSR", false)?,
        "devtools": get(env, "INERTIA_DEVTOOLS_ENABLED", false)?,
    }))
}
