use super::{invalid, urls};
use crate::repositories::locales;
use openrust::http::HttpError;
use serde_json::{Value, json};

pub(crate) fn label(name: &str) -> Option<&'static str> {
    match name {
        "zh-Hans" => Some("简体中文"),
        "zh-Hant" => Some("繁體中文"),
        "en" => Some("English"),
        _ => None,
    }
}

pub(crate) async fn check(actor: &Value, id: Option<i64>, values: &Value) -> Result<(), HttpError> {
    if values.get("content_locale").is_none() && values.get("translation_of").is_none() {
        return Ok(());
    }
    let user = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let language = values["content_locale"].as_str();
    let source = values["translation_of"].as_i64();
    if let Some(id) = id {
        let row = locales::owned(user, id).await?.ok_or(HttpError::NotFound)?;
        if values.get("content_locale").is_some()
            && row.try_get::<Option<String>>("content_locale")?.as_deref() != language
            || values.get("translation_of").is_some()
                && row.try_get::<Option<i64>>("translation_of")? != source
        {
            return Err(invalid("entries", "content_locale", "language_fixed"));
        }
        return Ok(());
    }
    let Some(parent) = source else { return Ok(()) };
    let locale =
        language.ok_or_else(|| invalid("entries", "content_locale", "language_required"))?;
    let conflict = || invalid("entries", "translation_of", "language_source");
    let row = locales::owned(user, parent).await?.ok_or_else(conflict)?;
    if row.try_get::<Option<i64>>("translation_of")?.is_some()
        || row
            .try_get::<Option<String>>("content_locale")?
            .is_none_or(|s| s == locale)
        || row.try_get::<Option<String>>("page_slug")?.is_some() != values["page_slug"].is_string()
        || Some(row.try_get::<i64>("model_id")?) != values["model_id"].as_i64()
        || locales::taken(parent, locale).await?
    {
        return Err(conflict());
    }
    Ok(())
}

// 公开页只提供已发布的语言版本，接口单独开启时不解析网页路由。
pub(crate) async fn alternatives(
    snapshot: &Value,
    id: i64,
    web: bool,
) -> Result<Vec<Value>, HttpError> {
    if !snapshot["content_locale"].is_string() {
        return Ok(Vec::new());
    }
    let group = snapshot["translation_of"].as_i64().unwrap_or(id);
    let mut links = Vec::new();
    for item in locales::published(group).await? {
        let lang = item.try_get::<String>("content_locale")?;
        let Some(text) = label(&lang) else { continue };
        let other = item.try_get::<i64>("id")?;
        let mut link = json!({"locale":lang,"id":other});
        if web {
            let slug = item.try_get::<Option<String>>("published_slug")?;
            let page = item.try_get::<Option<String>>("page_slug")?;
            link["url"] = json!(urls::canonical(other, slug.as_deref(), page.as_deref())?);
            link["text"] = json!(text);
        }
        links.push(link);
    }
    Ok(links)
}
