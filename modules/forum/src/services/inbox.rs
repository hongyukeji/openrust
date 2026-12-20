use crate::repositories::{inbox, replies};
use openrust::{
    http::HttpError,
    notifications::{
        DatabaseNotification, Notifiable, Notification, NotificationResult,
        messages::DatabaseMessage,
    },
};
use openrust_admin::AdminRecipient;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const KIND: &str = "forum.interaction";
struct Activity {
    topic: i64,
    reply: Option<i64>,
    mentioned: bool,
}
impl Notification for Activity {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some(KIND.into()),
            read_at: None,
            data: json!({"topic":self.topic,"reply":self.reply,"mentioned":self.mentioned,
       "title":"论坛互动","body":if self.mentioned{"有人提及了你"}else{"关注的主题有新回复"}}),
        }))
    }
}

// 显示名可能重名，使用明确的成员编号，不从邮箱、URL 或普通数字中推断接收人。
fn mentions(text: &str) -> BTreeSet<i64> {
    let mut ids = BTreeSet::new();
    for (start, _) in text.match_indices("@#") {
        if text[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '/' | '@'))
        {
            continue;
        }
        let tail = &text[start + 2..];
        let end = tail.bytes().take_while(u8::is_ascii_digit).count();
        if end == 0
            || tail.starts_with('0')
            || tail[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        if let Ok(id) = tail[..end].parse::<i64>() {
            ids.insert(id);
        }
        if ids.len() == 10 {
            break;
        }
    }
    ids
}

// 与首次可见的状态变更共用事务。会员同时被提及和关注时只产生一条提醒。
pub(crate) async fn published(
    topic: i64,
    board: i64,
    reply: Option<i64>,
    author: i64,
    text: &str,
) -> Result<(), HttpError> {
    let ids = mentions(text);
    if reply.is_none() && ids.is_empty() {
        return Ok(());
    }
    let mut after = 0;
    loop {
        let users = inbox::recipients(board, topic, author, &ids, after).await?;
        let more = users.len() == 100;
        for user in users {
            after = user;
            AdminRecipient(user)
                .notify(&Activity {
                    topic,
                    reply,
                    mentioned: ids.contains(&user),
                })
                .await
                .map_err(|_| openrust::abort_with(500, "无法保存论坛通知"))?;
        }
        if !more {
            break;
        }
    }
    Ok(())
}

pub(crate) async fn page(user: i64, page: u32, unread: bool) -> Result<Value, HttpError> {
    let route = AdminRecipient(user).route();
    let mut query = route
        .notifications()
        .map_err(|_| openrust::abort(500))?
        .use_write_connection()
        .r#where("type", "=", KIND);
    if unread {
        query = query.where_null("read_at")
    }
    let rows = query
        .select(["id", "data", "read_at"])
        .order_by_desc("id")
        .offset(u64::from(page - 1) * 20)
        .limit(21)
        .get_rows()
        .await?;
    let next = if rows.len() > 20 {
        u64::from(page) + 1
    } else {
        0
    };
    let mut items = Vec::new();
    for row in rows.into_iter().take(20) {
        let data: Value = serde_json::from_str(&row.try_get::<String>("data")?)
            .map_err(|_| openrust::abort(500))?;
        let read = !matches!(
            row.try_get::<openrust::database::Value>("read_at")?,
            openrust::database::Value::Null
        );
        items.push(
            json!({"id":row.try_get::<String>("id")?,"read":read,"mentioned":data["mentioned"]}),
        );
    }
    let labels = super::directory::labels()?;
    Ok(
        json!({"heading":labels["inbox"],"labels":labels,"trail":[],"locked":false,"items":items,"empty":items.is_empty(),"previous":page-1,"next":next,"unread":u8::from(unread)}),
    )
}

async fn entry(user: i64, id: &str) -> Result<DatabaseNotification, HttpError> {
    AdminRecipient(user)
        .route()
        .find(id)
        .await
        .map_err(|_| openrust::abort(500))?
        .filter(|n| n.kind == KIND)
        .ok_or(HttpError::NotFound)
}

pub(crate) async fn mark(user: i64, id: &str) -> Result<(), HttpError> {
    entry(user, id)
        .await?
        .mark_as_read()
        .await
        .map_err(|_| openrust::abort(500).into())
}

// 不缓存通知发出时的版块、楼层或正文。合并后按回复主键重新定位。
pub(crate) async fn destination(user: i64, id: &str) -> Result<(i64, i64), HttpError> {
    let item = entry(user, id).await?;
    let (topic, floor) = if let Some(reply) = item.data["reply"].as_i64() {
        let row = inbox::reply(reply).await?.ok_or(HttpError::NotFound)?;
        (
            row.try_get::<i64>("topic_id")?,
            row.try_get::<i64>("floor")?,
        )
    } else {
        let topic = item.data["topic"].as_i64().ok_or(HttpError::NotFound)?;
        if let Some(target) = super::merge::redirect(topic, Some(user)).await? {
            return Ok(target);
        }
        (topic, 0)
    };
    let board = replies::readable(true)?
        .select(["board_id"])
        .r#where("id", "=", topic)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<i64>("board_id")?;
    super::directory::path(board, true, false).await?;
    super::sanctions::read(board, Some(user)).await?;
    Ok((topic, floor))
}
