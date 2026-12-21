use crate::repositories::{entries, site};
use openrust::{database::Row, http::HttpError};
use serde_json::{Value, json};

pub(crate) fn valid(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 80
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
// 在创建时确定单页身份，后续改稿不能改变已公开路径。唯一索引是并发写入的最后一道检查。
pub(crate) async fn check_slug(
    actor: &Value,
    id: Option<i64>,
    input: &Value,
) -> Result<(), HttpError> {
    let Some(value) = input.get("page_slug") else {
        return Ok(());
    };
    let slug = value.as_str();
    if slug.is_some_and(|v| !valid(v)) {
        return Err(super::invalid("entries", "page_slug", "slug"));
    }
    if let Some(id) = id {
        let owner = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
        let row = entries::owned(owner)?
            .r#where("id", "=", id)
            .select(["page_slug"])
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if row.try_get::<Option<String>>("page_slug")?.as_deref() != slug {
            return Err(super::invalid("entries", "page_slug", "fixed"));
        }
    } else if let Some(slug) = slug
        && site::taken(slug).await?
    {
        return Err(super::invalid("entries", "page_slug", "taken"));
    }
    Ok(())
}

pub(crate) async fn listing(
    section: Option<i64>,
    page: u64,
) -> Result<(&'static str, Value), HttpError> {
    let size = 20;
    let rows = site::listing(section, (page - 1) * size, size + 1).await?;
    if rows.is_empty() && (section.is_some() || page > 1) {
        return Err(HttpError::NotFound);
    }
    let template = if let Some(id) = section {
        let row = site::layout(id).await?.ok_or(HttpError::NotFound)?;
        match row.try_get::<Option<String>>("layout")?.as_deref() {
            None | Some("list") => "cms::index",
            Some("cards") => "cms::cards",
            _ => return Err(HttpError::NotFound),
        }
    } else {
        "cms::index"
    };
    let mut items = Vec::new();
    for row in rows.iter().take(size as usize) {
        items.push(json!({
            "id":row.try_get::<i64>("entry_id")?,
            "title":row.try_get::<String>("review_title")?,
            "published_at":row.try_get::<String>("reviewed_at")?
        }));
    }
    let next = if rows.len() > size as usize {
        page + 1
    } else {
        0
    };
    Ok((
        template,
        json!({"items":items,"previous":page-1,"next":next}),
    ))
}

async fn detail(row: Option<Row>) -> Result<Value, HttpError> {
    let row = row.ok_or(HttpError::NotFound)?;
    let mut data = detail_data(&row).await?;
    data["published_at"] = json!(row.try_get::<String>("reviewed_at")?);
    Ok(data)
}

async fn detail_data(row: &Row) -> Result<Value, HttpError> {
    let snapshot = super::publication::parse(row)?;
    let mut data = super::publication::projection(&snapshot)?;
    let entry = row.try_get::<i64>("entry_id")?;
    data["page_blocks"] = json!(
        super::composition::public(&snapshot, row.try_get::<i64>("editor_id")?, false).await?
    );
    data["alternatives"] = json!(super::locales::alternatives(&snapshot, entry, true).await?);
    for field in [
        "content_locale",
        "url_slug",
        "page_slug",
        "seo_title",
        "seo_description",
    ] {
        data[field] = snapshot[field].clone();
    }
    if data.get("job").is_none() {
        data["job"] = Value::Null;
    }
    data["downloads"] = json!(
        super::assets::Asset::Download
            .files(&snapshot)?
            .into_iter()
            .map(|(id, name)| json!({"id":id,"name":name}))
            .collect::<Vec<_>>()
    );
    data["gallery"] = json!(
        super::assets::Asset::Gallery
            .files(&snapshot)?
            .into_keys()
            .collect::<Vec<_>>()
    );
    data["specs"] = json!(
        super::catalog::specs(&snapshot)?
            .into_iter()
            .map(|(label, value)| json!({"label":label,"value":value}))
            .collect::<Vec<_>>()
    );
    data["product"] = json!(super::catalog::related(&snapshot).await?);
    data["entry_id"] = json!(row.try_get::<i64>("entry_id")?);
    data["revision"] = json!(row.try_get::<i64>("revision")?);
    data["contact"] = super::contact::projection(&snapshot)?;
    Ok(data)
}

pub(crate) async fn preview(owner: i64, entry: i64, revision: i64) -> Result<Value, HttpError> {
    let row = entries::preview(owner, entry, revision)
        .await?
        .ok_or(HttpError::NotFound)?;
    detail_data(&row).await
}
pub(crate) async fn article(id: i64) -> Result<Value, HttpError> {
    detail(site::article(id).await?).await
}
pub(crate) async fn page(slug: &str) -> Result<Value, HttpError> {
    if !valid(slug) {
        return Err(HttpError::NotFound);
    }
    detail(site::page(slug).await?).await
}

pub(crate) async fn pretty(slug: &str) -> Result<Value, HttpError> {
    if !super::urls::valid(slug) {
        return Err(HttpError::NotFound);
    }
    let id = crate::repositories::urls::owner(slug)
        .await?
        .ok_or(HttpError::NotFound)?;
    detail(site::by_id(id).await?).await
}
