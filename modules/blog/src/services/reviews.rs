use crate::admin::Reviews;
use openrust::{console::ConsoleError, database::Value, time::Timestamp};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
    support::Date,
};
use openrust_admin::{ActionInput, ScheduledAction};

pub(crate) async fn reject(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let reason = input.values["reason"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| openrust::abort(422))?;
    let id = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    let now = Date::now(None)
        .map_err(|_| openrust::abort(500))?
        .as_date_time()
        .timestamp()
        .to_string();
    if query
        .r#where("review_state", "=", "pending")
        .update(
            Values::new()
                .set("review_state", "rejected")
                .set("review_reason", reason)
                .set("reviewer_id", id)
                .set("reviewed_at", now),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

// 审核动作已按规则校验授权与版本并持有修订行锁，替换旧公开版本也在同一事务内。
pub(crate) async fn publish(
    mut query: Builder<'static>,
    input: ActionInput,
) -> Result<(), HttpError> {
    let row = query
        .clone_query()
        .select(["article_id", "review_state", "publish_at"])
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    let article = row.try_get::<i64>("article_id")?;
    let state = row.try_get::<String>("review_state")?;
    if state == "scheduled" {
        let at = row
            .try_get::<String>("publish_at")?
            .parse::<Timestamp>()
            .map_err(|_| openrust::abort(500))?;
        if at > openrust::now().timestamp() {
            return Err(openrust::abort(409).into());
        }
    } else if state != "pending" {
        return Err(openrust::abort(409).into());
    }
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    if crate::repositories::publications::archive(article).await? > 1 {
        return Err(openrust::abort(409).into());
    }
    let now = Date::now(None)
        .map_err(|_| openrust::abort(500))?
        .as_date_time()
        .timestamp()
        .to_string();
    if query
        .r#where("review_state", "=", state)
        .update(
            Values::new()
                .set("publication_context", Value::Null)
                .set("review_state", "published")
                .set("reviewer_id", actor)
                .set("reviewed_at", now),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn withdraw(query: Builder<'static>, _: ActionInput) -> Result<(), HttpError> {
    if query
        .r#where("review_state", "=", "published")
        .update(Values::new().set("review_state", "withdrawn"))
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn schedule(query: Builder<'static>, input: ActionInput) -> Result<(), HttpError> {
    let at = input.values["publish_at"]
        .as_str()
        .ok_or_else(|| openrust::abort(422))?;
    let time = at.parse::<Timestamp>().map_err(|_| openrust::abort(422))?;
    if time <= openrust::now().timestamp() || at.len() != 20 || time.to_string() != at {
        return Err(openrust::abort_with(422, "请选择未来的预约时间").into());
    }
    let action = ScheduledAction::capture::<Reviews>(&input, "publish").await?;
    let context = serde_json::to_string(&action).map_err(|_| openrust::abort(500))?;
    let actor = input.actor.as_i64().ok_or_else(|| openrust::abort(403))?;
    if query
        .where_in("review_state", vec!["pending".into(), "scheduled".into()])
        .update(
            Values::new()
                .set("review_state", "scheduled")
                .set("publish_at", at)
                .set("reviewer_id", actor)
                .set("publication_context", context),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn cancel(query: Builder<'static>) -> Result<(), HttpError> {
    if query
        .r#where("review_state", "=", "scheduled")
        .update(
            Values::new()
                .set("review_state", "pending")
                .set("publish_at", Value::Null)
                .set("reviewer_id", Value::Null)
                .set("publication_context", Value::Null),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn publish_due() -> Result<usize, ConsoleError> {
    let at = openrust::now()
        .timestamp()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let mut after = 0;
    let mut done = 0;
    let mut skipped = 0;
    let invalid = |_| ConsoleError::new("无法读取预约文章，请检查博客迁移和数据库连接");
    loop {
        let rows = crate::repositories::publications::due(&at, after)
            .await
            .map_err(invalid)?;
        let count = rows.len();
        for row in rows {
            after = row.try_get::<i64>("id").map_err(invalid)?;
            let version = row.try_get::<i64>("review_version").map_err(invalid)?;
            let context = row
                .try_get::<Option<String>>("publication_context")
                .map_err(invalid)?;
            if let Some(action) = context
                .as_deref()
                .and_then(|s| serde_json::from_str::<ScheduledAction>(s).ok())
                && action
                    .execute::<Reviews>("publish", after, version)
                    .await
                    .is_ok()
            {
                done += 1;
            } else if crate::repositories::publications::still_scheduled(after, version)
                .await
                .map_err(invalid)?
            {
                skipped += 1;
            }
        }
        if count < 100 {
            break;
        }
    }
    if skipped > 0 {
        return Err(ConsoleError::new(format!(
            "已发布 {done} 篇，另有 {skipped} 篇预约未执行，请检查权限和审核状态"
        )));
    }
    Ok(done)
}
