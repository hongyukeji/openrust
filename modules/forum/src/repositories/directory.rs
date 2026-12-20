use openrust::{
    database::{DatabaseResult, Row},
    support::facades::Db,
};

// 读取当前路径，找不到父版或遇到环时不公开残缺的路径。
pub(crate) async fn board(id: i64, lock: bool) -> DatabaseResult<Option<Row>> {
    let mut query = Db::table("forum_boards")?
        .use_write_connection()
        .select(["id", "name", "parent_id", "visibility", "locked"])
        .r#where("id", "=", id);
    if lock {
        query = query.shared_lock()
    }
    query.first_row().await
}

pub(crate) async fn children(id: i64, member: bool, offset: u64) -> DatabaseResult<Vec<Row>> {
    let mut query = Db::table("forum_boards")?
        .use_write_connection()
        .select(["id", "name", "locked"])
        .r#where("parent_id", "=", id);
    query = if member {
        query.where_in("visibility", vec!["public".into(), "members".into()])
    } else {
        query.r#where("visibility", "=", "public")
    };
    query
        .order_by("position")
        .order_by("id")
        .offset(offset)
        .limit(31)
        .get_rows()
        .await
}

pub(crate) async fn topics(board: i64, member: bool, before: i64) -> DatabaseResult<Vec<Row>> {
    let mut query = super::replies::readable(member)?
        .select(["id", "title", "state"])
        .r#where("board_id", "=", board);
    if before > 0 {
        query = query.r#where("id", "<", before)
    }
    query.order_by_desc("id").limit(21).get_rows().await
}

pub(crate) async fn topic(id: i64, member: bool) -> DatabaseResult<Option<Row>> {
    super::replies::readable(member)?
        .select(["id", "title", "content", "board_id", "state", "author_id"])
        .r#where("id", "=", id)
        .first_row()
        .await
}
