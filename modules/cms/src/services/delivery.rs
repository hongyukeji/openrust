use crate::{admin::Placements, repositories::delivery};
use openrust::{
    http::{HttpError, Response},
    time::Timestamp,
};
use openrust_admin::{Change, RelationSelect};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn invalid(index: usize, field: &str) -> HttpError {
    super::invalid("placements", &format!("banners.{index}.{field}"), field)
}

// 浏览器和 URI 解析器对反斜线、用户信息和协议相对地址的解释可能不同。
fn safe(value: &str) -> bool {
    if !value.is_ascii()
        || value.contains(['\\', '#'])
        || value.bytes().any(|b| b.is_ascii_control() || b == b' ')
    {
        return false;
    }
    let Ok(uri) = value.parse::<http::Uri>() else {
        return false;
    };
    if value.starts_with('/') {
        return !value.starts_with("//") && uri.authority().is_none() && uri.scheme().is_none();
    }
    value.starts_with("https://")
        && uri.authority().is_some_and(|a| {
            !a.as_str().contains(['@', '%'])
                && !a.host().is_empty()
                && (a.as_str() == a.host() || a.port_u16().is_some())
        })
}

pub(crate) async fn validate(owner: i64, id: Option<i64>, input: &Value) -> Result<(), HttpError> {
    if let Some(handle) = input["handle"].as_str() {
        if !super::models::valid_handle(handle) {
            return Err(super::invalid("placements", "handle", "handle"));
        }
        let existing = delivery::owned(owner)?
            .where_exact_text("handle", handle)
            .select(["id"])
            .first_row()
            .await?;
        if existing.map(|r| r.try_get::<i64>("id")).transpose()? != id {
            return Err(super::invalid("placements", "handle", "handle"));
        }
    }
    if let Some(rows) = input["banners"].as_array() {
        for (index, banner) in rows.iter().enumerate() {
            if banner["alt_text"]
                .as_str()
                .is_none_or(|value| value.trim().is_empty())
            {
                return Err(invalid(index, "alt_text"));
            }
            if !banner["destination"].as_str().is_some_and(safe) {
                return Err(invalid(index, "destination"));
            }
            let date = |key: &str| -> Result<Timestamp, HttpError> {
                let text = banner[key].as_str().unwrap_or_default();
                text.parse::<Timestamp>()
                    .ok()
                    .filter(|time| text.len() == 20 && time.to_string() == text)
                    .ok_or_else(|| invalid(index, key))
            };
            if date("starts_at")? >= date("ends_at")? {
                return Err(invalid(index, "ends_at"));
            }
        }
    }
    Ok(())
}

// 编辑只能引用本人明确选入该广告位的图片。移除最后一个引用后撤销公开读取。
pub(crate) async fn sync(change: &Change) -> Result<(), HttpError> {
    let owner = change.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let files = RelationSelect::media_snapshot::<Placements>(change, "image_ids").await?;
    let mut selected = BTreeMap::new();
    for (index, row) in delivery::images(change.id).await?.into_iter().enumerate() {
        let id = row.try_get::<i64>("image_id")?;
        let name = files.get(&id).ok_or_else(|| invalid(index, "image_id"))?;
        selected.insert(id, name.clone());
    }
    RelationSelect::sync_publication::<Placements>("image_ids", change.id, owner, &selected).await
}

// 全部时段使用固定精度的 UTC 文本，开始包含，结束不包含。没有依赖进程内定时器的发布状态。
fn now() -> String {
    openrust::now()
        .timestamp()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

pub(super) async fn projection(
    owner: i64,
    handles: &[String],
) -> Result<BTreeMap<String, Value>, HttpError> {
    let mut slots = BTreeMap::new();
    let at = now();
    for row in delivery::banners(owner, handles).await? {
        let handle = row.try_get::<String>("handle")?;
        let title = row.try_get::<String>("title")?;
        let slot = slots
            .entry(handle)
            .or_insert_with(|| json!({"kind":"placement","title":title,"banners":[]}));
        let Some(image) = row.try_get::<Option<i64>>("image_id")? else {
            continue;
        };
        if !row.try_get::<bool>("visible")?
            || row.try_get::<String>("starts_at")? > at
            || row.try_get::<String>("ends_at")? <= at
        {
            continue;
        }
        let destination = row.try_get::<String>("destination")?;
        if !safe(&destination) {
            continue;
        }
        let id = row.try_get::<i64>("id")?;
        let version = row.try_get::<i64>("revision")?;
        let alt = row.try_get::<String>("alt_text")?;
        let cards = slot["banners"]
            .as_array_mut()
            .ok_or_else(|| openrust::abort(500))?;
        cards.push(json!({"image":image,"placement":id,"revision":version,"alt":alt,"target":destination,"local":destination.starts_with('/')}));
    }
    Ok(slots)
}

pub(crate) async fn image(id: i64, revision: i64, file: i64) -> Result<Response, HttpError> {
    let row = delivery::active(id, revision, file, &now())
        .await?
        .ok_or(HttpError::NotFound)?;
    RelationSelect::published_image::<Placements>(
        "image_ids",
        id,
        row.try_get::<i64>("owner_id")?,
        file,
    )
    .await
}
