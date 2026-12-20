use openrust::{
    database::{DatabaseResult, Row},
    support::facades::Db,
};
use std::collections::BTreeSet;

pub(crate) async fn recipients(
    board: i64,
    topic: i64,
    author: i64,
    mentions: &BTreeSet<i64>,
    after: i64,
) -> DatabaseResult<Vec<i64>> {
    let mut followers = Db::table("forum_topic_marks")?
        .select(["user_id"])
        .r#where("topic_id", "=", topic)
        .r#where("kind", "=", "follow");
    let mut banned = Db::table("forum_sanctions")?
        .select(["user_id"])
        .r#where("board_id", "=", board)
        .r#where("kind", "=", "ban")
        .where_null("released_at")
        .r#where("expires_at", ">", openrust::now().timestamp().as_second());
    let mut users = Db::table("users")?
        .use_write_connection()
        .where_in_sub("id", &mut followers)?;
    if !mentions.is_empty() {
        users = users
            .or_where_in("id", mentions.iter().copied().map(Into::into).collect())
            .group_predicates();
    }
    users
        .where_not_in_sub("id", &mut banned)?
        .r#where("id", "<>", author)
        .r#where("id", ">", after)
        .order_by("id")
        .limit(100)
        .pluck("id")
        .await
}

pub(crate) async fn reply(record: i64) -> DatabaseResult<Option<Row>> {
    Db::table("forum_replies")?
        .use_write_connection()
        .select(["topic_id", "floor"])
        .r#where("id", "=", record)
        .r#where("state", "=", "visible")
        .first_row()
        .await
}
