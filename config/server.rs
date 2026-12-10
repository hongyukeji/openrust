use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "body_timeout": get(env, "SERVER_BODY_TIMEOUT", 60u64)?,
        "idle_timeout": get(env, "SERVER_IDLE_TIMEOUT", 75u64)?,
        "max_input_vars": get(env, "SERVER_MAX_INPUT_VARS", 1000)?,
        "max_file_uploads": get(env, "SERVER_MAX_FILE_UPLOADS", 20)?,
    }))
}
