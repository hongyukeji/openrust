use openrust::{
    database::{DatabaseResult, query::Builder},
    support::facades::Db,
};

pub(crate) fn cases() -> DatabaseResult<Builder<'static>> {
    Db::table("forum_sanctions")
}

pub(crate) fn active(user: i64) -> DatabaseResult<Builder<'static>> {
    Ok(cases()?
        .use_write_connection()
        .r#where("user_id", "=", user)
        .where_null("released_at")
        .r#where("expires_at", ">", openrust::now().timestamp().as_second()))
}

pub(crate) async fn restriction(
    board: i64,
    user: i64,
    writing: bool,
) -> DatabaseResult<Option<String>> {
    let mut query = active(user)?
        .r#where("board_id", "=", board)
        .select(["kind"]);
    if writing {
        query = query.shared_lock();
    }
    query
        .first_row()
        .await?
        .map(|r| r.try_get("kind"))
        .transpose()
}

pub(crate) fn managed(user: i64) -> DatabaseResult<Builder<'static>> {
    let mut assigned = Db::table("forum_moderators")?
        .select(["board_id"])
        .r#where("user_id", "=", user);
    Ok(cases()?
        .where_in_sub("board_id", &mut assigned)?
        .r#where("user_id", "<>", user))
}
