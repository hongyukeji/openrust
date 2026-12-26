use super::{DatabaseWebhookStore, attempts, deferred_key, scope_key, update_time};
use crate::{Error, Result, jobs::DeferredProcessingPolicy, models::WebhookCall};
use openrust::{
    database::{
        Transaction, Value,
        query::{Builder, Expression, UpdateValue, ValueOperand},
    },
    http::HttpFuture,
    support::Str,
};
use std::collections::BTreeMap;

pub(crate) enum ProcessingClaim {
    Owned(String),
    Busy,
    Settled,
    Scheduled,
}

pub(crate) enum ProcessingOutcome {
    Complete,
    Release,
    Failed,
}

impl DatabaseWebhookStore {
    pub(super) fn clock(&self) -> &'static str {
        super::database_clock(&self.connection)
    }

    fn processing_row<'a>(&self, builder: Builder<'a>, call: &WebhookCall) -> Result<Builder<'a>> {
        if call.scope() != self.scope {
            return Err(Error::RecordNotFound);
        }
        Ok(builder
            .r#where("scope_key", "=", scope_key(&self.scope))
            .r#where("id", "=", call.id())
            .where_null("processed_at")
            .where_null("processing_stopped_at"))
    }

    fn owned_processing_row<'a>(
        &self,
        builder: Builder<'a>,
        call: &WebhookCall,
        token: &str,
    ) -> Result<Builder<'a>> {
        Ok(self
            .processing_row(builder, call)?
            .where_exact_text("processing_token", token)
            .where_raw(&format!("processing_until > {}", self.clock()), vec![]))
    }

    pub(crate) async fn processing_replay_generation(&self, id: &str) -> Result<u32> {
        let row = self
            .row(id, &["scope", "replay_generation"])
            .await?
            .ok_or(Error::RecordNotFound)?;
        super::replay::generation(&row)
    }

    pub(crate) async fn claim_processing(
        &self,
        call: &WebhookCall,
        seconds: u32,
        replay_generation: u32,
    ) -> Result<ProcessingClaim> {
        let token = Str::uuid().map_err(|_| Error::InvalidRecord)?.to_string();
        let clock = self.clock();
        let mut transaction = self.connection.begin_transaction().await?;
        let result = async {
            let changed = self
                .processing_row(transaction.table("webhook_calls"), call)?
                .r#where("replay_generation", "=", i64::from(replay_generation))
                .where_nested(|query| {
                    query
                        .where_null("processing_until")
                        .or_where_raw(&format!("processing_until <= {clock}"), vec![])
                })
                .where_nested(|query| {
                    query
                        .where_null("processing_next_at")
                        .or_where_raw(&format!("processing_next_at <= {clock}"), vec![])
                })
                .where_nested(|query| {
                    query
                        .where_null("processing_deadline")
                        .or_where_raw(&format!("processing_deadline > {clock}"), vec![])
                })
                .update_with(
                    [
                        assignment("processing_next_at", Value::Null),
                        assignment("processing_deferred_route", Value::Null),
                        assignment("processing_deferred_key", Value::Null),
                        assignment("last_failed_attempt", Value::Null),
                        assignment("processing_token", Value::from(token.clone())),
                        assignment(
                            "processing_until",
                            Expression::new(format!("{clock} + ?"))
                                .with_bindings(vec![i64::from(seconds).into()]),
                        ),
                        assignment(
                            "processing_generation",
                            Expression::new("processing_generation + 1"),
                        ),
                        assignment("exception", Value::Null),
                        assignment("updated_at", update_time(clock)),
                    ]
                    .into_iter()
                    .collect(),
                )
                .await?;
            if changed == 1 {
                attempts::begin(&mut transaction, call.id(), &token, clock).await?;
                return Ok(Some(ProcessingClaim::Owned(token)));
            }
            let expired = self
                .processing_row(transaction.table("webhook_calls"), call)?
                .r#where("replay_generation", "=", i64::from(replay_generation))
                .where_raw(&format!("processing_deadline <= {clock}"), vec![])
                .where_nested(|query| {
                    query
                        .where_null("processing_until")
                        .or_where_raw(&format!("processing_until <= {clock}"), vec![])
                })
                .update_with(stopped_assignments(clock))
                .await?;
            if expired == 1 {
                attempts::expire(&mut transaction, call.id(), clock).await?;
                return Ok(Some(ProcessingClaim::Settled));
            }
            Ok(None)
        }
        .await;
        if let Some(claim) = settle_transaction(transaction, result).await? {
            return Ok(claim);
        }
        let row = self
            .connection
            .table("webhook_calls")
            .use_write_pdo()
            .select([
                "scope",
                "processed_at",
                "processing_stopped_at",
                "replay_generation",
            ])
            .select_raw(
                &format!("case when processing_next_at > {clock} then 1 else 0 end as deferred"),
                vec![],
            )
            .r#where("scope_key", "=", scope_key(&self.scope))
            .r#where("id", "=", call.id())
            .first_row()
            .await?
            .ok_or(Error::RecordNotFound)?;
        if !matches!(row.get("scope"), Some(Value::Text(scope)) if scope == &self.scope) {
            return Err(Error::RecordNotFound);
        }
        if super::replay::generation(&row)? != replay_generation {
            return Ok(ProcessingClaim::Settled);
        }
        for field in ["processed_at", "processing_stopped_at"] {
            match row.get(field) {
                Some(Value::Null) => {}
                Some(Value::Integer(_) | Value::Unsigned(_)) => {
                    return Ok(ProcessingClaim::Settled);
                }
                _ => return Err(Error::InvalidRecord),
            }
        }
        match row.get("deferred") {
            Some(Value::Integer(1) | Value::Unsigned(1)) => Ok(ProcessingClaim::Scheduled),
            Some(Value::Integer(0) | Value::Unsigned(0)) => Ok(ProcessingClaim::Busy),
            _ => Err(Error::InvalidRecord),
        }
    }

    pub(crate) async fn finish_processing(
        &self,
        call: &WebhookCall,
        token: &str,
        outcome: ProcessingOutcome,
        failed_attempt: Option<String>,
    ) -> Result<()> {
        let clock = self.clock();
        let processed_at = match outcome {
            ProcessingOutcome::Complete => ValueOperand::Expression(Expression::new(clock)),
            _ => ValueOperand::Value(Value::Null),
        };
        let exception = match outcome {
            ProcessingOutcome::Failed => {
                Value::Text(crate::jobs::processing_exception().to_string())
            }
            _ => Value::Null,
        };
        let attempt_outcome = match outcome {
            ProcessingOutcome::Complete => "completed",
            ProcessingOutcome::Release => "released",
            ProcessingOutcome::Failed => "failed",
        };
        self.finish_owned(
            call,
            token,
            [
                assignment("processing_token", Value::Null),
                assignment("processing_until", Value::Null),
                assignment("processed_at", processed_at),
                assignment("exception", exception),
                assignment(
                    "last_failed_attempt",
                    failed_attempt.map_or(Value::Null, Into::into),
                ),
                assignment("updated_at", update_time(clock)),
            ]
            .into_iter()
            .collect(),
            attempt_outcome,
            None,
        )
        .await
    }

    pub(crate) async fn defer_processing(
        &self,
        call: &WebhookCall,
        token: &str,
        delay: u32,
        policy: DeferredProcessingPolicy,
        (route, key): (String, Option<[u8; 32]>),
        enqueue: impl for<'a> FnOnce(&'a mut Transaction) -> HttpFuture<'a, Result<()>> + Send,
    ) -> Result<bool> {
        let clock = self.clock();
        let mut transaction = self.connection.begin_transaction().await?;
        let result = async {
            let mut changed = 0;
            if delay != 0 && delay < policy.max_age_seconds {
                changed = self
                    .owned_processing_row(transaction.table("webhook_calls"), call, token)?
                    .r#where("processing_deferrals", "<", i64::from(policy.max_deferrals))
                    .where_nested(|query| {
                        query.where_null("processing_deadline").or_where_raw(
                            &format!("processing_deadline > {clock} + ?"),
                            vec![i64::from(delay).into()],
                        )
                    })
                    .update_with(
                        [
                            assignment(
                                "processing_next_at",
                                Expression::new(format!("{clock} + ?"))
                                    .with_bindings(vec![i64::from(delay).into()]),
                            ),
                            assignment(
                                "processing_deadline",
                                Expression::new(format!(
                                    "coalesce(processing_deadline, {clock} + ?)"
                                ))
                                .with_bindings(vec![i64::from(policy.max_age_seconds).into()]),
                            ),
                            assignment(
                                "processing_deferrals",
                                Expression::new("processing_deferrals + 1"),
                            ),
                            assignment("processing_deferred_route", route),
                            assignment(
                                "processing_deferred_key",
                                key.as_ref()
                                    .map_or(Value::Null, |key| deferred_key(key).into()),
                            ),
                            assignment("processing_token", Value::Null),
                            assignment("processing_until", Value::Null),
                            assignment("updated_at", update_time(clock)),
                        ]
                        .into_iter()
                        .collect(),
                    )
                    .await?;
            }
            if changed == 1 {
                attempts::finish(&mut transaction, call.id(), token, "deferred", clock).await?;
                enqueue(&mut transaction).await?;
                return Ok(true);
            }
            let stopped = self
                .owned_processing_row(transaction.table("webhook_calls"), call, token)?
                .update_with(stopped_assignments(clock))
                .await?;
            if stopped != 1 {
                return Err(Error::ProcessingLeaseLost);
            }
            attempts::finish(&mut transaction, call.id(), token, "stopped", clock).await?;
            Ok(false)
        }
        .await;
        settle_transaction(transaction, result).await
    }

    fn pending_deferred<'a>(&self, rows: Builder<'a>) -> Builder<'a> {
        let clock = self.clock();
        rows.r#where("scope_key", "=", scope_key(&self.scope))
            .where_null("processed_at")
            .where_null("processing_stopped_at")
            .where_null("processing_until")
            .where_not_null("processing_deferred_route")
            .where_raw(
                &format!("processing_next_at > {clock} and processing_deadline > {clock}"),
                vec![],
            )
    }

    pub(crate) async fn deferred_receipts(&self, key: &str) -> Result<Vec<String>> {
        self.pending_deferred(self.connection.table("webhook_calls").use_write_pdo())
            .r#where("processing_deferred_key", "=", key)
            .order_by_column("processing_next_at", "asc")
            .order_by_column("id", "asc")
            .select(["id"])
            .limit(32)
            .get_rows()
            .await?
            .into_iter()
            .map(|row| match row.get("id") {
                Some(Value::Text(id)) => Ok(id.to_owned()),
                _ => Err(Error::InvalidRecord),
            })
            .collect()
    }

    pub(crate) async fn wake_deferred(
        &self,
        id: &str,
        key: Option<&str>,
        enqueue: impl for<'a> FnOnce(&'a mut Transaction, DeferredWakeup) -> HttpFuture<'a, Result<()>>
        + Send,
    ) -> Result<bool> {
        if id.len() != 36 {
            return Ok(false);
        }
        let clock = self.clock();
        let scope = scope_key(&self.scope);
        let mut transaction = self.connection.begin_transaction().await?;
        let result = async {
            let mut pending = self
                .pending_deferred(transaction.table("webhook_calls"))
                .r#where("id", "=", id);
            if let Some(key) = key {
                pending = pending.r#where("processing_deferred_key", "=", key);
            }
            let changed = pending
                .update_with(
                    [
                        assignment("processing_next_at", Expression::new(clock)),
                        assignment("updated_at", update_time(clock)),
                    ]
                    .into_iter()
                    .collect(),
                )
                .await?;
            if changed == 0 {
                return Ok(false);
            }
            let row = transaction
                .table("webhook_calls")
                .select(["scope", "name", "revision", "processing_deferred_route"])
                .r#where("scope_key", "=", scope.as_str())
                .r#where("id", "=", id)
                .first_row()
                .await?
                .ok_or(Error::InvalidRecord)?;
            let text = |key| match row.get(key) {
                Some(Value::Text(value)) => Ok(value.to_owned()),
                _ => Err(Error::InvalidRecord),
            };
            let notice = DeferredWakeup {
                id: id.to_owned(),
                scope: text("scope")?,
                profile: text("name")?,
                revision: text("revision")?,
                route: text("processing_deferred_route")?,
            };
            if notice.scope != self.scope {
                return Err(Error::RecordNotFound);
            }
            enqueue(&mut transaction, notice).await?;
            Ok(true)
        }
        .await;
        settle_transaction(transaction, result).await
    }

    pub(crate) async fn stop_processing(
        &self,
        call: &WebhookCall,
        token: &str,
        replay_route: Option<String>,
    ) -> Result<()> {
        self.finish_owned(
            call,
            token,
            stopped_assignments(self.clock()),
            "stopped",
            replay_route,
        )
        .await
    }

    pub(crate) async fn confirm_processing_failure(
        &self,
        call: &WebhookCall,
        replay_generation: u32,
        attempt: &str,
        route: String,
    ) -> Result<()> {
        let clock = self.clock();
        let mut transaction = self.connection.begin_transaction().await?;
        let result = async {
            let changed = self
                .processing_row(transaction.table("webhook_calls"), call)?
                .r#where("replay_generation", "=", i64::from(replay_generation))
                .where_exact_text("last_failed_attempt", attempt)
                .where_null("processing_token")
                .where_null("processing_until")
                .where_null("processing_next_at")
                .where_nested(|query| {
                    query
                        .where_null("processing_deadline")
                        .or_where_raw(&format!("processing_deadline > {clock}"), vec![])
                })
                .update_with(stopped_assignments(clock))
                .await?;
            if changed == 1 {
                self.retain_terminal_dispatch(&mut transaction, call.id(), route)
                    .await?;
            }
            Ok(())
        }
        .await;
        settle_transaction(transaction, result).await
    }

    async fn finish_owned(
        &self,
        call: &WebhookCall,
        token: &str,
        changes: BTreeMap<String, UpdateValue<'static, 'static>>,
        outcome: &'static str,
        replay_route: Option<String>,
    ) -> Result<()> {
        let mut transaction = self.connection.begin_transaction().await?;
        let result = async {
            let changed = self
                .owned_processing_row(transaction.table("webhook_calls"), call, token)?
                .update_with(changes)
                .await?;
            if changed != 1 {
                return Err(Error::ProcessingLeaseLost);
            }
            attempts::finish(&mut transaction, call.id(), token, outcome, self.clock()).await?;
            if let Some(route) = replay_route {
                self.retain_terminal_dispatch(&mut transaction, call.id(), route)
                    .await?;
            }
            Ok(())
        }
        .await;
        settle_transaction(transaction, result).await
    }
}

