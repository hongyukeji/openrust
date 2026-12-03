use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "max_file_uploads": get(env, "SERVER_MAX_FILE_UPLOADS", 20)?,
    }))
}
