use openrust::database::{DatabaseError, DatabaseResult, Value as SqlValue};
use serde_json::{Value, json};

use crate::managed_keys::{integer, now, text};

use super::UsageStore;

impl UsageStore {
    pub(crate) async fn image_task(&self, id: &str, owner: &str) -> DatabaseResult<Option<Value>> {
        let row = self
            .connection
            .table("ai_gateway_image_tasks")
            .use_write_pdo()
            .r#where("id", "=", id)
            .r#where("owner", "=", owner)
            .r#where("expires_at", ">", now())
            .first()
            .await?;
        row.map(|row| {
            let status = text(&row, "status")?;
            let mut data = json!({
                "id":id, "task_id":id, "object":"image.generation.task", "status":status,
                "created_at":integer(&row, "created_at")?.ok_or(DatabaseError::InvalidScalar)?,
                "expires_at":integer(&row, "expires_at")?.ok_or(DatabaseError::InvalidScalar)?,
            });
            let field = match status.as_str() {
                "processing" => return Ok(data),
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
