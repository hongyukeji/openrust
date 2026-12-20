use openrust::{
    database::{
        DatabaseResult, Row, Transaction,
        query::{Builder, Values},
    },
    support::facades::Db,
};

pub(crate) struct Reply<'a> {
    pub(crate) content: &'a str,
    pub(crate) key: &'a str,
    pub(crate) attachments: Option<&'a serde_json::Value>,
    pub(crate) quote: Option<i64>,
}

pub(crate) fn readable(member: bool) -> DatabaseResult<Builder<'static>> {
    let mut boards = Db::table("forum_boards")?.select(["id"]);
    boards = if member {
        boards.where_in("visibility", vec!["members".into(), "public".into()])
    } else {
        boards.r#where("visibility", "=", "public")
    };
    Db::table("forum_topics")?
        .use_write_connection()
        .where_null("deleted_at")
        .where_in("state", vec!["open".into(), "locked".into()])
        .where_in_sub("board_id", &mut boards)
}

pub(crate) async fn page(id: i64, member: bool, after: i64) -> DatabaseResult<Vec<Row>> {
    let mut topics = readable(member)?.select(["id"]);
    Db::table("forum_replies")?
        .use_write_connection()
        .select([
            "id",
            "request_id",
            "floor",
            "quoted_floor",
            "content",
            "created_at",
            "author_id",
            "revision",
        ])
        .r#where("topic_id", "=", id)
        .where_in_sub("topic_id", &mut topics)?
        .r#where("state", "=", "visible")
        .r#where("floor", ">", after)
        .order_by("floor")
        .limit(31)
        .get_rows()
        .await
}

pub(crate) async fn lock(tx: &mut Transaction, id: i64) -> DatabaseResult<Option<Row>> {
    let topics = tx
        .table("forum_topics")
        .r#where("id", "=", id)
        .where_null("deleted_at");
    topics
        .select(["state", "board_id", "reply_count"])
        .lock_for_update()
        .first_row()
        .await
}

pub(crate) async fn insert(
    tx: &mut Transaction,
    id: i64,
    author: i64,
    floor: i64,
    reply: Reply<'_>,
    review: bool,
) -> DatabaseResult<(i64, u64)> {
    let now = openrust::now().timestamp().to_string();
    let mut fields = Values::new()
        .set("topic_id", id)
        .set("state", if review { "pending" } else { "visible" })
        .set("author_id", author)
        .set("content", reply.content)
        .set("floor", floor)
        .set("request_id", reply.key)
        .set("created_at", now.clone());
    if let Some(n) = reply.quote {
        fields = fields.set("quoted_floor", n);
    }
    let record = tx
        .table("forum_replies")
        .insert_get_id(fields, "id")
        .await?;
    let updated = tx
        .table("forum_topics")
        .r#where("id", "=", id)
        .r#where("state", "=", "open")
        .r#where("reply_count", "=", floor - 1)
        .update(
            Values::new()
                .set("reply_count", floor)
                .set("last_reply_at", now),
        )
        .await?;
    Ok((record, updated))
}

pub(crate) fn history(id: i64) -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("forum_reply_revisions")?
        .use_write_connection()
        .r#where("reply_id", "=", id))
}
