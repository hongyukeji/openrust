use openrust::config::{ConfigError, Environment, Value};

/// 发帖和回复共用用户配额。可疑文本进入版主审核，不自动拒绝或删除。
pub fn load(env: &Environment) -> Result<Value, ConfigError> {
    let integer = |key: &str, default: u64| -> Result<u64, ConfigError> {
        let Some(raw) = env.get_utf8(key)? else {
            return Ok(default);
        };
        raw.parse::<u64>()
            .ok()
            .filter(|n| *n <= 100000)
            .ok_or_else(|| ConfigError::InvalidType {
                key: key.into(),
                expected: "0 到 100000 之间的整数",
            })
    };
    Ok(serde_json::json!({
        "posts_per_minute":integer("FORUM_POSTS_PER_MINUTE",60)?,
        "max_links":integer("FORUM_MAX_LINKS",8)?,
        "review_terms":env.get_utf8("FORUM_REVIEW_TERMS")?.unwrap_or("").split(',').map(str::trim).filter(|s|!s.is_empty()).collect::<Vec<_>>()
    }))
}
