use openrust::config::{ConfigError, Environment, Value};

fn enabled(env: &Environment, key: &str) -> Result<bool, ConfigError> {
    match env.get_utf8(key)?.map(str::to_ascii_lowercase).as_deref() {
        None | Some("false" | "(false)" | "0") => Ok(false),
        Some("true" | "(true)" | "1") => Ok(true),
        _ => Err(ConfigError::InvalidType {
            key: key.into(),
            expected: "布尔值",
        }),
    }
}

/// 网页和接口分别开启。两者只读取审核通过的修订。
pub fn load(env: &Environment) -> Result<Value, ConfigError> {
    Ok(
        serde_json::json!({"public_api":enabled(env,"CMS_PUBLIC_API")?,"web":enabled(env,"CMS_WEB")?}),
    )
}
