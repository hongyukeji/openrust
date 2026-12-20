use crate::repositories::revisions;
use openrust::{
    database::query::Builder,
    http::HttpError,
    pagination::Cursor,
    support::{Date, facades::Lang},
};
use openrust_admin::{ActionInput, Block, Change, Operation};
use serde_json::Value;

// 只展示版本号和时间。历史正文、摘要、操作账号均不随详情下发。
pub(crate) async fn timeline(
    record: &Value,
    cursor: Option<Cursor>,
) -> Result<(Vec<Block>, Option<String>), HttpError> {
    let id = record["id"].as_i64().ok_or_else(|| openrust::abort(500))?;
    let current = record["revision"]
        .as_i64()
        .ok_or_else(|| openrust::abort(500))?;
    if let Some(token) = &cursor {
        let Ok(openrust::database::Value::Integer(n)) = token.parameter("revision") else {
            return Err(openrust::abort(422).into());
        };
        // 仅接受单一修订号的向后续读，拒绝多余排序键和反向游标。
        let expected = Cursor::new([("revision", openrust::database::Value::Integer(n))], true)
            .map_err(|_| openrust::abort(422))?;
        if n <= 0 || n > current || token != &expected {
            return Err(openrust::abort(422).into());
        }
    }
    let page = revisions::page(id, current, cursor.as_ref()).await?;
    let mut items = Vec::new();
    for row in page.items() {
        let mut label = format!("#{}", row.try_get::<i64>("revision")?);
        if let Some(source) = row.try_get::<Option<i64>>("restored_from")? {
            label.push_str(&format!(" ← #{source}"));
        }
        items.push((label, row.try_get::<String>("saved_at")?));
    }
    if items.is_empty() {
        return Ok((Vec::new(), None));
    }
    let mut blocks = vec![Block::Timeline {
        title: Lang::get("blog::admin.articles.history", &Default::default(), None)?,
        items,
    }];
    if cursor.is_none()
        && let Some(row) = revisions::last_review(id).await?
    {
        let reviewed = row.try_get::<i64>("revision")?;
        let state = row.try_get::<String>("review_state")?;
        let title = Lang::get(
            &format!("blog::admin.reviews.options.review_state.{state}"),
            &Default::default(),
            None,
        )?;
        blocks.push(Block::Text {
            title: format!("#{reviewed} · {title}"),
            body: row
                .try_get::<Option<String>>("review_reason")?
                .unwrap_or_default(),
        });
    }
    Ok((blocks, page.next_cursor()))
}

pub(super) async fn capture(id: i64, actor: &Value, source: Option<i64>) -> Result<(), HttpError> {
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
    if matches!(change.operation, Operation::Action("restore" | "submit")) {
        return Ok(());
    }
    if matches!(change.operation, Operation::Delete | Operation::ForceDelete) {
        crate::repositories::comments::remove(change.id).await?;
        crate::repositories::reactions::remove(change.id).await?;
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

// 锁定文章后再查最近送审记录，禁止用编辑、历史恢复或删除改变待审内容。
pub(crate) async fn ensure_editable(id: i64) -> Result<(), HttpError> {
    if let Some(row) = revisions::last_review(id).await?
        && matches!(
            row.try_get::<String>("review_state")?.as_str(),
            "pending" | "scheduled"
        )
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn submit(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let revision = query
        .select(["revision"])
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?
        .try_get::<i64>("revision")?;
    // 退回后须先保存改稿。动作已预增版本，失败时连同预增一起回滚。
    if let Some(last) = revisions::last_review(input.id).await?
        && last.try_get::<i64>("revision")? >= revision - 1
    {
        return Err(openrust::abort(409).into());
    }
    capture(input.id, &input.actor, None).await?;
    let owner = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let labels = crate::repositories::taxonomy::snapshot(input.id, owner).await?;
    if !revisions::submit(input.id, revision, labels).await? {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
