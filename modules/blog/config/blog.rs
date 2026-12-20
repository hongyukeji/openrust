use openrust::config::{ConfigError, Environment, Value};

/// 只有应用显式开启时，才向访客提供已发布版本的只读 API。
pub fn load(env: &Environment) -> Result<Value, ConfigError> {
    let key = "BLOG_PUBLIC_API";
    let enabled = match env.get_utf8(key)?.map(str::to_ascii_lowercase).as_deref() {
        None | Some("false" | "(false)" | "0") => false,
        Some("true" | "(true)" | "1") => true,
        _ => {
            return Err(ConfigError::InvalidType {
                key: key.into(),
                expected: "布尔值",
            });
        }
    };
    let aliases = mapping(env, "BLOG_ALIASES", "{}")?;
    let translations = mapping(env, "BLOG_TRANSLATIONS", "[]")?;
    Ok(serde_json::json!({"public_api":enabled,"aliases":aliases,"translations":translations}))
}

fn mapping(env: &Environment, key: &str, default: &str) -> Result<Value, ConfigError> {
    serde_json::from_str(env.get_utf8(key)?.unwrap_or(default)).map_err(|_| {
        ConfigError::InvalidType {
            key: key.into(),
            expected: "有效的 JSON",
        }
    })
}
