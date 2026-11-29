use std::{collections::BTreeMap, path::Path};

use openrust::config::{ConfigError, Environment, Value};

pub fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([(
        "app".into(),
        serde_json::json!({"locale":"en","fallback_locale":"en"}),
    )]
    .into())
}