pub(crate) struct DeferredWakeup {
    pub id: String,
    pub scope: String,
    pub profile: String,
    pub revision: String,
    pub route: String,
}

pub(super) async fn settle_transaction<T>(
    mut transaction: Transaction,
    result: Result<T>,
) -> Result<T> {
    match result {
        Ok(value) => {
            transaction.commit().await?;
            Ok(value)
        }
        Err(error) => {
            transaction.roll_back(None).await?;
            Err(error)
        }
    }
}

pub(super) fn stopped_assignments(clock: &str) -> BTreeMap<String, UpdateValue<'static, 'static>> {
    [
        assignment("processing_token", Value::Null),
        assignment("processing_until", Value::Null),
        assignment("processing_next_at", Value::Null),
        assignment("processing_deferred_route", Value::Null),
        assignment("processing_deferred_key", Value::Null),
        assignment("last_failed_attempt", Value::Null),
        assignment("processing_stopped_at", Expression::new(clock)),
        assignment("updated_at", update_time(clock)),
        assignment(
            "exception",
            Value::Text(
                serde_json::json!({
                    "code": 0, "message": "Webhook 处理已终止"
                })
                .to_string(),
            ),
        ),
    ]
    .into_iter()
    .collect()
}

pub(super) fn assignment(
    name: &str,
    value: impl Into<ValueOperand>,
) -> (String, UpdateValue<'static, 'static>) {
    (name.into(), UpdateValue::Operand(value.into()))
}
