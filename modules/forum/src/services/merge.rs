use crate::{
    policies,
    repositories::{merge, reports},
};
use openrust::{
    database::{
        Value,
        query::{Builder, Values},
    },
    http::HttpError,
};
use openrust_admin::ActionInput;

fn conflict() -> HttpError {
    openrust::abort(409).into()
}

pub(crate) async fn recount(
    mut query: Builder<'static>,
    input: ActionInput,
) -> Result<(), HttpError> {
    let row = query
        .clone_query()
        .select(["board_id", "reply_count", "last_reply_at"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    policies::require_moderator(policies::user(&input.actor)?, row.try_get("board_id")?).await?;
    let (count, last) = merge::last(input.id).await?;
    if row.try_get::<i64>("reply_count")? == count && row.get("last_reply_at") == Some(&last) {
        return Ok(());
    }
    if query
        .update(
            Values::new()
                .set("reply_count", count)
                .set("last_reply_at", last),
        )
        .await?
        != 1
    {
        return Err(conflict());
    }
    Ok(())
}

pub(crate) async fn combine(
    mut query: Builder<'static>,
    input: ActionInput,
) -> Result<(), HttpError> {
    let id = input.id;
    let target = super::number(&input, "target_id")?;
    let expected = super::number(&input, "target_version")?;
    if id == target {
        return Err(openrust::abort(422).into());
    }
    let actor = policies::user(&input.actor)?;
    let source = query
        .clone_query()
        .select(["board_id", "author_id", "title", "content", "state"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let mut destination = policies::moderated(&input.actor)?.r#where("id", "=", target);
    let row = destination
        .clone_query()
        .select(["revision", "board_id", "state"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let from = source.try_get::<i64>("board_id")?;
    let to = row.try_get::<i64>("board_id")?;
    for board in std::collections::BTreeSet::from([from, to]) {
        policies::require_moderator(actor, board).await?;
    }
    super::available(to).await?;
    if row.try_get::<i64>("revision")? != expected
        || row.try_get::<String>("state")? != "open"
        || !matches!(
            source.try_get::<String>("state")?.as_str(),
            "open" | "locked"
        )
    {
        return Err(conflict());
    }
    // 尚在办理的举报不能在签署决定前改变目标类型和楼层。
    if reports::reports()?
        .r#where("topic_id", "=", id)
        .where_null("resolved_at")
        .lock_for_update()
        .first_row()
        .await?
        .is_some()
    {
        return Err(openrust::abort_with(409, "请先处理完来源主题的举报").into());
    }
    let (end, _) = merge::last(target).await?;
    let (floors, last) = merge::last(id).await?;
    let offset = end.checked_add(1).ok_or_else(conflict)?;
    let total = offset.checked_add(floors).ok_or_else(conflict)?;
    let now = openrust::now().timestamp().to_string();
    let root = Values::new()
        .set("topic_id", target)
        .set("author_id", source.try_get::<i64>("author_id")?)
        .set("floor", offset)
        .set(
            "content",
            format!(
                "{}\n\n{}",
                source.try_get::<String>("title")?,
                source.try_get::<String>("content")?
            ),
        )
        .set("request_id", format!("@merge-{id}"))
        .set("created_at", now.clone());
    merge::transfer(id, target, offset, root).await?;
    let last = if floors == 0 { Value::from(now) } else { last };
    if destination
        .r#where("revision", "=", expected)
        .update(
            Values::new()
                .set("revision", expected.checked_add(1).ok_or_else(conflict)?)
                .set("reply_count", total)
                .set("last_reply_at", last),
        )
        .await?
        != 1
    {
        return Err(conflict());
    }
    if query
        .update(
            Values::new()
                .set("state", "merged")
                .set("merged_into", target)
                .set("merged_floor", offset)
                .set("reply_count", 0_i64)
                .set("last_reply_at", Value::Null),
        )
        .await?
        != 1
    {
        return Err(conflict());
    }
    Ok(())
}

// 旧链接仅在新位置仍可读时返回地址。不能用跳转泄露未公开主题的编号。
pub(crate) async fn redirect(
    id: i64,
    reader: Option<i64>,
) -> Result<Option<(i64, i64)>, HttpError> {
    let Some((target, floor)) = merge::redirect(id).await? else {
        return Ok(None);
    };
    let member = reader.is_some();
    let topic = crate::repositories::replies::readable(member)?
        .select(["board_id"])
        .r#where("id", "=", target)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    super::directory::path(topic.try_get("board_id")?, member, false).await?;
    super::sanctions::read(topic.try_get("board_id")?, reader).await?;
    Ok(Some((target, floor)))
}
