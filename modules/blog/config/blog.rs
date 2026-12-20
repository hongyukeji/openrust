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
    Ok(serde_json::json!({"public_api":enabled}))
}
