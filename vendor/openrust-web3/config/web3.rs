use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    let environment_rule = json!({
        "prefix": env.get_utf8("WEB3_VANITY_PREFIX")?.unwrap_or_default(),
        "suffix": env.get_utf8("WEB3_VANITY_SUFFIX")?.unwrap_or_default(),
        "exclude_middle": env.get_utf8("WEB3_VANITY_EXCLUDE_MIDDLE")?.unwrap_or_default(),
    });
    Ok(json!({
        "default": "local",
        "vanity_environment": environment_rule,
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
