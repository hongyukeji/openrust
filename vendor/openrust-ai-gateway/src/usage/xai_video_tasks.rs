use openrust::database::{DatabaseError, DatabaseResult, query::Record};

use super::{Settlement, UsageStore};
use crate::managed_keys::text;

const TABLE: &str = "ai_gateway_xai_video_tasks";

pub(crate) struct VideoTask {
    pub(crate) id: String,
    pub(crate) owner: String,
    pub(crate) model: String,
    pub(crate) scope: String,
    pub(crate) operation: String,
    pub(crate) upstream_id: String,
}

impl UsageStore {
    pub(crate) async fn finish_xai_video(
        &self,
        task: &VideoTask,
        settlement: Settlement,
    ) -> DatabaseResult<()> {
        let row = self
            .connection
            .table(super::TABLE)
            .use_write_pdo()
            .select(["id"])
            .r#where("request_id", "=", task.id.as_str())
            .r#where("resource_id", "=", task.id.as_str())
            .r#where("endpoint", "=", "videos")
            .r#where(
                "upstream_endpoint",
                "=",
                settlement.upstream_endpoint.as_str(),
            )
            .where_null("finished_at")
            .first()
            .await?;
        if let Some(row) = row {
            let operation = settlement.upstream_endpoint.clone();
            self.finish_deferred(&text(&row, "id")?, &task.id, &operation, settlement)
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn reserve_xai_video(&self, task: &VideoTask) -> DatabaseResult<()> {
        let record = Record::from([
            ("id".into(), task.id.as_str().into()),
            ("owner".into(), task.owner.as_str().into()),
            ("model".into(), task.model.as_str().into()),
            ("scope".into(), task.scope.as_str().into()),
            ("operation".into(), task.operation.as_str().into()),
        ]);
        if !self.connection.table(TABLE).insert(&[record]).await? {
            return Err(DatabaseError::InvalidQuery("视频任务登记失败"));
        }
        Ok(())
    }

    pub(crate) async fn attach_xai_video(&self, task: &VideoTask) -> DatabaseResult<()> {
        let changed = self
            .connection
            .table(TABLE)
            .r#where("id", "=", task.id.as_str())
            .where_null("upstream_id")
            .update(Record::from([(
                "upstream_id".into(),
                task.upstream_id.as_str().into(),
            )]))
            .await?;
        if changed != 1 {
            return Err(DatabaseError::InvalidQuery("视频任务登记状态已改变"));
        }
        Ok(())
    }

    pub(crate) async fn xai_video(
        &self,
        owner: &str,
        id: &str,
    ) -> DatabaseResult<Option<VideoTask>> {
        let row = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("id", "=", id)
            .r#where("owner", "=", owner)
            .where_not_null("upstream_id")
            .first()
            .await?;
        let Some(row) = row else { return Ok(None) };
        let task = VideoTask {
            id: text(&row, "id")?,
            owner: text(&row, "owner")?,
            model: text(&row, "model")?,
            scope: text(&row, "scope")?,
            operation: text(&row, "operation")?,
            upstream_id: text(&row, "upstream_id")?,
        };
        Ok((task.id == id && task.owner == owner).then_some(task))
    }
}
