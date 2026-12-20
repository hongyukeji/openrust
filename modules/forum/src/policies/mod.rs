use openrust::{database::query::Builder, http::HttpError, support::facades::Db};
use serde_json::Value;
pub(crate) fn user(actor: &Value) -> Result<i64, HttpError> {
    actor
        .as_i64()
        .filter(|n| *n > 0)
        .ok_or_else(|| openrust::abort(403).into())
}

/// 只按当前版块授权，不继承父版主，也不从主题作者推断。
pub(crate) fn moderated(actor: &Value) -> Result<Builder<'static>, HttpError> {
    let mut allowed =
        Db::table("forum_moderators")?
            .select(["board_id"])
            .r#where("user_id", "=", user(actor)?);
    Ok(Db::table("forum_topics")?
        .where_null("deleted_at")
        .where_null("merged_into")
        .where_in_sub("board_id", &mut allowed)?)
}

pub(crate) async fn require_moderator(actor: i64, board: i64) -> Result<(), HttpError> {
    if crate::repositories::membership(board, actor)?
        .lock_for_update()
        .first_row()
        .await?
        .is_none()
    {
        return Err(openrust::abort(404).into());
    }
    Ok(())
}

pub(crate) fn moderated_replies(actor: &Value) -> Result<Builder<'static>, HttpError> {
    let mut topics = moderated(actor)?.select(["id"]);
    Ok(Db::table("forum_replies")?.where_in_sub("topic_id", &mut topics)?)
}
