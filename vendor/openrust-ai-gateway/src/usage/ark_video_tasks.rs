use openrust::database::{DatabaseError, DatabaseResult, query::Record};

use super::UsageStore;
use crate::managed_keys::text;

const TABLE: &str = "ai_gateway_ark_video_tasks";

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

    pub(crate) async fn attach_ark_video(&self, task: &ArkVideoTask) -> DatabaseResult<()> {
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
            return Err(DatabaseError::InvalidQuery("方舟视频任务登记状态已改变"));
        }
        Ok(())
    }

    pub(crate) async fn ark_video(
        &self,
        owner: &str,
        id: &str,
    ) -> DatabaseResult<Option<ArkVideoTask>> {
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
        if text(&row, "id")? != id || text(&row, "owner")? != owner {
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
