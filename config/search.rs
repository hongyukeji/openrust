use openrust::config::{ConfigError, Environment, Value};
use serde_json::json;

use super::env::get;

pub(super) fn load(env: &Environment) -> Result<Value, ConfigError> {
    let engine = get(env, "SEARCH_ENGINE", "database")?;
    let driver = engine.as_str().unwrap_or_default().to_ascii_lowercase();
    let mut config = json!({
        "engine": engine,
        "prefix": get(env, "SEARCH_PREFIX", "")?,
        "queue": get(env, "SEARCH_QUEUE", false)?,
    });
    match driver.as_str() {
        "meilisearch" => {
            config["engines"] = json!({
                "meilisearch": {
                    "host": get(env, "MEILISEARCH_HOST", "http://localhost:7700")?,
                    "key": get(env, "MEILISEARCH_KEY", Value::Null)?,
                    "embedder": get(env, "MEILISEARCH_EMBEDDER", Value::Null)?,
                    "embedding_source": get(env, "MEILISEARCH_EMBEDDING_SOURCE", Value::Null)?,
                    "embedding_model": get(env, "MEILISEARCH_EMBEDDING_MODEL", Value::Null)?,
                    "embedding_api_key": get(env, "MEILISEARCH_EMBEDDING_API_KEY", Value::Null)?,
                },
            })
        }
        "typesense" => {
            config["engines"] = json!({
                "typesense": {
                    "host": get(env, "TYPESENSE_HOST", "localhost")?,
                    "port": get(env, "TYPESENSE_PORT", 8108_u64)?,
                    "protocol": get(env, "TYPESENSE_PROTOCOL", "http")?,
                    "api_key": get(env, "TYPESENSE_API_KEY", Value::Null)?,
                    "embedding_model": get(env, "TYPESENSE_EMBEDDING_MODEL", Value::Null)?,
                },
            })
        }
        "turbopuffer" => {
            config["engines"] = json!({
                "turbopuffer": {
                    "api_key": get(env, "TURBOPUFFER_API_KEY", Value::Null)?,
                    "region": get(env, "TURBOPUFFER_REGION", "gcp-us-central1")?,
                    "base_url": get(env, "TURBOPUFFER_BASE_URL", Value::Null)?,
                    "embedding_model": get(env, "TURBOPUFFER_EMBEDDING_MODEL", Value::Null)?,
                },
            })
        }
        _ => {}
    }
    Ok(config)
}
