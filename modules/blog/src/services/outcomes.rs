use openrust::{
    http::HttpError,
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
};
use openrust_admin::{AdminRecipient, Change, Operation};
use serde_json::json;

struct Outcome {
    title: &'static str,
    article: i64,
    revision: i64,
}

impl Notification for Outcome {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("blog.review".into()),
            data: json!({"title":self.title,"resource":"blog-articles",
                "body":format!("文章 #{} · 送审版本 #{}",self.article,self.revision)}),
            read_at: None,
        }))
    }
}

// 当前修订已锁定并通过版本检查。站内信和审核共用默认数据库事务，不向外部投递。
pub(crate) async fn notify_author(change: &Change) -> Result<(), HttpError> {
    let title = match change.operation {
        Operation::Action("publish") => "文章已发布",
        Operation::Action("withdraw") => "文章已撤稿",
        Operation::Action("reject") => "文章已退回修改",
        _ => return Ok(()),
    };
    let row = crate::repositories::publications::outcome(change.id)
        .await?
        .ok_or_else(|| openrust::abort(409))?;
    AdminRecipient(row.try_get::<i64>("editor_id")?)
        .notify(&Outcome {
            title,
            article: row.try_get::<i64>("article_id")?,
            revision: row.try_get::<i64>("revision")?,
        })
        .await
        .map_err(|_| openrust::abort_with(500, "无法保存文章审核通知"))?;
    Ok(())
}
