use openrust::{
    cache::RateLimiter,
    config::ConfigError,
    http::HttpError,
    support::facades::{App, Config},
};
use serde_json::Value;

pub(crate) fn validate(config: &Value) -> Result<(), ConfigError> {
    for key in ["posts_per_minute", "max_links"] {
        if !config[key].as_u64().is_some_and(|n| n <= 100000) {
            return Err(ConfigError::InvalidType {
                key: format!("forum.{key}"),
                expected: "0 到 100000 之间的整数",
            });
        }
    }
    if !config["review_terms"].as_array().is_some_and(|terms| {
        terms.len() <= 100
            && terms.iter().all(|term| {
                term.as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 256)
            })
    }) {
        return Err(ConfigError::InvalidType {
            key: "forum.review_terms".into(),
            expected: "最多 100 个非空关键词，每个不超过 256 字节",
        });
    }
    Ok(())
}

// 同一账号跨版块共用额度。幂等重试、未修改的保存和未获授权的操作不重复扣减。
pub(super) async fn review(author: i64, title: &str, content: &str) -> Result<bool, HttpError> {
    let config = Config::get("forum")?.ok_or_else(|| openrust::abort(500))?;
    let limit = config["posts_per_minute"]
        .as_u64()
        .ok_or_else(|| openrust::abort(500))?;
    if limit > 0
        && App::make::<RateLimiter>()
            .await?
            .reserve(&format!("forum:post:{author}"), limit, 60)
            .await
            .map_err(|_| openrust::abort(503))?
            .is_some()
    {
        return Err(openrust::abort_with(429, "发帖过于频繁，请稍后再试").into());
    }
    let text = format!("{title}\n{content}").to_lowercase();
    let links = text.matches("https://").count() + text.matches("http://").count();
    let max = config["max_links"]
        .as_u64()
        .ok_or_else(|| openrust::abort(500))?;
    Ok(links as u64 > max
        || config["review_terms"]
            .as_array()
            .ok_or_else(|| openrust::abort(500))?
            .iter()
            .filter_map(Value::as_str)
            .any(|term| text.contains(&term.trim().to_lowercase())))
}
