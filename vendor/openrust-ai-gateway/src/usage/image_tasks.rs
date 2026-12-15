use openrust::database::{
    DatabaseError, DatabaseResult, Row, Transaction, Value as SqlValue,
    query::{Builder, Record},
};
use serde_json::{Value, json};

use crate::{
    budget::{self, BudgetReservations},
    managed_keys::{integer, now, text},
};

use super::UsageStore;

const TABLE: &str = "ai_gateway_image_tasks";
pub(crate) const EXECUTION_SECONDS: u64 = 300;
const DISPATCH_RETRY_SECONDS: i64 = 300;
const CLAIM_SECONDS: i64 = EXECUTION_SECONDS as i64 + 60;

impl UsageStore {
    pub(crate) async fn queue_image_task(
        &self,
        id: &str,
        owner: &str,
        at: i64,
        budget: BudgetReservations,
    ) -> DatabaseResult<bool> {
        let mut record = Record::from([
            ("id".into(), id.into()),
            ("owner".into(), owner.into()),
            ("status".into(), "queued".into()),
            ("created_at".into(), at.into()),
            ("expires_at".into(), at.saturating_add(86_400).into()),
        ]);
        let holds: Vec<_> = [&budget.group, &budget.account]
            .into_iter()
            .flatten()
            .map(|hold| (&hold.id, hold.atoms))
            .collect();
        if !holds.is_empty() {
            record.insert("budget_hold".into(), json!(holds).to_string().into());
        }
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let budget = budget.clone();
                    let record = record.clone();
                    Box::pin(async move {
                        for hold in [&budget.group, &budget.account].into_iter().flatten() {
                            hold.reserve(transaction).await?;
                        }
                        if !transaction.table(TABLE).insert(&[record]).await? {
                            return Err(DatabaseError::InvalidScalar);
                        }
                        Ok(true)
                    })
                },
                3,
            )
            .await
    }

    pub(crate) async fn undispatched_image_tasks(&self, limit: u64) -> DatabaseResult<Vec<Row>> {
        self.connection
            .table(TABLE)
            .use_write_pdo()
            .select(["id"])
            .r#where("status", "=", "queued")
            .r#where("expires_at", ">", now())
            .where_nested(|query| {
                query
                    .where_null("claim_deadline")
                    .or_where("claim_deadline", "<=", now())
            })
            .order_by_column("created_at", "asc")
            .order_by_column("id", "asc")
            .limit(limit)
            .get_rows()
            .await
    }

    // queued 的截止时间限制重复派发频率，processing 的截止时间保护业务结算。
    pub(crate) async fn reserve_image_dispatch(&self, id: &str) -> DatabaseResult<bool> {
        let at = now();
        Ok(self
            .connection
            .table(TABLE)
            .r#where("id", "=", id)
            .r#where("status", "=", "queued")
            .r#where("expires_at", ">", at)
            .where_nested(|query| {
                query
                    .where_null("claim_deadline")
                    .or_where("claim_deadline", "<=", at)
            })
            .update(Record::from([(
                "claim_deadline".into(),
                at.saturating_add(DISPATCH_RETRY_SECONDS).into(),
            )]))
            .await?
            == 1)
    }

    pub(crate) async fn image_task_owner(&self, id: &str) -> DatabaseResult<String> {
        let row = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .select(["owner"])
            .r#where("id", "=", id)
            .first_row()
            .await?
            .ok_or(DatabaseError::InvalidScalar)?;
        text(&row, "owner")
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
        let changed = self
            .change_image_task(
                id,
                move |query| {
                    let query = query
                        .r#where("status", "=", "processing")
                        .r#where("claim_deadline", ">", at)
                        .r#where("expires_at", ">", at);
                    if outcome == "failed" {
                        query.where_null("response")
                    } else {
                        query
                    }
                },
                Record::from([
                    ("status".into(), outcome.into()),
                    ("completed_at".into(), at.into()),
                    ("expires_at".into(), at.saturating_add(86_400).into()),
                    ("http_status".into(), status.into()),
                    ("response".into(), response.to_string().into()),
                ]),
            )
            .await?;
        if !changed {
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
            .order_by_column("claim_deadline", "asc")
            .order_by_column("id", "asc")
            .limit(limit)
            .get_rows()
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
        self.change_image_task(
            id,
            move |query| {
                query
                    .r#where("status", "=", "processing")
                    .r#where("claim_deadline", "<=", at)
                    .r#where("expires_at", ">", at)
            },
            Record::from([
                ("status".into(), outcome.into()),
                ("completed_at".into(), at.into()),
                ("expires_at".into(), at.saturating_add(86_400).into()),
                ("http_status".into(), status.into()),
                ("response".into(), body.to_string().into()),
            ]),
        )
        .await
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
            .order_by_column("expires_at", "asc")
            .order_by_column("id", "asc")
            .limit(limit)
            .get_rows()
            .await
    }

    pub(crate) async fn retire_image_task(&self, id: &str, at: i64) -> DatabaseResult<bool> {
        self.change_image_task(
            id,
            move |query| {
                query
                    .r#where("expires_at", "<=", at)
                    .r#where("status", "!=", "expired")
            },
            Record::from([("status".into(), "expired".into())]),
        )
        .await
    }

    async fn change_image_task(
        &self,
        id: &str,
        scope: impl for<'a> Fn(Builder<'a>) -> Builder<'a> + Clone + Send + Sync + 'static,
        record: Record,
    ) -> DatabaseResult<bool> {
        let id = id.to_owned();
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let id = id.clone();
                    let scope = scope.clone();
                    let record = record.clone();
                    Box::pin(async move {
                        if scope(transaction.table(TABLE).r#where("id", "=", id.as_str()))
                            .update(record)
                            .await?
                            != 1
                        {
                            return Ok(false);
                        }
                        Self::release_image_budget(transaction, &id, false).await?;
                        Ok(true)
                    })
                },
                3,
            )
            .await
    }

    pub(super) async fn release_image_budget(
        transaction: &mut Transaction,
        id: &str,
        require_active: bool,
    ) -> DatabaseResult<()> {
        let query = transaction.table(TABLE).r#where("id", "=", id);
        let query = if require_active {
            let at = now();
            query
                .r#where("status", "=", "processing")
                .r#where("claim_deadline", ">", at)
                .r#where("expires_at", ">", at)
        } else {
            query
        };
        let row = query
            .select(["budget_hold"])
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(DatabaseError::InvalidScalar)?;
        match row.get("budget_hold") {
            Some(SqlValue::Null) => Ok(()),
            Some(SqlValue::Text(hold)) => {
                let reservations: Vec<(String, i64)> =
                    serde_json::from_str(hold).map_err(|_| DatabaseError::InvalidScalar)?;
                for (budget_id, atoms) in reservations {
                    budget::release_reservation(transaction, &budget_id, atoms, 0).await?;
                }
                transaction
                    .table(TABLE)
                    .r#where("id", "=", id)
                    .update(Record::from([("budget_hold".into(), SqlValue::Null)]))
                    .await?;
                Ok(())
            }
            _ => Err(DatabaseError::InvalidScalar),
        }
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
            .first_row()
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
