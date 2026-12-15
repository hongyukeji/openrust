use std::collections::BTreeSet;

use openrust::database::{DatabaseError, DatabaseResult, Row, Value, query::Record};
use openrust_ai::TextEndpoint;

use super::{Settlement, TABLE as USAGE_TABLE, UsageStore, finish_usage_fields};
use crate::{
    billing::{self, Amount, ChargePlan},
    budget,
    managed_keys::{integer, now, text},
    output_quota,
};

const TABLE: &str = "ai_gateway_gemini_batches";

#[derive(Default)]
pub(crate) struct BatchBilling {
    pub(crate) settled_at: Option<i64>,
    pub(crate) hold_amount: Option<String>,
    pub(crate) actual_cost: Option<String>,
    pub(crate) estimated_cost: Option<String>,
    pub(crate) currency: Option<String>,
}

pub(crate) struct BatchIdempotency {
    pub(crate) scope: String,
    pub(crate) digest: String,
}

pub(crate) enum BatchReplay {
    New,
    Conflict,
    Pending,
    Deleted,
    Existing(Box<Batch>),
}

#[derive(Clone)]
pub(crate) struct Batch {
    pub(crate) id: String,
    pub(crate) owner: String,
    pub(crate) scope: String,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) upstream_model: String,
    pub(crate) upstream_name: Option<String>,
    pub(crate) endpoint: TextEndpoint,
    pub(crate) item_count: i32,
    pub(crate) result_keys: Option<BTreeSet<String>>,
    pub(crate) downloaded_at: Option<i64>,
    pub(crate) output_deleted_at: Option<i64>,
    pub(crate) parent_id: Option<String>,
}

impl Batch {
    fn decode(row: &Row) -> DatabaseResult<Self> {
        let field = |column| text(row, column);
        let endpoint = match field("endpoint")?.as_str() {
            "batchGenerateContent" => TextEndpoint::GeminiBatchGenerateContent,
            "asyncBatchEmbedContent" => TextEndpoint::GeminiAsyncBatchEmbedContent,
            _ => return Err(DatabaseError::InvalidScalar),
        };
        Ok(Self {
            id: field("id")?,
            owner: field("owner")?,
            scope: field("scope")?,
            provider: field("provider")?,
            model: field("model")?,
            upstream_model: field("upstream_model")?,
            upstream_name: Some(field("upstream_name")?),
            endpoint,
            downloaded_at: integer(row, "downloaded_at")?,
            output_deleted_at: integer(row, "output_deleted_at")?,
            parent_id: match row.get("parent_id") {
                Some(Value::Text(id)) => Some(id.clone()),
                _ => None,
            },
            item_count: integer(row, "item_count")?
                .and_then(|count| i32::try_from(count).ok())
                .filter(|count| *count > 0)
                .ok_or(DatabaseError::InvalidScalar)?,
            result_keys: match row.get("result_keys") {
                Some(Value::Text(keys)) => {
                    Some(serde_json::from_str(keys).map_err(|_| DatabaseError::InvalidScalar)?)
                }
                Some(Value::Null) => None,
                _ => return Err(DatabaseError::InvalidScalar),
            },
        })
    }
}

