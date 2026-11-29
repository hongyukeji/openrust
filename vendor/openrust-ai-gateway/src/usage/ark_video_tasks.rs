use openrust::database::{DatabaseError, DatabaseResult, query::Record};

use super::{Settlement, UsageStore};
use crate::managed_keys::{integer, now, text};

const TABLE: &str = "ai_gateway_ark_video_tasks";
pub(crate) const ENDPOINT: &str = "contents/generations/tasks";
pub(crate) const PENDING: &str = "ark_video_pending";

pub(crate) struct ArkVideoTask {
    pub(crate) id: String,
    pub(crate) model: String,
    pub(crate) scope: String,
    pub(crate) upstream_id: String,
}

impl UsageStore {
    pub(crate) async fn reserve_ark_video(
        &self,
        task: &ArkVideoTask,
        owner: &str,
    ) -> DatabaseResult<()> {
        let inserted = self
            .connection
            .table(TABLE)
            .insert(&[Record::from([
                ("id".into(), task.id.as_str().into()),
                ("model".into(), task.model.as_str().into()),
                ("scope".into(), task.scope.as_str().into()),
                ("owner".into(), owner.into()),
            ])])
            .await?;
        if !inserted {
            return Err(DatabaseError::InvalidQuery("无法登记方舟视频任务"));
        }
        Ok(())
    }

    pub(crate) async fn attach_ark_video(
        &self,
        task: &ArkVideoTask,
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
                            .update(Record::from([(
                                "upstream_id".into(),
                                upstream.as_str().into(),
                            )]))
                            .await?;
                        let queued = tx
                            .table(super::TABLE)
                            .r#where("id", "=", attempt.as_str())
                            .r#where("resource_id", "=", id.as_str())
                            .where_not_null("dispatch_started_at")
                            .where_null("finished_at")
                            .update(Record::from([
                                ("outcome".into(), PENDING.into()),
                                ("upstream_request_id".into(), upstream.into()),
                                ("background_poll_at".into(), now().into()),
                            ]))
                            .await?;
                        if attached != 1 || queued != 1 {
                            return Err(DatabaseError::InvalidQuery("方舟视频任务登记状态已改变"));
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await
    }

    pub(crate) async fn finish_ark_video(
        &self,
        task: &ArkVideoTask,
        settlement: Settlement,
    ) -> DatabaseResult<bool> {
        let row = self
            .connection
            .table(super::TABLE)
            .use_write_pdo()
            .select(["id"])
            .r#where("request_id", "=", task.id.as_str())
            .r#where("resource_id", "=", task.id.as_str())
            .r#where("upstream_endpoint", "=", ENDPOINT)
            .r#where("outcome", "=", PENDING)
            .where_null("finished_at")
            .first()
            .await?;
        if let Some(row) = row {
            return self
                .finish_deferred(&text(&row, "id")?, &task.id, ENDPOINT, settlement)
                .await;
        }
        Ok(false)
    }

    pub(crate) async fn ark_video(
        &self,
        owner: &str,
        id: &str,
    ) -> DatabaseResult<Option<ArkVideoTask>> {
        self.find_ark_video(id, Some(owner)).await
    }

    pub(crate) async fn due_ark_videos(
        &self,
        limit: u64,
    ) -> DatabaseResult<Vec<(String, String, i64)>> {
        let at = now();
        // 已登记但未安排轮询的任务也应恢复。
        self.connection
            .table(super::TABLE)
            .r#where("outcome", "=", PENDING)
            .where_null("background_poll_at")
            .where_null("finished_at")
            .update(Record::from([("background_poll_at".into(), at.into())]))
            .await?;
        self.deferred_due(PENDING, at, limit)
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

    pub(crate) async fn claim_ark_video(&self, attempt: &str, due: i64) -> DatabaseResult<bool> {
        self.claim_deferred(PENDING, attempt, due, now().saturating_add(60))
            .await
    }

    pub(crate) async fn find_ark_video(
        &self,
        id: &str,
        owner: Option<&str>,
    ) -> DatabaseResult<Option<ArkVideoTask>> {
        let query = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("id", "=", id)
            .where_not_null("upstream_id");
        let query = if let Some(owner) = owner {
            query.r#where("owner", "=", owner)
        } else {
            query
        };
        let row = query.first().await?;
        let Some(row) = row else { return Ok(None) };
        if text(&row, "id")? != id || owner.is_some_and(|owner| {
            !matches!(row.get("owner"), Some(openrust::database::Value::Text(actual)) if actual == owner)
        }) {
            return Ok(None);
        }
        Ok(Some(ArkVideoTask {
            id: id.into(),
            model: text(&row, "model")?,
            scope: text(&row, "scope")?,
            upstream_id: text(&row, "upstream_id")?,
        }))
    }
}
