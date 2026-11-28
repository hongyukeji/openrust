use openrust::database::{DatabaseError, DatabaseResult, query::Record};

use super::{Settlement, UsageStore};
use crate::managed_keys::{integer, text};

const TABLE: &str = "ai_gateway_xai_video_tasks";
const PENDING: &str = "video_pending";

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

    pub(crate) async fn attach_xai_video(
        &self,
        task: &VideoTask,
        attempt: &str,
    ) -> DatabaseResult<()> {
        let (id, upstream, attempt) = (
            task.id.clone(),
            task.upstream_id.clone(),
            attempt.to_owned(),
        );
        self.connection
            .transaction(
                move |tx| {
                    let (id, upstream, attempt) = (id.clone(), upstream.clone(), attempt.clone());
                    Box::pin(async move {
                        let attached = tx
                            .table(TABLE)
                            .r#where("id", "=", id.as_str())
                            .where_null("upstream_id")
                            .update(Record::from([("upstream_id".into(), upstream.into())]))
                            .await?;
                        let queued = tx
                            .table(super::TABLE)
                            .r#where("id", "=", attempt.as_str())
                            .r#where("resource_id", "=", id.as_str())
                            .where_not_null("dispatch_started_at")
                            .where_null("finished_at")
                            .update(Record::from([
                                ("outcome".into(), PENDING.into()),
                                ("background_poll_at".into(), super::now().into()),
                            ]))
                            .await?;
                        if attached != 1 || queued != 1 {
                            return Err(DatabaseError::InvalidQuery("视频任务登记状态已改变"));
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await
    }

    pub(crate) async fn due_xai_videos(
        &self,
        limit: u64,
    ) -> DatabaseResult<Vec<(String, String, i64)>> {
        self.deferred_due(PENDING, super::now(), limit)
            .await?
            .iter()
            .map(|row| {
                Ok((
                    text(row, "id")?,
                    text(row, "resource_id")?,
                    integer(row, "background_poll_at")?.ok_or(DatabaseError::InvalidScalar)?,
                ))
            })
            .collect()
    }

    pub(crate) async fn claim_xai_video(&self, attempt: &str, due: i64) -> DatabaseResult<bool> {
        self.claim_deferred(PENDING, attempt, due, super::now().saturating_add(60))
            .await
    }

    pub(crate) async fn xai_video_for_recovery(
        &self,
        id: &str,
    ) -> DatabaseResult<Option<VideoTask>> {
        self.connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("id", "=", id)
            .where_not_null("upstream_id")
            .first()
            .await?
            .as_ref()
            .map(video_task)
            .transpose()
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
        let task = video_task(&row)?;
        Ok((task.id == id && task.owner == owner).then_some(task))
    }
}

fn video_task(row: &openrust::database::Row) -> DatabaseResult<VideoTask> {
    Ok(VideoTask {
        id: text(&row, "id")?,
        owner: text(&row, "owner")?,
        model: text(&row, "model")?,
        scope: text(&row, "scope")?,
        operation: text(&row, "operation")?,
        upstream_id: text(&row, "upstream_id")?,
    })
}