impl UsageStore {
    pub(crate) async fn gemini_batch_billing(&self, batch: &Batch) -> DatabaseResult<BatchBilling> {
        let row = self
            .connection
            .table(USAGE_TABLE)
            .use_write_pdo()
            .select(["finished_at", "reserved_receivable_atoms"])
            .r#where("id", "=", batch.id.as_str())
            .first_row()
            .await?;
        let Some(row) = row else {
            return Ok(BatchBilling::default());
        };
        let settled_at = integer(&row, "finished_at")?;
        let hold_amount = integer(&row, "reserved_receivable_atoms")?
            .map(|atoms| String::from(Amount::from_atoms(atoms)));
        if !self.supports(crate::storage::StorageFeature::Billing)
            && !self
                .connection
                .get_schema_builder()
                .has_table(billing::TABLE)
                .await?
        {
            return Ok(BatchBilling {
                settled_at,
                hold_amount,
                ..BatchBilling::default()
            });
        }
        let charge = self
            .connection
            .table(billing::TABLE)
            .use_write_pdo()
            .select(["state", "amount", "currency", "tariff"])
            .r#where("attempt_id", "=", batch.id.as_str())
            .r#where("direction", "=", "receivable")
            .first_row()
            .await?;
        let currency = charge.as_ref().and_then(|row| {
            if let Some(Value::Text(currency)) = row.get("currency") {
                Some(currency.clone())
            } else {
                None
            }
        });
        let actual_cost =
            charge
                .as_ref()
                .and_then(|row| match (row.get("state"), row.get("amount")) {
                    (Some(Value::Text(state)), Some(Value::Text(amount)))
                        if matches!(state.as_str(), "priced" | "not_billable") =>
                    {
                        Some(amount.clone())
                    }
                    _ => None,
                });
        let estimated_cost = match &charge {
            Some(row) => {
                billing::batch_image_estimated_amount(row, batch.item_count)?.map(String::from)
            }
            None => None,
        };
        Ok(BatchBilling {
            settled_at,
            hold_amount,
            actual_cost,
            estimated_cost,
            currency,
        })
    }

    pub(crate) async fn gemini_batch_has_settlement(&self, batch: &Batch) -> DatabaseResult<bool> {
        Ok(self.gemini_batch_settled_at(batch).await?.is_some())
    }

    pub(crate) async fn gemini_batch_settled_at(
        &self,
        batch: &Batch,
    ) -> DatabaseResult<Option<i64>> {
        let row = self
            .connection
            .table(USAGE_TABLE)
            .use_write_pdo()
            .select(["finished_at"])
            .r#where("id", "=", batch.id.as_str())
            .first_row()
            .await?;
        Ok(row
            .as_ref()
            .map(|row| integer(row, "finished_at"))
            .transpose()?
            .flatten())
    }

    pub(crate) async fn reserve_gemini_batch(
        &self,
        batch: &Batch,
        idempotency: Option<&BatchIdempotency>,
    ) -> DatabaseResult<bool> {
        let mut record = Record::from([
            ("id".into(), batch.id.as_str().into()),
            ("owner".into(), batch.owner.as_str().into()),
            ("scope".into(), batch.scope.as_str().into()),
            ("provider".into(), batch.provider.as_str().into()),
            ("model".into(), batch.model.as_str().into()),
            (
                "upstream_model".into(),
                batch.upstream_model.as_str().into(),
            ),
            ("endpoint".into(), batch.endpoint.path().into()),
            ("item_count".into(), i64::from(batch.item_count).into()),
        ]);
        if let Some(parent) = &batch.parent_id {
            record.insert("parent_id".into(), parent.as_str().into());
        }
        if let Some(keys) = &batch.result_keys {
            let keys = serde_json::to_string(keys).map_err(|_| DatabaseError::InvalidScalar)?;
            record.insert("result_keys".into(), keys.into());
        }
        if let Some(idempotency) = idempotency {
            record.insert(
                "idempotency_scope".into(),
                idempotency.scope.as_str().into(),
            );
            record.insert("request_digest".into(), idempotency.digest.as_str().into());
            return self
                .connection
                .table(TABLE)
                .insert_or_ignore(&[record])
                .await
                .map(|inserted| inserted == 1);
        }
        if !self.connection.table(TABLE).insert(&[record]).await? {
            return Err(DatabaseError::InvalidQuery("批任务登记失败"));
        }
        Ok(true)
    }

