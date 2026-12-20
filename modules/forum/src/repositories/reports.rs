use openrust::{
    database::{DatabaseResult, Row, query::Builder},
    support::facades::Db,
};

pub(crate) fn reports() -> DatabaseResult<Builder<'static>> {
    Db::table("forum_reports")
}

// 楼层为零指主题本身。与回复管理一致，先锁回复再锁主题，避免交叉等待。
pub(crate) async fn target(topic: i64, floor: i64) -> DatabaseResult<Option<(i64, Row)>> {
    let reply = if floor == 0 {
        None
    } else {
        let Some(reply) = Db::table("forum_replies")?
            .r#where("topic_id", "=", topic)
            .r#where("floor", "=", floor)
            .select(["author_id", "content", "revision", "state"])
            .lock_for_update()
            .first_row()
            .await?
        else {
            return Ok(None);
        };
        Some(reply)
    };
    let mut query = Db::table("forum_topics")?
        .where_null("deleted_at")
        .r#where("id", "=", topic)
        .where_in("state", vec!["open".into(), "locked".into()]);
    query = if reply.is_some() {
        query.select(["board_id"])
    } else {
        query.select(["author_id", "content", "board_id", "revision", "state"])
    };
    let Some(row) = query.lock_for_update().first_row().await? else {
        return Ok(None);
    };
    Ok(Some((row.try_get("board_id")?, reply.unwrap_or(row))))
}
