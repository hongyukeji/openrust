use openrust::database::{DatabaseError, DatabaseResult, Row, Value as SqlValue, query::Record};
use serde_json::{Value, json};

use crate::managed_keys::{integer, now, text};

use super::UsageStore;

const TABLE: &str = "ai_gateway_image_tasks";
pub(crate) const EXECUTION_SECONDS: u64 = 300;
const CLAIM_SECONDS: i64 = EXECUTION_SECONDS as i64 + 60;

impl UsageStore {
    pub(crate) async fn queue_image_task(
        &self,
        id: &str,
        owner: &str,
        at: i64,
    ) -> DatabaseResult<bool> {
        self.connection
            .table(TABLE)
            .insert(&[Record::from([
                ("id".into(), id.into()),
                ("owner".into(), owner.into()),
                ("status".into(), "queued".into()),
                ("created_at".into(), at.into()),
                ("expires_at".into(), at.saturating_add(86_400).into()),
            ])])
            .await
    }

    pub(crate) async fn queued_image_tasks(&self, limit: u64) -> DatabaseResult<Vec<Row>> {
        self.connection
            .table(TABLE)
            .use_write_pdo()
            .select(["id", "owner"])
            .r#where("status", "=", "queued")
            .r#where("expires_at", ">", now())
            .order_by("created_at", "asc")
            .order_by("id", "asc")
            .limit(limit)
            .get()
            .await
    }

    pub(crate) async fn claim_image_task(&self, id: &str) -> DatabaseResult<bool> {
        let at = now();
        Ok(self
            .connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "queued")
            .r#where("expires_at", ">", at)
            .update(Record::from([
                ("status".into(), "processing".into()),
                ("expires_at".into(), at.saturating_add(86_400).into()),
                (
                    "claim_deadline".into(),
                    at.saturating_add(CLAIM_SECONDS).into(),
                ),
            ]))
            .await?
            == 1)
    }

    pub(crate) async fn settle_image_task(
        &self,
        id: &str,
        status: i64,
        response: Value,
    ) -> DatabaseResult<()> {
        let at = now();
        let outcome = if (200..300).contains(&status) {
            "completed"
        } else {
            "failed"
        };
        let mut query = self
            .connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "processing")
            .r#where("claim_deadline", ">", at)
            .r#where("expires_at", ">", at);
        if outcome == "failed" {
            query = query.where_null("response");
        }
        let changed = query
            .update(Record::from([
                ("status".into(), outcome.into()),
                ("completed_at".into(), at.into()),
                ("expires_at".into(), at.saturating_add(86_400).into()),
                ("http_status".into(), status.into()),
                ("response".into(), response.to_string().into()),
            ]))
            .await?;
        if changed != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        Ok(())
    }

    pub(super) async fn checkpoint_image_task(
        transaction: &mut openrust::database::Transaction,
        id: &str,
        status: i64,
        checkpoint: Value,
    ) -> DatabaseResult<bool> {
        let at = now();
        Ok(transaction
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "processing")
            .r#where("claim_deadline", ">", at)
            .r#where("expires_at", ">", at)
            .update(Record::from([
                ("http_status".into(), status.into()),
                ("response".into(), checkpoint.to_string().into()),
            ]))
            .await?
            == 1)
    }

    pub(crate) async fn interrupted_image_tasks(
        &self,
        at: i64,
        limit: u64,
    ) -> DatabaseResult<Vec<Row>> {
        self.connection
            .table(TABLE)
            .use_write_pdo()
            .select(["id", "http_status", "response"])
            .r#where("status", "=", "processing")
            .r#where("claim_deadline", "<=", at)
            .r#where("expires_at", ">", at)
            .order_by("claim_deadline", "asc")
            .order_by("id", "asc")
            .limit(limit)
            .get()
            .await
    }

    pub(crate) async fn close_interrupted_image_task(
        &self,
        id: &str,
        at: i64,
        result: Option<(i64, Value)>,
    ) -> DatabaseResult<bool> {
        let (status, body) = result.unwrap_or_else(|| {
            (
                502,
                json!({"code":"image_task_interrupted","message":"图片任务执行中断，结果待核对"}),
            )
        });
        let outcome = if (200..300).contains(&status) {
            "completed"
        } else {
            "failed"
        };
        Ok(self
            .connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "processing")
            .r#where("claim_deadline", "<=", at)
            .r#where("expires_at", ">", at)
            .update(Record::from([
                ("status".into(), outcome.into()),
                ("completed_at".into(), at.into()),
                ("expires_at".into(), at.saturating_add(86_400).into()),
                ("http_status".into(), status.into()),
                ("response".into(), body.to_string().into()),
            ]))
            .await?
            == 1)
    }

    pub(crate) async fn expired_image_tasks(
        &self,
        at: i64,
        limit: u64,
    ) -> DatabaseResult<Vec<Row>> {
        self.connection
            .table(TABLE)
            .use_write_pdo()
            .select(["id", "status"])
            .r#where("expires_at", "<=", at)
            .order_by("expires_at", "asc")
            .order_by("id", "asc")
            .limit(limit)
            .get()
            .await
    }

    pub(crate) async fn retire_image_task(&self, id: &str, at: i64) -> DatabaseResult<bool> {
        Ok(self
            .connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("expires_at", "<=", at)
            .r#where("status", "!=", "expired")
            .update(Record::from([("status".into(), "expired".into())]))
            .await?
            == 1)
    }

    pub(crate) async fn remove_expired_image_task(&self, id: &str) -> DatabaseResult<u64> {
        self.connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "expired")
            .delete()
            .await
    }

    pub(crate) async fn image_task(&self, id: &str, owner: &str) -> DatabaseResult<Option<Value>> {
        let row = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("id", "=", id)
            .r#where("owner", "=", owner)
            .r#where("expires_at", ">", now())
            .first()
            .await?;
        row.map(|row| {
            let status = text(&row, "status")?;
            let mut data = json!({
                "id":id, "task_id":id, "object":"image.generation.task",
                "status":if status == "queued" {"processing"} else {status.as_str()},
                "created_at":integer(&row, "created_at")?.ok_or(DatabaseError::InvalidScalar)?,
                "expires_at":integer(&row, "expires_at")?.ok_or(DatabaseError::InvalidScalar)?,
            });
            let field = match status.as_str() {
                "queued" | "processing" => return Ok(data),
                "completed" => "result",
                "failed" => "error",
                _ => return Err(DatabaseError::InvalidScalar),
            };
            let Some(SqlValue::Text(body)) = row.get("response") else {
                return Err(DatabaseError::InvalidScalar);
            };
            data[field] =
                serde_json::from_str::<Value>(body).map_err(|_| DatabaseError::InvalidScalar)?;
            data["completed_at"] = integer(&row, "completed_at")?
                .ok_or(DatabaseError::InvalidScalar)?
                .into();
            data["http_status"] = integer(&row, "http_status")?
                .ok_or(DatabaseError::InvalidScalar)?
                .into();
            if field == "result"
                && let Some(url) = data["result"]["data"][0]["url"].as_str()
            {
                data["image_url"] = url.to_owned().into();
            }
            Ok(data)
        })
        .transpose()
    }
}