    pub(crate) async fn gemini_batch_replay(
        &self,
        owner: &str,
        idempotency: &BatchIdempotency,
    ) -> DatabaseResult<BatchReplay> {
        let row = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("idempotency_scope", "=", idempotency.scope.as_str())
            .first_row()
            .await?;
        let Some(row) = row else {
            return Ok(BatchReplay::New);
        };
        if text(&row, "owner")? != owner || text(&row, "request_digest")? != idempotency.digest {
            return Ok(BatchReplay::Conflict);
        }
        if integer(&row, "deleted_at")?.is_some() {
            return Ok(BatchReplay::Deleted);
        }
        if matches!(row.get("upstream_name"), Some(Value::Text(_))) {
            return Ok(BatchReplay::Existing(Box::new(Batch::decode(&row)?)));
        }
        Ok(BatchReplay::Pending)
    }

    pub(crate) async fn release_unsubmitted_gemini_batch(
        &self,
        batch: &Batch,
    ) -> DatabaseResult<()> {
        let deleted = self
            .connection
            .table(TABLE)
            .r#where("id", "=", batch.id.as_str())
            .r#where("owner", "=", batch.owner.as_str())
            .where_null("upstream_name")
            .delete()
            .await?;
        if deleted != 1 {
            return Err(DatabaseError::InvalidQuery("无法释放未提交批次"));
        }
        Ok(())
    }

    pub(crate) async fn attach_gemini_batch(
        &self,
        batch: &Batch,
        upstream: &str,
    ) -> DatabaseResult<()> {
        let changed = self
            .connection
            .table(TABLE)
            .r#where("id", "=", batch.id.as_str())
            .where_null("upstream_name")
            .update(Record::from([
                ("upstream_name".into(), upstream.into()),
                (
                    "upstream_identity".into(),
                    crate::session_affinity::key(&[&batch.scope, upstream]).into(),
                ),
            ]))
            .await?;
        if changed != 1 {
            return Err(DatabaseError::InvalidQuery("批任务上游状态已变更"));
        }
        Ok(())
    }

    pub(crate) async fn gemini_batch(
        &self,
        owner: &str,
        id: &str,
    ) -> DatabaseResult<Option<Batch>> {
        let row = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("id", "=", id)
            .r#where("owner", "=", owner)
            .where_not_null("upstream_name")
            .where_null("deleted_at")
            .first_row()
            .await?;
        Ok(row
            .as_ref()
            .map(Batch::decode)
            .transpose()?
            .filter(|batch| batch.id == id && batch.owner == owner))
    }

    pub(crate) async fn hide_gemini_batch(&self, batch: &Batch) -> DatabaseResult<bool> {
        let changed = self
            .connection
            .table(TABLE)
            .r#where("id", "=", batch.id.as_str())
            .r#where("owner", "=", batch.owner.as_str())
            .where_null("deleted_at")
            .update(Record::from([("deleted_at".into(), now().into())]))
            .await?;
        Ok(changed == 1)
    }

    pub(crate) async fn mark_gemini_batch_output_deleted(
        &self,
        batch: &Batch,
    ) -> DatabaseResult<Option<i64>> {
        let query = || {
            self.connection
                .table(TABLE)
                .r#where("id", "=", batch.id.as_str())
                .r#where("owner", "=", batch.owner.as_str())
                .where_null("deleted_at")
        };
        let deleted_at = now();
        let updated = query()
            .where_null("output_deleted_at")
            .update(Record::from([(
                "output_deleted_at".into(),
                deleted_at.into(),
            )]))
            .await?;
        if updated == 1 {
            return Ok(Some(deleted_at));
        }
        let row = query().use_write_pdo().first_row().await?;
        row.as_ref()
            .map(|row| integer(row, "output_deleted_at"))
            .transpose()
            .map(Option::flatten)
    }

    pub(crate) async fn mark_gemini_batch_downloaded(&self, batch: &Batch) -> DatabaseResult<()> {
        self.connection
            .table(TABLE)
            .r#where("id", "=", batch.id.as_str())
            .r#where("owner", "=", batch.owner.as_str())
            .where_null("deleted_at")
            .where_null("downloaded_at")
            .update(Record::from([("downloaded_at".into(), now().into())]))
            .await?;
        Ok(())
    }

