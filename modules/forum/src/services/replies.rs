use crate::repositories::replies;
use openrust::{
    database::{Transaction, query::Values},
    http::HttpError,
    support::facades::Db,
};
use serde_json::{Value, json};

pub(crate) use replies::Reply;
impl<'a> Reply<'a> {
    pub(crate) fn parse(input: &'a Value) -> Result<Self, HttpError> {
        let invalid = || openrust::abort(422);
        let content = input["content"]
            .as_str()
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .ok_or_else(invalid)?;
        // 小写 ASCII 让请求标识在不同数据库的默认排序规则下含义一致。
        let key = input["request_id"]
            .as_str()
            .filter(|s| {
                s.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            })
            .ok_or_else(invalid)?;
        let quote = input
            .get("quoted_floor")
            .map(|v| v.as_i64().filter(|&n| n > 0).ok_or_else(invalid))
            .transpose()?;
        Ok(Self {
            content,
            key,
            quote,
        })
    }
}

pub(crate) async fn page(id: i64, member: bool, after: i64) -> Result<Vec<Value>, HttpError> {
    let topic = replies::readable(member)?
        .select(["board_id"])
        .r#where("id", "=", id)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    super::directory::path(topic.try_get("board_id")?, member, false).await?;
    let mut items = entries(id, member, after).await?;
    items.truncate(30);
    Ok(items)
}

pub(super) async fn entries(id: i64, member: bool, after: i64) -> Result<Vec<Value>, HttpError> {
    let mut items = vec![];
    for row in replies::page(id, member, after).await? {
        items.push(json!({"floor":row.try_get::<i64>("floor")?,"quoted_floor":row.try_get::<Option<i64>>("quoted_floor")?,
           "content":row.try_get::<String>("content")?,"created_at":row.try_get::<String>("created_at")?}));
    }
    Ok(items)
}

pub(crate) async fn create(
    id: i64,
    author: i64,
    reply: Reply<'_>,
) -> Result<(i64, bool), HttpError> {
    let db = Db::connection(None)?;
    let mut tx = db.begin().await?;
    // SQLite 没有行级锁，先取得写事务，避免并发读后升级竞争。
    if db.get_driver_name() == "sqlite" {
        tx.table("forum_topics")
            .where_raw("1 = 0", vec![])
            .update(Values::new().set("id", 0_i64))
            .await?;
    }
    let result = tx
        .scope(async |tx| Ok(append(tx, id, author, reply).await))
        .await?;
    match result {
        Ok(result) => {
            tx.commit().await?;
            Ok(result)
        }
        Err(error) => {
            tx.rollback().await?;
            Err(error)
        }
    }
}

async fn append(
    tx: &mut Transaction,
    id: i64,
    author: i64,
    reply: Reply<'_>,
) -> Result<(i64, bool), HttpError> {
    let topic = replies::lock(tx, id).await?.ok_or(HttpError::NotFound)?;
    let board = topic
        .try_get::<Option<i64>>("board_id")?
        .ok_or(HttpError::NotFound)?;
    let (_, locked) = super::directory::path(board, true, true).await?;
    if let Some(row) = tx
        .table("forum_replies")
        .r#where("topic_id", "=", id)
        .r#where("author_id", "=", author)
        .r#where("request_id", "=", reply.key)
        .first_row()
        .await?
    {
        if row.try_get::<String>("content")? != reply.content
            || row.try_get::<Option<i64>>("quoted_floor")? != reply.quote
        {
            return Err(openrust::abort(409).into());
        }
        return Ok((row.try_get::<i64>("floor")?, false));
    }
    if locked || topic.try_get::<String>("state")? != "open" {
        return Err(openrust::abort(409).into());
    }
    // 只引用已可见的楼层号，避免与先锁回复再锁主题的版主操作交叉加锁。
    if let Some(floor) = reply.quote
        && tx
            .table("forum_replies")
            .r#where("topic_id", "=", id)
            .r#where("floor", "=", floor)
            .r#where("state", "=", "visible")
            .first_row()
            .await?
            .is_none()
    {
        return Err(openrust::abort(422).into());
    }
    let floor = topic
        .try_get::<i64>("reply_count")?
        .checked_add(1)
        .ok_or_else(|| openrust::abort(409))?;
    if replies::insert(tx, id, author, floor, reply).await? != 1 {
        return Err(openrust::abort(409).into());
    }
    Ok((floor, true))
}

pub(crate) async fn moderate(
    mut query: openrust::database::query::Builder<'static>,
    input: openrust_admin::ActionInput,
    state: &str,
) -> Result<(), HttpError> {
    let topic = query
        .clone_query()
        .select(["topic_id"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<i64>("topic_id")?;
    let board = Db::table("forum_topics")?
        .r#where("id", "=", topic)
        .where_null("deleted_at")
        .select(["board_id"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<i64>("board_id")?;
    crate::policies::require_moderator(crate::policies::user(&input.actor)?, board).await?;
    if query.update(Values::new().set("state", state)).await? != 1 {
        return Err(openrust::abort(409).into());
    }
    Ok(())
}
