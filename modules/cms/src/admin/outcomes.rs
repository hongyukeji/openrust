use openrust::{
    http::HttpError,
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
};
use openrust_admin::{AdminRecipient, Change, Operation};
use serde_json::json;

struct Outcome {
    title: &'static str,
    entry: i64,
    revision: i64,
}

impl Notification for Outcome {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("cms.review".into()),
            data: json!({"title":self.title,"resource":"cms-entries",
                "body":format!("内容 #{} · 送审版本 #{}",self.entry,self.revision)}),
            read_at: None,
        }))
    }
}

// 当前修订已锁定并通过版本检查。站内信和审核共用默认数据库事务，不向外部投递。
pub(crate) async fn notify_author(change: &Change) -> Result<(), HttpError> {
    let title = match change.operation {
        Operation::Action("publish") => "内容已发布",
        Operation::Action("withdraw") => "内容已撤稿",
        Operation::Action("reject") => "内容已退回修改",
        _ => return Ok(()),
    };
    let row = crate::repositories::reviews::outcome(change.id)
        .await?
        .ok_or_else(|| openrust::abort(409))?;
    AdminRecipient(row.try_get::<i64>("editor_id")?)
        .notify(&Outcome {
            title,
            entry: row.try_get::<i64>("entry_id")?,
            revision: row.try_get::<i64>("revision")?,
        })
        .await
        .map_err(|_| openrust::abort_with(500, "无法保存内容审核通知"))?;
    Ok(())
}

// 收件先独立持久化。分派和通知共享写事务，失败后沿用同一修订重试，无须访客重提。
struct Assignment(i64);
impl Notification for Assignment {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }
    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("cms.inquiry".into()),
            data: json!({"title":"有新的产品咨询","resource":"cms-submissions","body":format!("收件编号 #{}",self.0)}),
            read_at: None,
        }))
    }
}
pub(crate) async fn notify_assignee(target: i64, id: i64) -> Result<(), HttpError> {
    AdminRecipient(target)
        .notify(&Assignment(id))
        .await
        .map_err(|_| openrust::abort_with(500, "无法保存咨询分派通知").into())
}