    pub(crate) async fn gemini_batch_page(
        &self,
        owner: &str,
        cursor: Option<&str>,
        limit: u64,
        downloaded: Option<bool>,
    ) -> DatabaseResult<Vec<Batch>> {
        let mut query = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .r#where("owner", "=", owner)
            .where_not_null("upstream_name")
            .where_null("deleted_at");
        if let Some(cursor) = cursor {
            query = query.r#where("id", "<", cursor);
        }
        query = match downloaded {
            Some(true) => query.where_not_null("downloaded_at"),
            Some(false) => query.where_null("downloaded_at"),
            None => query,
        };
        query
            .order_by_column("id", "desc")
            .limit(limit)
            .get_rows()
            .await?
            .iter()
            .map(Batch::decode)
            .filter(|batch| {
                batch.as_ref().is_err() || batch.as_ref().is_ok_and(|batch| batch.owner == owner)
            })
            .collect()
    }

    pub(crate) async fn settle_gemini_batch(
        &self,
        batch: &Batch,
        mut settlement: Settlement,
        deleted: bool,
    ) -> DatabaseResult<()> {
        let billing_enabled = self.supports(crate::storage::StorageFeature::Billing);
        let batch = batch.clone();
        settlement.upstream_endpoint = batch.endpoint.path().to_owned();
        settlement.input_only = batch.endpoint.is_embedding();
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let batch = batch.clone();
                    let settlement = settlement.clone();
                    Box::pin(async move {
                        // 保留提交时的请求 ID 和状态。先竞争结算写入，避免 SQLite 升级读事务。
                        let mut fields = settlement.observation();
                        fields.remove("upstream_request_id");
                        fields.remove("status");
                        let changed = finish_usage_fields(
                            transaction.table(USAGE_TABLE),
                            &batch.id,
                            &settlement,
                            fields,
                        )
                        .await?;
                        let row = transaction
                            .table(USAGE_TABLE)
                            .r#where("id", "=", batch.id.as_str())
                            .first_row()
                            .await?
                            .ok_or(DatabaseError::InvalidScalar)?;
                        if changed == 1
                            && let Some(plan) = ChargePlan::recover(
                                transaction,
                                &batch.id,
                                batch.upstream_model,
                                billing_enabled,
                            )
                            .await?
                        {
                            plan.settle(transaction, &batch.id, &settlement).await?;
                            if let Some(Value::Text(id)) = row.get("budget_id") {
                                let amount = integer(&row, "reserved_receivable_atoms")?
                                    .ok_or(DatabaseError::InvalidScalar)?;
                                budget::settle_reserved(
                                    transaction,
                                    id,
                                    amount,
                                    plan.receivable(&settlement),
                                )
                                .await?;
                            }
                            if let Some(Value::Text(id)) = row.get("account_budget_id")
                                && !budget::settlements::applied(
                                    transaction,
                                    &batch.id,
                                    billing::adjustments::Direction::Cost,
                                )
                                .await?
                            {
                                let amount = integer(&row, "reserved_cost_atoms")?
                                    .ok_or(DatabaseError::InvalidScalar)?;
                                budget::settle_reserved(
                                    transaction,
                                    id,
                                    amount,
                                    plan.cost(&settlement),
                                )
                                .await?;
                            }
                        }
                        if changed == 1
                            && settlement.outcome == "completed"
                            && let Some(Value::Text(id)) = row.get("output_quota_id")
                        {
                            let amount = integer(&row, "reserved_output_tokens")?
                                .ok_or(DatabaseError::InvalidScalar)?;
                            let tokens = settlement.output_tokens.and_then(|output| {
                                if output > amount {
                                    return Some(output);
                                }
                                let total = output.checked_add(settlement.reasoning_tokens?)?;
                                (!settlement.cost_pending || total > amount).then_some(total)
                            });
                            output_quota::settle_reserved(transaction, id, amount, tokens).await?;
                        }
                        if deleted {
                            transaction
                                .table(TABLE)
                                .r#where("id", "=", batch.id.as_str())
                                .where_null("deleted_at")
                                .update(Record::from([("deleted_at".into(), now().into())]))
                                .await?;
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await
    }
}
