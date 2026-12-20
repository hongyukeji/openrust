use crate::{
    policies,
    repositories::{reports, sanctions},
};
use openrust::{
    database::query::{Builder, Values},
    http::HttpError,
};
use openrust_admin::ActionInput;

fn reason(raw: &str, max: usize) -> Result<&str, HttpError> {
    let text = raw.trim();
    if text.is_empty() || text.contains('\0') || text.chars().count() > max {
        return Err(openrust::abort(422).into());
    }
    Ok(text)
}
fn explanation(input: &ActionInput) -> Result<&str, HttpError> {
    reason(
        input.values["reason"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?,
        500,
    )
}

// 举报结案后才可追加处分。只信任服务端锁定的证据、作者和当前版块。
pub(crate) async fn issue(
    query: Builder<'static>,
    input: ActionInput,
    kind: &str,
) -> Result<(), HttpError> {
    let actor = policies::user(&input.actor)?;
    let minutes = input.values["minutes"]
        .as_i64()
        .filter(|n| (1..=525600).contains(n))
        .ok_or_else(|| openrust::abort(422))?;
    let reason = explanation(&input)?;
    let mut query = query;
    let case = query
        .clone_query()
        .select([
            "author_id",
            "topic_id",
            "floor",
            "state",
            "evidence",
            "target_version",
        ])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let topic = case.try_get("topic_id")?;
    let floor = case.try_get("floor")?;
    let (board, target) = reports::target(topic, floor)
        .await?
        .ok_or(HttpError::NotFound)?;
    let user = case.try_get::<i64>("author_id")?;
    let (resolved, expected) = if floor == 0 {
        ("topic_locked", "locked")
    } else {
        ("reply_hidden", "hidden")
    };
    if actor == user
        || case.try_get::<String>("state")? != resolved
        || target.try_get::<String>("state")? != expected
        || target.try_get::<i64>("author_id")? != user
        || target.try_get::<String>("content")? != case.try_get::<String>("evidence")?
        || Some(target.try_get::<i64>("revision")?)
            != case.try_get::<i64>("target_version")?.checked_add(1)
    {
        return Err(openrust::abort(409).into());
    }
    // 同一版块的不同举报也可能指向同一账号。串行复核有效期，避免叠加处罚。
    crate::repositories::board(board)
        .await?
        .ok_or(HttpError::NotFound)?;
    policies::require_moderator(actor, board).await?;
    if sanctions::restriction(board, user, true).await?.is_some()
        || sanctions::cases()?
            .r#where("report_id", "=", input.id)
            .lock_for_update()
            .first_row()
            .await?
            .is_some()
    {
        return Err(openrust::abort(409).into());
    }
    let now = openrust::now().timestamp().as_second();
    sanctions::cases()?
        .insert(
            Values::new()
                .set("board_id", board)
                .set("user_id", user)
                .set("issuer_id", actor)
                .set("report_id", input.id)
                .set("kind", kind)
                .set("reason", reason.to_owned())
                .set("issued_at", now)
                .set("expires_at", now + minutes * 60),
        )
        .await?;
    // 让已处理的举报不再提供第二次处分入口。
    if query
        .r#where("state", "=", resolved)
        .update(Values::new().set("state", "sanctioned"))
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn review(
    query: Builder<'static>,
    input: ActionInput,
    uphold: bool,
) -> Result<(), HttpError> {
    let actor = policies::user(&input.actor)?;
    let mut query = query;
    let row = query
        .clone_query()
        .select(["board_id", "issuer_id", "state"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    policies::require_moderator(actor, row.try_get("board_id")?).await?;
    let state = row.try_get::<String>("state")?;
    let appealed = state == "appealed";
    if appealed && row.try_get::<i64>("issuer_id")? == actor {
        return Err(openrust::abort_with(403, "请由另一位版主复核申诉").into());
    }
    if uphold && !appealed {
        return Err(openrust::abort(409).into());
    }
    let now = openrust::now().timestamp().as_second();
    let text = explanation(&input)?.to_owned();
    let mut values = Values::new().set("state", if uphold { "upheld" } else { "released" });
    if appealed {
        values = values
            .set("reviewer_id", actor)
            .set("reviewed_at", now)
            .set("decision", text.clone());
    }
    if !uphold {
        values = values
            .set("released_by", actor)
            .set("released_at", now)
            .set("release_reason", text);
    }
    if query
        .r#where("state", "=", state)
        .where_null("released_at")
        .r#where("expires_at", ">", now)
        .update(values)
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}

pub(crate) async fn appeal(user: i64, id: i64, version: i64, text: &str) -> Result<(), HttpError> {
    let text = reason(text, 1000)?.to_owned();
    super::write(async |_| {
        let mut query = sanctions::active(user)?.r#where("id", "=", id);
        if query
            .clone_query()
            .lock_for_update()
            .first_row()
            .await?
            .is_none()
        {
            return Err(HttpError::NotFound);
        }
        if query
            .r#where("state", "=", "issued")
            .r#where("revision", "=", version)
            .update(
                Values::new()
                    .set("state", "appealed")
                    .set("appeal", text)
                    .set("appealed_at", openrust::now().timestamp().as_second())
                    .set(
                        "revision",
                        version.checked_add(1).ok_or_else(|| openrust::abort(409))?,
                    ),
            )
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
        Ok(())
    })
    .await
}

// 只限制被处罚的实际版块。访客仍按版块原有的公开范围浏览。
pub(crate) async fn read(board: i64, user: Option<i64>) -> Result<bool, HttpError> {
    if let Some(user) = user
        && board != 0
    {
        match sanctions::restriction(board, user, false).await?.as_deref() {
            Some("ban") => return Err(HttpError::NotFound),
            Some("mute") => return Ok(true),
            _ => {}
        }
    }
    Ok(false)
}

pub(crate) async fn participate(board: i64, user: i64, report: bool) -> Result<(), HttpError> {
    match sanctions::restriction(board, user, true).await?.as_deref() {
        Some("ban") => Err(HttpError::NotFound),
        Some("mute") if !report => Err(openrust::abort(403).into()),
        _ => Ok(()),
    }
}

pub(crate) async fn history(
    user: i64,
    before: Option<i64>,
) -> Result<serde_json::Value, HttpError> {
    use openrust::support::facades::Lang;
    use serde_json::json;
    let mut query = sanctions::cases()?
        .use_write_connection()
        .r#where("user_id", "=", user);
    if let Some(cursor) = before {
        query = query.r#where("id", "<", cursor);
    }
    let rows = query.order_by_desc("id").limit(21).get_rows().await?;
    let mut labels = super::directory::labels()?;
    for key in [
        "mute",
        "ban",
        "appeal",
        "issued",
        "released",
        "expired",
        "appealed",
        "upheld",
        "until",
        "no_cases",
        "decision",
        "release_reason",
    ] {
        labels[key] = Lang::get(&format!("forum::public.{key}"), &Default::default(), None)?.into();
    }
    let mut list = vec![];
    let now = openrust::now().timestamp().as_second();
    for row in rows.iter().take(20) {
        let end = row.try_get::<i64>("expires_at")?;
        let state = row.try_get::<String>("state")?;
        let active = state != "released" && end > now;
        let status = if state != "released" && !active {
            "expired"
        } else {
            state.as_str()
        };
        let decision = row.try_get::<Option<String>>("decision")?;
        let release = row.try_get::<Option<String>>("release_reason")?;
        list.push(json!({
            "id": row.try_get::<i64>("id")?,
            "board": row.try_get::<i64>("board_id")?,
            "revision": row.try_get::<i64>("revision")?,
            "kind": labels[row.try_get::<String>("kind")?],
            "status": labels[status],
            "expires": deadline(end)?,
            "reason": row.try_get::<String>("reason")?,
            "appeal": row.try_get::<Option<String>>("appeal")?,
            "decision": decision,
            "release": if release == decision { None } else { release },
            "can_appeal": active && state == "issued"
        }));
    }
    let next = if rows.len() > 20 {
        rows[19].try_get::<i64>("id")?
    } else {
        0
    };
    Ok(
        json!({"heading":labels["sanctions"],"labels":labels,"trail":[],"locked":false,"cases":list,"empty":list.is_empty(),"next":next}),
    )
}

pub(crate) fn deadline(end: i64) -> Result<String, HttpError> {
    openrust::support::facades::Date::create_from_timestamp_utc(end.to_string())
        .and_then(|d| d.format("Y-m-d H:i:s"))
        .map_err(|_| openrust::abort(500).into())
}
