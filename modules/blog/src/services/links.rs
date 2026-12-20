use crate::repositories::publications;
use openrust::{
    config::ConfigError,
    head::{self, Feed, Head, schema::Thing},
    http::HttpError,
    localization::canonical_locale,
    routing::RouteParameter,
    support::facades::{Config, Url},
    time::Timestamp,
};
use serde_json::Value;
use std::collections::HashSet;

fn positive(value: &Value) -> Option<i64> {
    value.as_i64().filter(|id| *id > 0)
}

pub(super) fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 160
        && slug.bytes().any(|b| b.is_ascii_alphabetic())
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

// 旧址不允许占用数字永久链接、指向外站或形成跳转链。译文组必须双向且无歧义。
pub(crate) fn validate(aliases: &Value, translations: &Value) -> Result<(), ConfigError> {
    if !aliases.as_object().is_some_and(|entries| {
        entries
            .iter()
            .all(|(slug, id)| valid_slug(slug) && positive(id).is_some())
    }) {
        return Err(ConfigError::InvalidType {
            key: "blog.aliases".into(),
            expected: "旧短名到正整数文章编号的映射",
        });
    }
    let mut used = HashSet::new();
    if !translations.as_array().is_some_and(|groups| {
        groups.iter().all(|group| {
            group.as_object().is_some_and(|entries| {
                (2..=64).contains(&entries.len())
                    && entries.iter().all(|(lang, id)| {
                        canonical_locale(lang).is_ok_and(|tag| tag == *lang)
                            && positive(id).is_some_and(|id| used.insert(id))
                    })
            })
        })
    }) {
        return Err(ConfigError::InvalidType {
            key: "blog.translations".into(),
            expected: "由 2 到 64 个规范语言标签和互不重复的文章编号组成的翻译组数组",
        });
    }
    Ok(())
}

pub(crate) fn address(name: &str, params: &[RouteParameter<'_>]) -> Result<String, HttpError> {
    // 站外消费的链接始终取部署配置，不能由访客 Host 或查询参数决定。
    let root = Config::string("app.url").map_err(|_| openrust::abort(500))?;
    let path = Url::route(name, params, false).map_err(|_| openrust::abort(500))?;
    Ok(format!("{}{}", root.trim_end_matches('/'), path))
}

pub(crate) fn permalink(id: i64) -> Result<String, HttpError> {
    address(
        "blog.show",
        &[RouteParameter::named("article", id.to_string())],
    )
}

pub(crate) async fn historical(slug: &str) -> Result<i64, HttpError> {
    let entries = Config::get("blog.aliases")
        .map_err(|_| openrust::abort(500))?
        .unwrap_or_default();
    if !valid_slug(slug) {
        return Err(HttpError::NotFound);
    }
    let id = match positive(&entries[slug]) {
        Some(id) => id,
        None => crate::repositories::archive::resolve(slug)
            .await?
            .ok_or(HttpError::NotFound)?,
    };
    publications::visible_ids(vec![id])
        .await?
        .first()
        .copied()
        .ok_or(HttpError::NotFound)
}

pub(crate) async fn metadata(id: i64, item: &Value) -> Result<(), HttpError> {
    let url = permalink(id)?;
    let title = item["title"].as_str().ok_or_else(|| openrust::abort(500))?;
    let mut article = Thing::new("BlogPosting")
        .set("headline", title)
        .set("url", &url);
    if let Some(at) = item["published_at"]
        .as_str()
        .and_then(|v| v.parse::<Timestamp>().ok())
    {
        article = article.set("datePublished", at.to_string());
    }
    let mut head = Head::new()
        .exact_title(format!("{title} · Blog"))
        .canonical_url(url)
        .feed(Feed::rss(address("blog.feed", &[])?).title("Blog"));
    if let Some(summary) = item["summary"].as_str().filter(|s| !s.trim().is_empty()) {
        head = head.description(summary);
        article = article.set("description", summary);
    }
    if let Some(Value::Array(groups)) =
        Config::get("blog.translations").map_err(|_| openrust::abort(500))?
        && let Some(group) = groups
            .iter()
            .filter_map(Value::as_object)
            .find(|group| group.values().any(|v| positive(v) == Some(id)))
    {
        let live = publications::visible_ids(group.values().filter_map(positive).collect()).await?;
        if live.len() > 1 && live.contains(&id) {
            for (lang, value) in group {
                if let Some(other) = positive(value).filter(|v| live.contains(v)) {
                    head = head.alternate(lang, permalink(other)?);
                }
            }
        }
    }
    head::merge(head.schema(article));
    Ok(())
}
