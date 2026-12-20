use crate::{admin::Reviews, repositories::reviews, services::schedules};
use openrust::queue;
use openrust_admin::ScheduledAction;

// 队列只携带审核记录编号和版本，绝不从载荷恢复权限或正文。
#[derive(queue::Queueable)]
pub(crate) struct Publish {
    pub(crate) id: i64,
    pub(crate) version: i64,
}

#[queue::job(
    name = "cms.publish",
    unique_for = 2.minutes(),
    tries = 3,
    backoff = [1.seconds(), 5.seconds()]
)]
impl Publish {
    fn unique_id(&self) -> String {
        format!("{}:{}", self.id, self.version)
    }
    async fn handle(self) -> openrust::Result<()> {
        let Some(row) = reviews::context(self.id, self.version, &schedules::now()).await? else {
            return Ok(());
        };
        let raw = row.try_get::<String>("publication_context")?;
        let action: ScheduledAction = serde_json::from_str(&raw)?;
        if action
            .execute::<Reviews>("publish", self.id, self.version)
            .await
            .is_err()
            && reviews::context(self.id, self.version, &schedules::now())
                .await?
                .is_some()
        {
            return Err(openrust::Error::msg(
                "定时发布失败，请检查审核权限、内容状态与数据库连接",
            ));
        }
        Ok(())
    }
}
