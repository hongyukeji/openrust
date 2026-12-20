use crate::{policies, repositories::reports};
use openrust::{
    database::query::{Builder, Record, Values},
    http::HttpError,
    support::facades::Db,
};
use openrust_admin::ActionInput;

fn text(input: &str) -> Result<&str, HttpError> {
    let text = input.trim();
    if text.is_empty() || text.chars().count() > 500 || text.contains('\0') {
        return Err(openrust::abort(422).into());
    }
    Ok(text)
}

pub(crate) async fn submit(
    topic: i64,
    floor: i64,
    user: i64,
    reason: &str,
) -> Result<(), HttpError> {
    let reason = text(reason)?;
    super::write(async |_| {
        let (board, row) = reports::target(topic, floor)
            .await?
            .ok_or(HttpError::NotFound)?;
        super::directory::path(board, true, true).await?;
        super::sanctions::participate(board, user, true).await?;
        let author = row.try_get::<i64>("author_id")?;
        if author == user || (floor != 0 && row.try_get::<String>("state")? != "visible") {
            return Err(HttpError::NotFound);
        }
        if let Some(prev) = reports::reports()?
            .r#where("topic_id", "=", topic)
            .r#where("floor", "=", floor)
            .r#where("reporter_id", "=", user)
            .select(["reason"])
            .lock_for_update()
            .first_row()
            .await?
        {
            if prev.try_get::<String>("reason")? != reason {
                return Err(openrust::abort(409).into());
            }
            return Ok(());
        }
        reports::reports()?
            .insert(
                Values::new()
                    .set("topic_id", topic)
                    .set("floor", floor)
                    .set("board_id", board)
                    .set("author_id", author)
                    .set("reporter_id", user)
                    .set("reason", reason)
                    .set("evidence", row.try_get::<String>("content")?)
                    .set("target_version", row.try_get::<i64>("revision")?)
                    .set("created_at", openrust::now().timestamp().to_string()),
            )
            .await?;
        Ok(())
    })
    .await
}

// 管理动作已持有举报行和版本。重新核对当前版块，不沿用举报时的授权。
pub(crate) async fn review(
    mut query: Builder<'static>,
    input: ActionInput,
    action: &str,
) -> Result<(), HttpError> {
    let actor = policies::user(&input.actor)?;
    let case = query
        .clone_query()
        .select([
            "topic_id",
            "floor",
            "state",
            "target_version",
            "author_id",
            "evidence",
        ])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let topic = case.try_get::<i64>("topic_id")?;
    let floor = case.try_get::<i64>("floor")?;
    let (board, target) = reports::target(topic, floor)
        .await?
        .ok_or(HttpError::NotFound)?;
    policies::require_moderator(actor, board).await?;
    let state = case.try_get::<String>("state")?;
    let decision = text(
        input.values["decision"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?,
    )?;
    let next = match (state.as_str(), action) {
        ("pending", "accept") => "accepted",
        ("accepted", "refer") => {
            if floor == 0 {
                "topic_review"
            } else {
                "reply_review"
            }
        }
        ("pending" | "accepted" | "topic_review" | "reply_review", "dismiss") => "dismissed",
        ("topic_review", "close_topic") if floor == 0 => "topic_locked",
        ("reply_review", "close_reply") if floor > 0 => "reply_hidden",
        _ => return Err(openrust::abort(409).into()),
    };
    let mut values = Values::new()
        .set("decision", decision)
        .set("reviewer_id", actor)
        .set("state", next);
    if matches!(next, "topic_locked" | "reply_hidden") {
        let version = case.try_get::<i64>("target_version")?;
        // 即使另一份举报先结案后又恢复了可见性，旧举报也不能再次处罚。
        if target.try_get::<i64>("revision")? != version
            || target.try_get::<i64>("author_id")? != case.try_get::<i64>("author_id")?
            || target.try_get::<String>("content")? != case.try_get::<String>("evidence")?
        {
            return Err(openrust::abort(409).into());
        }
        let (target, state) = if floor == 0 {
            (
                Db::table("forum_topics")?
                    .r#where("id", "=", topic)
                    .r#where("state", "=", "open"),
                "locked",
            )
        } else {
            (
                Db::table("forum_replies")?
                    .r#where("topic_id", "=", topic)
                    .r#where("floor", "=", floor)
                    .r#where("state", "=", "visible"),
                "hidden",
            )
        };
        if target
            .r#where("revision", "=", version)
            .increment_with(
                "revision",
                1_i64,
                Record::from([("state".into(), state.into())]),
            )
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
    }
    if matches!(next, "dismissed" | "topic_locked" | "reply_hidden") {
        values = values.set("resolved_at", openrust::now().timestamp().to_string());
    }
    if query.r#where("state", "=", state).update(values).await? != 1 {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
