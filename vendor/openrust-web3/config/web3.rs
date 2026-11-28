use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

pub(super) fn load(_env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "default": "local",
        "connections": {
            "local": { "url": "http://127.0.0.1:8545", "chain_id": 31337 }
        },
        "vanity": {
            "rules": {
                "debug": { "prefix": "88" },
                "lucky": { "prefix": "888888", "suffix": "888888", "exclude_middle": "4" }
            }
        }
    }))
}
