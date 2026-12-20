use crate::repositories::inbox;
use openrust::{
    database::Row,
    http::HttpError,
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
};
use openrust_admin::AdminRecipient;
use serde_json::{Value, json};

struct Interaction {
    article: i64,
    comment: i64,
}
impl Notification for Interaction {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some(inbox::KIND.into()),
            read_at: None,
            data: json!({"article":self.article,"comment":self.comment,"title":"博客互动",
                "body":format!("文章 #{} · 新评论 #{}",self.article,self.comment)}),
        }))
    }
}

// 只在首次通过审核的事务中写入，失败由资源事务一并回滚。通知不复制评论或原文。
pub(crate) async fn approved(comment: i64, row: &Row) -> Result<(), HttpError> {
    let article = row.try_get::<i64>("article_id")?;
    let notice = Interaction { article, comment };
    for user in inbox::recipients(
        article,
        row.try_get("parent_id")?,
        row.try_get("author_id")?,
    )
    .await?
    {
        AdminRecipient(user)
            .notify(&notice)
            .await
            .map_err(|_| openrust::abort_with(500, "无法保存互动通知"))?;
    }
    Ok(())
}

pub(crate) async fn page(user: i64, page: u64) -> Result<Value, HttpError> {
    let rows = inbox::page(user, (page - 1) * 20).await?;
    let next = if rows.len() > 20 { page + 1 } else { 0 };
    let mut items = Vec::new();
    for row in rows.into_iter().take(20) {
        let data: Value = serde_json::from_str(&row.try_get::<String>("data")?)
            .map_err(|_| openrust::abort(500))?;
        let id = row.try_get::<String>("id")?;
        let read = !matches!(
            row.try_get::<openrust::database::Value>("read_at")?,
            openrust::database::Value::Null
        );
        items
            .push(json!({"id":id,"article":data["article"],"comment":data["comment"],"read":read}));
    }
    Ok(json!({"items":items,"empty":items.is_empty(),"previous":page-1,"next":next}))
}

pub(crate) async fn mark(user: i64, id: &str) -> Result<(), HttpError> {
    let mut entry = AdminRecipient(user)
        .route()
        .find(id)
        .await
        .map_err(|_| openrust::abort(500))?
        .filter(|n| n.kind == inbox::KIND)
        .ok_or(HttpError::NotFound)?;
    entry
        .mark_as_read()
        .await
        .map_err(|_| openrust::abort(500).into())
}
