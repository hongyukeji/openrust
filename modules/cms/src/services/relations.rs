use crate::repositories::entries;
use openrust::{http::HttpError, support::facades::Lang};
use serde_json::Value;
use std::collections::BTreeMap;

fn owner(actor: &Value) -> Result<i64, HttpError> {
    actor.as_i64().ok_or_else(|| openrust::abort(403).into())
}

// 先协调同一所有者的连边，再锁定当前草稿及关联目标。新草稿尚无入边，单改正文也不会成环。
pub(crate) async fn reserve(actor: &Value, input: &Value) -> Result<(), HttpError> {
    if input.get("related_id").is_some() {
        entries::lock_links(owner(actor)?).await?;
    }
    Ok(())
}

pub(crate) async fn validate(
    actor: &Value,
    id: Option<i64>,
    input: &Value,
) -> Result<(), HttpError> {
    let (Some(current), Some(mut next)) = (id, input["related_id"].as_i64()) else {
        return Ok(());
    };
    // 关联选择器已验证目标范围。一次读取该账号非空边，避免逐层往返数据库。
    let mut links = BTreeMap::new();
    for row in entries::links(owner(actor)?).await? {
        links.insert(row.try_get::<i64>("id")?, row.try_get::<i64>("related_id")?);
    }
    links.insert(current, next);
    while let Some(target) = links.remove(&next) {
        if next == current {
            return Err(super::invalid("entries", "related_id", "cycle"));
        }
        next = target;
    }
    Ok(())
}

// 栏目已在树目录中加锁。写入草稿也要通过同一栏目锁验权，不能并发制造悬空编号。
pub(crate) async fn check_section(actor: &Value, id: i64) -> Result<(), HttpError> {
    if entries::in_section(owner(actor)?, id).await?
        || crate::repositories::site::in_use(id).await?
    {
        let reason = Lang::get("cms::admin.sections.in_use", &Default::default(), None)?;
        return Err(openrust::abort_with(409, reason).into());
    }
    Ok(())
}
