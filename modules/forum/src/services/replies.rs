use crate::{
    admin::{FILES, Replies},
    repositories::replies,
};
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
            attachments: input.get("attachment_ids"),
        })
    }
}

pub(crate) async fn page(
    id: i64,
    reader: Option<i64>,
    after: i64,
) -> Result<Vec<Value>, HttpError> {
    let member = reader.is_some();
    let topic = replies::readable(member)?
        .select(["board_id"])
        .r#where("id", "=", id)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    super::directory::path(topic.try_get("board_id")?, member, false).await?;
    super::sanctions::read(topic.try_get("board_id")?, reader).await?;
    let mut items = entries(id, member, after, None).await?;
    items.truncate(30);
    Ok(items)
}

pub(super) async fn entries(
    id: i64,
    member: bool,
    after: i64,
    reader: Option<i64>,
) -> Result<Vec<Value>, HttpError> {
    let mut items = vec![];
    let rows = replies::page(id, member, after).await?;
    let links = super::attachments::for_page(&rows).await?;
    for (row, files) in rows.into_iter().zip(links) {
        let mut item = json!({
            "attachments":files,
            "floor":row.try_get::<i64>("floor")?,
            "quoted_floor":row.try_get::<Option<i64>>("quoted_floor")?,
            "content":row.try_get::<String>("content")?,
            "created_at":row.try_get::<String>("created_at")?,
        });
        if let Some(id) = reader {
            let own = id == row.try_get::<i64>("author_id")?;
            item["author"] = row.try_get::<i64>("author_id")?.into();
            item["reportable"] = (!own).into();
            item["editable"] = own.into();
            if own {
                item["version"] = row.try_get::<i64>("revision")?.into();
            }
        }
        items.push(item);
    }
    Ok(items)
}

pub(crate) async fn create(
    id: i64,
    author: i64,
    reply: Reply<'_>,
) -> Result<(i64, bool, bool), HttpError> {
    super::write(async |tx| append(tx, id, author, reply).await).await
}

async fn append(
    tx: &mut Transaction,
    id: i64,
    author: i64,
    reply: Reply<'_>,
) -> Result<(i64, bool, bool), HttpError> {
    let topic = replies::lock(tx, id).await?.ok_or(HttpError::NotFound)?;
    let board = topic
        .try_get::<Option<i64>>("board_id")?
        .ok_or(HttpError::NotFound)?;
    let (_, locked, review) = super::directory::path(board, true, true).await?;
    super::sanctions::participate(board, author, false).await?;
    if let Some(row) = tx
        .table("forum_replies")
        .r#where("topic_id", "=", id)
        .r#where("author_id", "=", author)
        .r#where("request_id", "=", reply.key)
        .first_row()
        .await?
    {
        // 重试匹配最初提交的正文，编辑不会使旧请求失去幂等性，也不能用新正文冒充原请求。
        let original = if let Some(first) = replies::history(row.try_get("id")?)?
            .select(["content"])
            .order_by("revision")
            .first_row()
            .await?
        {
            first.try_get::<String>("content")?
        } else {
            row.try_get::<String>("content")?
        };
        let record = row.try_get::<i64>("id")?;
        let links = FILES.linked_files::<Replies>(&[(record, author)]).await?;
        let existing = links
            .get(&record)
            .into_iter()
            .flat_map(|m| m.keys().copied())
            .collect::<Vec<_>>();
        let mut incoming = reply
            .attachments
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|v| v.as_i64().unwrap_or_default())
            .collect::<Vec<_>>();
        incoming.sort_unstable();
        if existing != incoming
            || original != reply.content
            || row.try_get::<Option<i64>>("quoted_floor")? != reply.quote
        {
            return Err(openrust::abort(409).into());
        }
        return Ok((
            row.try_get::<i64>("floor")?,
            false,
            row.try_get::<String>("state")? == "pending",
        ));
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
    let review = super::posting::review(author, "", reply.content).await? || review;
    let content = reply.content;
    let files = reply.attachments;
    let (record, updated) = replies::insert(tx, id, author, floor, reply, review).await?;
    if updated != 1 {
        return Err(openrust::abort(409).into());
    }
    if let Some(files) = files {
        FILES
            .attach_files::<Replies>(tx, record, author, files)
            .await?;
    }
    if !review {
        super::inbox::published(id, board, Some(record), author, content).await?;
    }
    Ok((floor, true, review))
}

pub(crate) async fn moderate(
    mut query: openrust::database::query::Builder<'static>,
    input: openrust_admin::ActionInput,
    state: &str,
) -> Result<(), HttpError> {
    let row = query
        .clone_query()
        .select(["topic_id", "author_id", "state", "content"])
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?;
    let topic = row.try_get::<i64>("topic_id")?;
    let board = Db::table("forum_topics")?
        .r#where("id", "=", topic)
        .where_null("deleted_at")
        .select(["board_id"])
        .lock_for_update()
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<i64>("board_id")?;
    let actor = crate::policies::user(&input.actor)?;
    crate::policies::require_moderator(actor, board).await?;
    if row.try_get::<String>("state")? == "pending" {
        super::reject_self_review(&row, actor)?;
        if state == "visible" {
            super::available(board).await?;
        }
        query = query.r#where("state", "=", "pending");
    }
    if query
        .update(
            Values::new()
                .set("screening", openrust::database::Value::Null)
                .set("state", state),
        )
        .await?
        != 1
    {
        return Err(openrust::abort(409).into());
    }
    if state == "visible"
        && row.try_get::<String>("state")? == "pending"
        && !replies::history(input.id)?.exists().await?
    {
        super::inbox::published(
            topic,
            board,
            Some(input.id),
            row.try_get("author_id")?,
            &row.try_get::<String>("content")?,
        )
        .await?;
    }
    Ok(())
}

pub(crate) async fn edit(
    topic: i64,
    floor: i64,
    author: i64,
    version: i64,
    content: &str,
) -> Result<bool, HttpError> {
    let content = content.trim();
    if content.is_empty() || content.chars().count() > 20000 || content.contains('\0') {
        return Err(openrust::abort(422).into());
    }
    super::write(async |tx| {
        // 与版主管理保持相同锁序，先锁具体回复，再核对所属主题和当前版块。
        let row = tx
            .table("forum_replies")
            .r#where("topic_id", "=", topic)
            .r#where("floor", "=", floor)
            .r#where("author_id", "=", author)
            .r#where("state", "=", "visible")
            .select(["id", "revision", "content"])
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let current = replies::lock(tx, topic).await?.ok_or(HttpError::NotFound)?;
        let board = current.try_get("board_id")?;
        let review = super::available(board).await?;
        super::sanctions::participate(board, author, false).await?;
        if current.try_get::<String>("state")? != "open"
            || row.try_get::<i64>("revision")? != version
        {
            return Err(openrust::abort(409).into());
        }
        let previous = row.try_get::<String>("content")?;
        if previous == content {
            return Ok(false);
        }
        let review = super::posting::review(author, "", content).await? || review;
        let id = row.try_get::<i64>("id")?;
        tx.table("forum_reply_revisions")
            .insert(
                Values::new()
                    .set("reply_id", id)
                    .set("revision", version)
                    .set("editor_id", author)
                    .set("content", previous)
                    .set("edited_at", openrust::now().timestamp().to_string()),
            )
            .await?;
        if tx
            .table("forum_replies")
            .r#where("id", "=", id)
            .r#where("revision", "=", version)
            .update(
                Values::new()
                    .set("content", content)
                    .set("state", if review { "pending" } else { "visible" })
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
        Ok(review)
    })
    .await
}
