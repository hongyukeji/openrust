use crate::repositories::revisions;
use openrust::{
    database::query::Builder,
    http::HttpError,
    support::{Date, facades::Lang},
};
use openrust_admin::{ActionInput, Block, Change, Operation};
use serde_json::Value;

// 只展示版本号和时间。历史正文、摘要、操作账号均不随详情下发。
pub(crate) async fn timeline(record: &Value) -> Result<Vec<Block>, HttpError> {
    let id = record["id"].as_i64().ok_or_else(|| openrust::abort(500))?;
    let current = record["revision"]
        .as_i64()
        .ok_or_else(|| openrust::abort(500))?;
    let mut items = Vec::new();
    for row in revisions::recent(id, current).await? {
        let mut label = format!("#{}", row.try_get::<i64>("revision")?);
        if let Some(source) = row.try_get::<Option<i64>>("restored_from")? {
            label.push_str(&format!(" ← #{source}"));
        }
        items.push((label, row.try_get::<String>("saved_at")?));
    }
    if items.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![Block::Timeline {
        title: Lang::get("blog::admin.articles.history", &Default::default(), None)?,
        items,
    }])
}

async fn capture(id: i64, actor: &Value, source: Option<i64>) -> Result<(), HttpError> {
    let editor = actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let at = Date::now(None)
        .map_err(|_| openrust::abort(500))?
        .as_date_time()
        .timestamp()
        .to_string();
    if !revisions::capture(id, editor, at, source).await? {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn save(change: &Change) -> Result<(), HttpError> {
    // 恢复动作在处理器内记录了来源版本，不能在通用回调再次追加修订。
    if matches!(change.operation, Operation::Action("restore")) {
        return Ok(());
    }
    if matches!(change.operation, Operation::Delete | Operation::ForceDelete) {
        revisions::remove(change.id).await?;
        Ok(())
    } else {
        capture(change.id, &change.actor, None).await
    }
}

// 资源动作已锁定当前草稿并预增版本。仅恢复本文章的旧版本，写入失败整笔回滚。
pub(crate) async fn restore(
    mut query: Builder<'static>,
    input: ActionInput,
) -> Result<(), HttpError> {
    let source = input.values["source_revision"]
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(422))?;
    let next = query
        .clone_query()
        .select(["revision"])
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?
        .try_get::<i64>("revision")?;
    if source >= next - 1 {
        return Err(openrust::abort(422).into());
    }
    let values = revisions::source(input.id, source)
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    query.update(values).await?;
    capture(input.id, &input.actor, Some(source)).await
}
