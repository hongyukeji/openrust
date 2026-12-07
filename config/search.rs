use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    let engine = get(env, "SEARCH_ENGINE", "database")?;
    let meilisearch = engine
        .as_str()
        .is_some_and(|name| name.eq_ignore_ascii_case("meilisearch"));
    let mut config = json!({
        "engine": engine,
        "prefix": get(env, "SEARCH_PREFIX", "")?,
        "queue": get(env, "SEARCH_QUEUE", false)?,
    });
    if meilisearch {
        config["engines"] = json!({
            "meilisearch": {
                "host": get(env, "MEILISEARCH_HOST", "http://localhost:7700")?,
                "key": get(env, "MEILISEARCH_KEY", Value::Null)?,
            },
        });
    }
    Ok(config)
}
