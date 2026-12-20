use openrust::{
    database::{
        DatabaseResult, Row,
        query::{Builder, Values},
    },
    support::facades::Db,
};
use std::collections::{BTreeMap, BTreeSet};

fn marks() -> DatabaseResult<Builder<'static>> {
    Ok(Db::table("forum_topic_marks")?.use_write_connection())
}

pub(crate) async fn flags(topic: i64, user: i64) -> DatabaseResult<Vec<String>> {
    marks()?
        .r#where("topic_id", "=", topic)
        .r#where("user_id", "=", user)
        .pluck("kind")
        .await
}

pub(crate) async fn change(topic: i64, user: i64, kind: &str, enable: bool) -> DatabaseResult<()> {
    if enable {
        marks()?
            .insert_or_ignore(
                Values::new()
                    .set("topic_id", topic)
                    .set("user_id", user)
                    .set("kind", kind.to_owned()),
            )
            .await?;
    } else {
        marks()?
            .r#where("topic_id", "=", topic)
            .r#where("user_id", "=", user)
            .r#where("kind", "=", kind.to_owned())
            .delete()
            .await?;
    }
    Ok(())
}

// 两个主题均已在同一事务内锁定。成员同时关注两帖时，保留目标原有记录。
pub(super) async fn transfer(source: i64, target: i64) -> DatabaseResult<()> {
    let mut from = marks()?
        .select(["user_id", "kind"])
        .select_raw("?", vec![target.into()])
        .r#where("topic_id", "=", source);
    marks()?
        .insert_or_ignore_using(&["user_id", "kind", "topic_id"], &mut from)
        .await?;
    marks()?.r#where("topic_id", "=", source).delete().await?;
    Ok(())
}

pub(crate) async fn page(user: i64, kind: &str, before: i64) -> DatabaseResult<Vec<Row>> {
    let mut query = marks()?
        .select(["id", "topic_id"])
        .r#where("user_id", "=", user)
        .r#where("kind", "=", kind.to_owned());
    if before > 0 {
        query = query.r#where("id", "<", before)
    }
    query.order_by_desc("id").limit(21).get_rows().await
}

pub(crate) async fn titles(
    user: i64,
    ids: Vec<openrust::database::Value>,
) -> DatabaseResult<BTreeMap<i64, String>> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut hidden = super::sanctions::active(user)?
        .r#where("kind", "=", "ban")
        .select(["board_id"]);
    let rows = super::replies::readable(true)?
        .select(["id", "title", "board_id"])
        .where_in("id", ids)
        .where_not_in_sub("board_id", &mut hidden)?
        .get_rows()
        .await?;
    // 按层批量取祖先。任何一级关闭、缺失或成环时，该主题都不显示。
    let mut pending = BTreeSet::new();
    let mut parents = BTreeMap::new();
    for row in &rows {
        pending.insert(row.try_get::<i64>("board_id")?);
    }
    while !pending.is_empty() {
        let boards = Db::table("forum_boards")?
            .use_write_connection()
            .select(["id", "parent_id"])
            .where_in(
                "id",
                pending.into_iter().map(Into::into).collect::<Vec<_>>(),
            )
            .where_in("visibility", vec!["public".into(), "members".into()])
            .get_rows()
            .await?;
        pending = BTreeSet::new();
        for b in boards {
            let parent = b.try_get::<i64>("parent_id")?;
            parents.insert(b.try_get::<i64>("id")?, parent);
            if parent > 0 && !parents.contains_key(&parent) {
                pending.insert(parent);
            }
        }
    }
    let mut titles = BTreeMap::new();
    for row in rows {
        let mut board = row.try_get::<i64>("board_id")?;
        if board <= 0 {
            continue;
        }
        let mut seen = BTreeSet::new();
        while board != 0 && seen.insert(board) {
            let Some(parent) = parents.get(&board) else {
                break;
            };
            board = *parent;
        }
        if board == 0 {
            titles.insert(row.try_get::<i64>("id")?, row.try_get::<String>("title")?);
        }
    }
    Ok(titles)
}
