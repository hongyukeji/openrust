use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({
        "prefix": env.get_utf8("EVM_WALLET_VANITY_PREFIX")?.unwrap_or_default(),
        "suffix": env.get_utf8("EVM_WALLET_VANITY_SUFFIX")?.unwrap_or_default(),
        "exclude_middle": env.get_utf8("EVM_WALLET_VANITY_EXCLUDE")?.unwrap_or_default(),
    }))
}
