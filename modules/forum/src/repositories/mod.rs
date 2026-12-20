pub(crate) mod directory;
pub(crate) mod inbox;
pub(crate) mod marks;
pub(crate) mod merge;
pub(crate) mod replies;
pub(crate) mod reports;
pub(crate) mod sanctions;
#[cfg(feature = "content-moderation")]
pub(crate) mod screening;
use openrust::{
    database::{DatabaseResult, query::Builder},
    support::facades::Db,
};

pub(crate) fn membership(board: i64, user: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("forum_moderators")?
        .r#where("board_id", "=", board)
        .r#where("user_id", "=", user))
}

pub(crate) async fn moderators(board: i64) -> DatabaseResult<Vec<String>> {
    Db::table("forum_moderators")?
        .r#where("board_id", "=", board)
        .select(["user_id"])
        .order_by("user_id")
        .get_rows()
        .await?
        .iter()
        .map(|r| r.try_get::<i64>("user_id").map(|v| format!("#{v}")))
        .collect()
}

pub(crate) async fn board(id: i64) -> DatabaseResult<Option<String>> {
    Db::table("forum_boards")?
        .r#where("id", "=", id)
        .select(["visibility"])
        .lock_for_update()
        .first_row()
        .await?
        .map(|r| r.try_get::<String>("visibility"))
        .transpose()
}

pub(crate) async fn has_rows(table: &str, board: i64) -> DatabaseResult<bool> {
    Ok(Db::table(table)?
        .r#where("board_id", "=", board)
        .lock_for_update()
        .first_row()
        .await?
        .is_some())
}
