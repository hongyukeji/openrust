use std::ops::Range;

use openrust::{
    database::{
        Connection, DatabaseError, DatabaseResult, Row, Transaction, Value,
        query::{Builder, Record},
    },
    log::LogContext,
    support::Str,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    billing::{self, ChargePlan, ChargeRecord},
    budget::{self, Budget, BudgetBalance, BudgetReservations, BudgetScope},
    managed_keys::{integer, now, nullable, text},
    output_quota::{self, QuotaReservation},
    reconciliation,
};

pub(crate) mod ark_video_tasks;
pub(crate) mod background_responses;
mod batch_recovery;
pub(crate) mod gemini_batch_files;
pub(crate) mod gemini_batches;
pub(crate) mod gemini_caches;
pub(crate) mod image_tasks;
pub(crate) mod live_calls;
pub(crate) mod xai_custom_voices;
pub(crate) mod xai_video_tasks;

const TABLE: &str = "ai_gateway_usage";
const COLUMNS: [&str; 35] = [
    "id",
    "request_id",
    "key_id",
    "key_name",
    "group_name",
    "model",
    "provider",
    "upstream_model",
    "endpoint",
    "upstream_endpoint",
    "outcome",
    "status",
    "input_tokens",
    "output_tokens",
    "output_images",
    "audio_duration_ms",
    "input_characters",
    "cached_input_tokens",
    "cache_write_input_tokens",
    "reasoning_tokens",
    "started_at",
    "finished_at",
    "usage_state",
    "dispatch_started_at",
    "upstream_request_id",
    "reported_model",
    "consumer_invocation",
    "invocation_scope",
    "model_turn",
    "parent_invocation",
    "parent_invocation_scope",
    "parent_model_turn",
    "parent_tool_invocation",
    "resource_id",
    "resource_usage",
];

pub(crate) const DAY: i64 = 86_400;
const DAY_START: &str = "started_at - (started_at % 86400)";
const ROLLUP: &str = "
    COUNT(DISTINCT request_id) AS requests, COUNT(*) AS attempts,
    COUNT(finished_at) AS settled_attempts, SUM(input_tokens) AS input_tokens,
    SUM(output_tokens) AS output_tokens, SUM(output_images) AS output_images,
    SUM(audio_duration_ms) AS audio_duration_ms, SUM(cached_input_tokens) AS cache_read_tokens,
    SUM(CASE WHEN dispatch_started_at IS NOT NULL THEN input_characters END) AS input_characters,
    SUM(cache_write_input_tokens) AS cache_creation_tokens, SUM(reasoning_tokens) AS reasoning_tokens,
    SUM(CASE WHEN input_tokens IS NOT NULL THEN input_tokens + COALESCE(output_tokens, 0)
        + CASE WHEN upstream_endpoint = 'messages' THEN COALESCE(cached_input_tokens, 0)
        + COALESCE(cache_write_input_tokens, 0)
        WHEN upstream_endpoint IN ('generateContent', 'streamGenerateContent', 'batchGenerateContent')
        THEN COALESCE(reasoning_tokens, 0) ELSE 0 END END) AS total_tokens
";

pub(crate) enum UsageOwner<'a> {
    Managed(&'a str),
    Static(String),
}

impl UsageOwner<'_> {
    pub(crate) fn invocation_scope(&self, invocation: &str) -> String {
        let (kind, owner) = match self {
            Self::Managed(id) => ("managed", *id),
            Self::Static(scope) => ("static", scope.as_str()),
        };
        let digest = Sha256::new()
            .chain_update(b"ai-gateway.invocation\0")
            .chain_update(kind)
            .chain_update([0])
            .chain_update(owner)
            .chain_update([0])
            .chain_update(invocation)
            .finalize();
        format!("{digest:x}")
    }

    fn filter<'a>(&self, query: Builder<'a>) -> Builder<'a> {
        match self {
            Self::Managed(id) => query.r#where("key_id", "=", *id),
            Self::Static(scope) => {
                query
                    .where_null("key_id")
                    .r#where("static_key_scope", "=", scope.as_str())
            }
        }
    }
}

#[derive(Default, Serialize)]
pub(crate) struct UsageTotals {
    requests: u64,
    attempts: u64,
    settled_attempts: u64,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_images: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_characters: Option<u64>,
    cache_read_tokens: Option<u64>,
    cache_creation_tokens: Option<u64>,
    reasoning_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct DailyUsage {
    date: String,
    #[serde(flatten)]
    totals: UsageTotals,
}

#[derive(Serialize)]
pub(crate) struct ModelUsage {
    pub(crate) model: String,
    #[serde(flatten)]
    totals: UsageTotals,
}

pub(crate) struct KeyUsageSummary {
    pub(crate) total: UsageTotals,
    pub(crate) daily: Vec<DailyUsage>,
    pub(crate) models: Vec<ModelUsage>,
}

#[derive(Clone)]
pub(crate) struct UsageStore {
    connection: Connection,
    features: crate::storage::StorageFeatures,
}

#[derive(Clone)]
pub(crate) struct UsageAttempt {
    store: UsageStore,
    pub(crate) id: String,
    quota: Option<QuotaReservation>,
    charges: Option<ChargePlan>,
    budget: BudgetReservations,
}

#[derive(Clone)]
pub(crate) struct Settlement {
    pub(crate) outcome: &'static str,
    pub(crate) state: &'static str,
    status: Option<i64>,
    pub(crate) input_tokens: Option<i64>,
    pub(crate) output_tokens: Option<i64>,
    pub(crate) output_images: Option<i64>,
    pub(crate) audio_duration_ms: Option<i64>,
    pub(crate) input_characters: Option<i64>,
    pub(crate) cached_input_tokens: Option<i64>,
    pub(crate) cache_write_input_tokens: Option<i64>,
    pub(crate) reasoning_tokens: Option<i64>,
    pub(crate) reported_cost_usd: Option<billing::Amount>,
    pub(crate) cost_pending: bool,
    pub(crate) standalone_search: bool,
    resource_usage: Option<serde_json::Value>,
    upstream_request_id: Option<String>,
    pub(crate) reported_model: Option<String>,
    finished_at: i64,
    pub(crate) upstream_endpoint: String,
    pub(crate) input_only: bool,
}

impl Settlement {
    pub(crate) fn is_xai_video(&self) -> bool {
        matches!(
            self.upstream_endpoint.as_str(),
            "generations" | "edits" | "extensions"
        )
    }

    pub(crate) fn video_duration(&self) -> Option<&serde_json::Number> {
        self.resource_usage
            .as_ref()?
            .get("video_duration_seconds")?
            .as_number()
    }

    pub(crate) fn realtime_usage(&self) -> Option<(u64, u64)> {
        let evidence = self.resource_usage.as_ref()?;
        let audio = evidence["billable_audio_duration_ms"].as_u64();
        let text = evidence["forwarded_text_input_events"].as_u64();
        (audio.is_some() || text.is_some()).then_some((audio.unwrap_or(0), text.unwrap_or(0)))
    }

    pub(crate) fn from_context(
        outcome: &'static str,
        context: &LogContext,
        dispatch_started: bool,
    ) -> Self {
        let count = |key: &str| context.get(key).and_then(serde_json::Value::as_i64);
        let text = |key: &str| {
            context
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        let input = count("input_tokens");
        let output = count("output_tokens");
        let images = count("output_images");
        let duration = count("audio_duration_ms");
        let characters = count("input_characters");
        let cache_read = count("cached_input_tokens");
        let cache_written = count("cache_write_input_tokens");
        let reasoning = count("reasoning_tokens");
        let input_only = context.get("endpoint").and_then(serde_json::Value::as_str)
            == Some("embeddings")
            || matches!(
                context
                    .get("upstream_endpoint")
                    .and_then(serde_json::Value::as_str),
                Some(
                    "embeddings" | "embedContent" | "batchEmbedContents" | "asyncBatchEmbedContent"
                )
            );
        let confirmed_error = context
            .get("confirmed_error_usage")
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        let resource_usage = context.get("resource_usage");
        let partial_realtime = resource_usage.is_some_and(|evidence| {
            evidence["billable_audio_duration_ms"].is_u64()
                || evidence["forwarded_text_input_events"].is_u64()
        });
        let state = if !dispatch_started {
            "not_dispatched"
        } else if outcome == "steering_rejected" {
            "not_generated"
        } else if (outcome == "completed"
            && (images.is_some() || duration.is_some() || characters.is_some()))
            || (outcome == "image_delivery_failed" && images.is_some())
            || (outcome == "completed"
                || confirmed_error
                || input_only && outcome == "batch_aborted")
                && input.is_some()
                && (input_only || output.is_some())
        {
            "final"
        } else if partial_realtime
            || [
                input,
                output,
                images,
                duration,
                characters,
                cache_read,
                cache_written,
                reasoning,
            ]
            .into_iter()
            .any(|counter| counter.is_some())
        {
            "partial"
        } else {
            "unknown"
        };
        Self {
            outcome,
            cost_pending: false,
            standalone_search: context
                .get("endpoint")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|endpoint| {
                    matches!(endpoint, "web_search" | "x_search" | "alpha/search")
                }),
            resource_usage: resource_usage.cloned(),
            state,
            input_only,
            status: count("status"),
            input_tokens: input,
            output_tokens: output,
            output_images: images,
            audio_duration_ms: duration,
            input_characters: characters,
            cached_input_tokens: cache_read,
            cache_write_input_tokens: cache_written,
            reasoning_tokens: reasoning,
            reported_cost_usd: None,
            upstream_request_id: text("upstream_request_id"),
            reported_model: text("reported_model"),
            upstream_endpoint: text("upstream_endpoint").unwrap_or_default(),
            finished_at: now(),
        }
    }

    fn observation(&self) -> Record {
        Record::from([
            ("usage_state".into(), self.state.into()),
            (
                "resource_usage".into(),
                self.resource_usage
                    .as_ref()
                    .map_or(Value::Null, |value| value.to_string().into()),
            ),
            ("status".into(), nullable(self.status)),
            ("input_tokens".into(), nullable(self.input_tokens)),
            ("output_tokens".into(), nullable(self.output_tokens)),
            ("output_images".into(), nullable(self.output_images)),
            ("audio_duration_ms".into(), nullable(self.audio_duration_ms)),
            (
                "cached_input_tokens".into(),
                nullable(self.cached_input_tokens),
            ),
            (
                "cache_write_input_tokens".into(),
                nullable(self.cache_write_input_tokens),
            ),
            ("reasoning_tokens".into(), nullable(self.reasoning_tokens)),
            (
                "upstream_request_id".into(),
                self.upstream_request_id
                    .as_deref()
                    .map_or(Value::Null, Into::into),
            ),
            (
                "reported_model".into(),
                self.reported_model
                    .as_deref()
                    .map_or(Value::Null, Into::into),
            ),
        ])
    }
}

#[derive(Serialize)]
pub(crate) struct UsageRecord {
    pub(crate) id: String,
    request_id: String,
    key_id: Option<String>,
    key: String,
    group: Option<String>,
    model: String,
    provider: String,
    upstream_model: String,
    endpoint: String,
    upstream_endpoint: String,
    outcome: String,
    status: Option<i64>,
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_images: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audio_duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_characters: Option<i64>,
    cached_input_tokens: Option<i64>,
    cache_write_input_tokens: Option<i64>,
    reasoning_tokens: Option<i64>,
    started_at: i64,
    finished_at: Option<i64>,
    usage_state: String,
    dispatch_started_at: Option<i64>,
    upstream_request_id: Option<String>,
    reported_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    consumer_invocation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    invocation_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_turn: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_invocation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_invocation_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_model_turn: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_tool_invocation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resource_usage: Option<serde_json::Value>,
}

impl UsageRecord {
    pub(crate) fn operational_summary(self) -> crate::operations::AttemptSummary {
        crate::operations::AttemptSummary {
            request_id: self.request_id,
            provider: self.provider,
            model: self.model,
            outcome: self.outcome,
            status: self.status,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
        }
    }
}

impl UsageStore {
    pub(crate) async fn pull_openai_cost_report(
        &self,
        pull: crate::reconciliation::openai_costs::Pull<'_>,
        actor: String,
    ) -> Result<crate::reconciliation::ImportResult, openrust::console::ConsoleError> {
        crate::reconciliation::openai_costs::fetch_and_import(&self.connection, pull, actor).await
    }

    pub(crate) async fn billing_period(
        &self,
        start: i64,
        end: i64,
    ) -> DatabaseResult<Vec<billing::period::Total>> {
        billing::period::totals(&self.connection, start, end).await
    }

    pub(crate) fn new(connection: Connection, features: crate::storage::StorageFeatures) -> Self {
        Self {
            connection,
            features,
        }
    }

    pub(crate) fn supports(&self, feature: crate::storage::StorageFeature) -> bool {
        self.features.contains(feature)
    }

    pub(crate) async fn budget_balance(
        &self,
        scope: BudgetScope<'_>,
        budget: &Budget,
    ) -> DatabaseResult<BudgetBalance> {
        budget.balance(&self.connection, scope).await
    }

    pub(crate) async fn reconcile_budget(
        &self,
        attempt: String,
        direction: billing::adjustments::Direction,
        reference: String,
        actor: String,
    ) -> DatabaseResult<budget::settlements::BudgetSettlement> {
        budget::settlements::reconcile(&self.connection, attempt, direction, reference, actor).await
    }

    pub(crate) async fn recover_budget(
        &self,
        scope: BudgetScope<'_>,
        age: i64,
        limit: u64,
    ) -> DatabaseResult<usize> {
        let cutoff = now().saturating_sub(age);
        let (owner_column, owner, required_budget) = match scope {
            BudgetScope::Group(group) => ("group_name", group, "budget_id"),
            BudgetScope::Account(account) => ("provider", account, "account_budget_id"),
        };
        let recovered_batches = batch_recovery::recover(
            &self.connection,
            owner_column,
            owner,
            required_budget,
            cutoff,
            limit,
        )
        .await?;
        let remaining = limit.saturating_sub(recovered_batches as u64);
        if remaining == 0 {
            return Ok(recovered_batches);
        }
        let rows = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .select([
                "id",
                "group_name",
                "provider",
                "budget_id",
                "reserved_receivable_atoms",
                "account_budget_id",
                "reserved_cost_atoms",
                "output_quota_id",
                "reserved_output_tokens",
            ])
            .r#where(owner_column, "=", owner)
            .r#where("started_at", "<=", cutoff)
            .r#where("usage_state", "=", "not_dispatched")
            .r#where("outcome", "!=", batch_recovery::PENDING)
            .where_null("dispatch_started_at")
            .where_null("finished_at")
            .where_not_null(required_budget)
            .order_by_column("id", "asc")
            .limit(remaining)
            .get_rows()
            .await?;
        let mut recovered = recovered_batches;
        for row in rows {
            // 数据库的默认排序规则可能把大小写不同的授权分组视为相等。
            if text(&row, owner_column)? != owner {
                continue;
            }
            let recovered_one = self
                .connection
                .transaction_boxed(
                    move |transaction| {
                        let row = row.clone();
                        Box::pin(async move {
                            let id = text(&row, "id")?;
                            // 与出站标记共用原子条件。已开始出站的尝试留给账务核对。
                            if transaction
                                .table(TABLE)
                                .r#where("id", "=", id.as_str())
                                .r#where("usage_state", "=", "not_dispatched")
                                .where_null("dispatch_started_at")
                                .where_null("finished_at")
                                .update(Record::from([
                                    ("outcome".into(), "expired_before_dispatch".into()),
                                    ("finished_at".into(), now().into()),
                                ]))
                                .await?
                                != 1
                            {
                                return Ok(false);
                            }
                            billing::close_undispatched(transaction, &id).await?;
                            if let Some(tokens) = integer(&row, "reserved_output_tokens")? {
                                output_quota::release_reservation(
                                    transaction,
                                    &text(&row, "output_quota_id")?,
                                    tokens,
                                )
                                .await?;
                            }
                            for (reservation_id, atoms) in [
                                ("budget_id", "reserved_receivable_atoms"),
                                ("account_budget_id", "reserved_cost_atoms"),
                            ] {
                                if let Some(reserved) = integer(&row, atoms)? {
                                    budget::release_reservation(
                                        transaction,
                                        &text(&row, reservation_id)?,
                                        reserved,
                                        0,
                                    )
                                    .await?;
                                }
                            }
                            Ok(true)
                        })
                    },
                    3,
                )
                .await?;
            recovered += usize::from(recovered_one);
        }
        Ok(recovered)
    }

    pub(crate) async fn import_cost_report(
        &self,
        report: crate::reconciliation::CostReport,
        actor: String,
    ) -> DatabaseResult<crate::reconciliation::ImportResult> {
        crate::reconciliation::import(&self.connection, report, actor).await
    }

    pub(crate) async fn apply_adjustment(
        &self,
        input: billing::adjustments::Input,
        actor: String,
    ) -> DatabaseResult<billing::adjustments::Applied> {
        billing::adjustments::post(&self.connection, input, actor).await
    }

    pub(crate) async fn cost_report(
        &self,
        id: String,
    ) -> DatabaseResult<Option<reconciliation::StoredReport>> {
        reconciliation::read(&self.connection, id).await
    }

    pub(crate) async fn begin_many(
        &self,
        context: (&LogContext, Option<String>),
        quota: Option<QuotaReservation>,
        owner: UsageOwner<'_>,
        charges: Option<ChargePlan>,
        budget: BudgetReservations,
        count: usize,
    ) -> DatabaseResult<Option<Vec<UsageAttempt>>> {
        let (context, image_task_id) = context;
        let ids: Vec<_> = (0..count).map(|_| Str::ulid().to_string()).collect();
        let field = |key: &str| {
            context
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map_or(Value::Null, Into::into)
        };
        let mut record = Record::from([
            ("request_id".into(), field("request_id")),
            ("key_id".into(), field("key_id")),
            ("key_name".into(), field("key")),
            ("group_name".into(), field("group")),
            ("model".into(), field("model")),
            ("provider".into(), field("provider")),
            ("upstream_model".into(), field("upstream_model")),
            ("endpoint".into(), field("endpoint")),
            ("upstream_endpoint".into(), field("upstream_endpoint")),
            ("resource_id".into(), field("resource_id")),
            (
                "outcome".into(),
                if count > 1 {
                    batch_recovery::PENDING
                } else {
                    "pending"
                }
                .into(),
            ),
            ("usage_state".into(), "not_dispatched".into()),
            ("started_at".into(), now().into()),
        ]);
        if let Some(invocation) = context
            .get("consumer_invocation")
            .and_then(serde_json::Value::as_str)
        {
            record.insert("consumer_invocation".into(), invocation.into());
            record.insert(
                "invocation_scope".into(),
                owner.invocation_scope(invocation).into(),
            );
            record.insert(
                "model_turn".into(),
                nullable(
                    context
                        .get("model_turn")
                        .and_then(serde_json::Value::as_i64),
                ),
            );
        }
        if let Some(characters) = context
            .get("input_characters")
            .and_then(serde_json::Value::as_i64)
        {
            record.insert("input_characters".into(), characters.into());
        }
        if let Some(parent) = context
            .get("parent_invocation")
            .and_then(serde_json::Value::as_str)
        {
            record.insert("parent_invocation".into(), parent.into());
            record.insert(
                "parent_invocation_scope".into(),
                owner.invocation_scope(parent).into(),
            );
            record.insert(
                "parent_model_turn".into(),
                nullable(
                    context
                        .get("parent_model_turn")
                        .and_then(serde_json::Value::as_i64),
                ),
            );
            record.insert(
                "parent_tool_invocation".into(),
                field("parent_tool_invocation"),
            );
        }
        if let UsageOwner::Static(scope) = owner {
            record.insert("static_key_scope".into(), scope.into());
        }
        if let Some(reservation) = &quota {
            record.insert("output_quota_id".into(), reservation.id.as_str().into());
            record.insert("reserved_output_tokens".into(), reservation.amount.into());
        }
        if let Some(reservation) = &budget.group {
            record.insert("budget_id".into(), reservation.id.as_str().into());
            record.insert("reserved_receivable_atoms".into(), reservation.atoms.into());
        }
        if let Some(reservation) = &budget.account {
            record.insert("account_budget_id".into(), reservation.id.as_str().into());
            record.insert("reserved_cost_atoms".into(), reservation.atoms.into());
        }
        if count > 1
            || quota.is_some()
            || charges.is_some()
            || !budget.is_empty()
            || image_task_id.is_some()
        {
            let reservation = quota.clone();
            let plan = charges.clone();
            let budget_reservation = budget.clone();
            let attempts = ids.clone();
            let reserved = self
                .connection
                .transaction_boxed(
                    move |transaction| {
                        let reservation = reservation.clone();
                        let plan = plan.clone();
                        let budget = budget_reservation.clone();
                        let attempts = attempts.clone();
                        let record = record.clone();
                        let image_task_id = image_task_id.clone();
                        Box::pin(async move {
                            if let Some(reservation) = reservation
                                && !reservation.reserve(transaction).await?
                            {
                                return Ok(false);
                            }
                            if let Some(id) = image_task_id {
                                // 接手和重新预占共用事务，写入失败时保留队列原有预占。
                                Self::release_image_budget(transaction, &id, true).await?;
                            }
                            for attempt in attempts {
                                for budget in [&budget.group, &budget.account].into_iter().flatten()
                                {
                                    budget.reserve(transaction).await?;
                                }
                                let mut record = record.clone();
                                record.insert("id".into(), attempt.as_str().into());
                                insert_usage(transaction.table(TABLE), record).await?;
                                if let Some(plan) = &plan {
                                    plan.register(transaction, &attempt).await?;
                                }
                            }
                            Ok(true)
                        })
                    },
                    3,
                )
                .await?;
            if !reserved {
                return Ok(None);
            }
        } else {
            record.insert("id".into(), ids[0].as_str().into());
            insert_usage(self.connection.table(TABLE), record).await?;
        }
        Ok(Some(
            ids.into_iter()
                .map(|id| UsageAttempt {
                    store: self.clone(),
                    id,
                    quota: quota.clone(),
                    charges: charges.clone(),
                    budget: budget.clone(),
                })
                .collect(),
        ))
    }

    pub(crate) async fn key_summary(
        &self,
        owner: &UsageOwner<'_>,
        days: u8,
        model_window: Range<i64>,
    ) -> DatabaseResult<KeyUsageSummary> {
        let scope = || owner.filter(self.connection.table(TABLE).use_write_pdo());
        let today = now().div_euclid(DAY) * DAY;
        let start = today - i64::from(days - 1) * DAY;
        let (model_group, null_model) = match self.connection.get_driver_name() {
            "mysql" | "mariadb" => ("model, CAST(model AS BINARY)", "NULL"),
            "pgsql" => ("model, model COLLATE \"C\"", "NULL"),
            "sqlite" => ("model, CAST(model AS BLOB)", "NULL"),
            "sqlsrv" => (
                "model, CONVERT(VARBINARY(512), model)",
                "CAST(NULL AS NVARCHAR(255))",
            ),
            _ => ("model", "NULL"),
        };
        let mut recent = scope()
            .r#where("started_at", ">=", start)
            .r#where("started_at", "<", today + DAY)
            .select_raw(
                &format!("{DAY_START} AS day_start, {null_model} AS model, {ROLLUP}"),
                Vec::new(),
            )
            .group_by_raw(DAY_START, Vec::new());
        let mut models = scope()
            .r#where("started_at", ">=", model_window.start)
            .r#where("started_at", "<", model_window.end)
            .select_raw(&format!("NULL AS day_start, model, {ROLLUP}"), Vec::new())
            .group_by_raw(model_group, Vec::new());
        let rows = scope()
            .select_raw(
                &format!("NULL AS day_start, {null_model} AS model, {ROLLUP}"),
                Vec::new(),
            )
            .union_all(&mut recent)?
            .union_all(&mut models)?
            .get_rows()
            .await?;
        let mut total = None;
        let mut buckets = std::collections::BTreeMap::new();
        let mut models = Vec::new();
        for row in rows {
            let totals = UsageTotals::from_row(&row)?;
            match row.get("model") {
                Some(Value::Text(model)) => models.push(ModelUsage {
                    model: model.clone(),
                    totals,
                }),
                Some(Value::Null) => {
                    if let Some(start) = super::managed_keys::integer(&row, "day_start")? {
                        buckets.insert(start, totals);
                    } else {
                        total = Some(totals);
                    }
                }
                _ => return Err(DatabaseError::InvalidScalar),
            }
        }
        models.sort_unstable_by(|left, right| left.model.cmp(&right.model));
        let mut daily = Vec::with_capacity(usize::from(days));
        for offset in 0..days {
            let day = start + i64::from(offset) * DAY;
            let date = openrust::support::facades::Date::create_from_timestamp_utc(day)
                .and_then(|date| date.format("Y-m-d"))
                .map_err(|_| DatabaseError::InvalidScalar)?;
            daily.push(DailyUsage {
                date,
                totals: buckets.remove(&day).unwrap_or_default(),
            });
        }
        Ok(KeyUsageSummary {
            total: total.ok_or(DatabaseError::InvalidScalar)?,
            daily,
            models,
        })
    }

    pub(crate) fn today(daily: &[DailyUsage]) -> Option<&UsageTotals> {
        daily.last().map(|day| &day.totals)
    }

    pub(crate) async fn list(
        &self,
        request: Option<&str>,
        key: Option<&str>,
        before: Option<&str>,
        invocation: (Option<&str>, Option<&str>),
        limit: u64,
        billing: bool,
    ) -> DatabaseResult<(Vec<UsageRecord>, Option<Vec<ChargeRecord>>)> {
        let mut query = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .select(COLUMNS)
            .order_by_desc("id")
            .limit(limit);
        if let Some(request) = request {
            query = query.r#where("request_id", "=", request);
        }
        if let Some(key) = key {
            query = query.r#where("key_id", "=", key);
        }
        if let Some(before) = before {
            query = query.r#where("id", "<", before);
        }
        if let Some(id) = invocation.0 {
            query = query.r#where("consumer_invocation", "=", id);
        }
        if let Some(scope) = invocation.1 {
            query = query.r#where("invocation_scope", "=", scope);
        }
        if !billing {
            let usage = query
                .get_rows()
                .await?
                .iter()
                .map(decode)
                .collect::<DatabaseResult<_>>()?;
            return Ok((usage, None));
        }
        self.billing_page(query).await
    }

    async fn billing_page(
        &self,
        mut page: Builder<'_>,
    ) -> DatabaseResult<(Vec<UsageRecord>, Option<Vec<ChargeRecord>>)> {
        // 先限定用量页，再在同一条查询中读取结算与证据。
        let query = self
            .connection
            .table(TABLE)
            .use_write_pdo()
            .from_sub(&mut page, "usage_page")?
            .left_join_columns(
                billing::TABLE,
                "usage_page.id",
                "=",
                "ai_gateway_charges.attempt_id",
            )
            .select(["usage_page.*"])
            .add_select(billing::COLUMNS);
        let reconcile = self.supports(crate::storage::StorageFeature::Reconciliation);
        let query = if reconcile {
            reconciliation::with_evidence(query, &self.connection)?
        } else {
            query
                .add_select(["ai_gateway_charges.reported_cost_usd"])
                .select_raw("null as evidence_revision", vec![])
        };
        let rows = billing::adjustments::with_adjustments(query)
            .order_by_desc("usage_page.id")
            .order_by_column("ai_gateway_charges.direction", "asc")
            .get_rows()
            .await?;
        let mut actual = reconciliation::actual_costs(&rows)?;
        let mut usage = Vec::<UsageRecord>::new();
        let mut charges = Vec::<ChargeRecord>::new();
        for chunk in rows.chunk_by(|left, right| {
            left.get("id") == right.get("id") && left.get("direction") == right.get("direction")
        }) {
            let row = &chunk[0];
            let id = super::managed_keys::text(row, "id")?;
            if usage.last().is_none_or(|record| record.id != id) {
                usage.push(decode(row)?);
            }
            if matches!(row.get("attempt_id"), Some(Value::Null)) {
                continue;
            }
            let mut charge = billing::decode(row)?;
            if charge.direction == "cost" {
                charge.actual = actual.remove(&id);
            }
            charge.attach_adjustments(chunk)?;
            charges.push(charge);
        }
        Ok((usage, Some(charges)))
    }
}

impl UsageAttempt {
    pub(crate) async fn begin_dispatch(&self) -> DatabaseResult<()> {
        let changed = self
            .store
            .connection
            .table(TABLE)
            .r#where("id", "=", self.id.as_str())
            .where_null("finished_at")
            .where_null("dispatch_started_at")
            .update(Record::from([
                ("dispatch_started_at".into(), now().into()),
                ("usage_state".into(), "unknown".into()),
            ]))
            .await?;
        if changed == 1 {
            Ok(())
        } else {
            Err(DatabaseError::InvalidQuery("AI 网关出站尝试的状态无效"))
        }
    }

    pub(crate) async fn observe(&self, settlement: &Settlement) -> DatabaseResult<()> {
        self.store
            .connection
            .table(TABLE)
            .r#where("id", "=", self.id.as_str())
            .where_null("finished_at")
            .update(settlement.observation())
            .await?;
        Ok(())
    }

    pub(crate) async fn finish(&self, settlement: Settlement) -> DatabaseResult<()> {
        let changed = if self.quota.is_some() || self.charges.is_some() || !self.budget.is_empty() {
            let attempt = self.clone();
            self.store
                .connection
                .transaction_boxed(
                    move |transaction| {
                        let attempt = attempt.clone();
                        let settlement = settlement.clone();
                        Box::pin(async move { attempt.finish_in(transaction, &settlement).await })
                    },
                    3,
                )
                .await?
        } else {
            finish_usage(self.store.connection.table(TABLE), &self.id, &settlement).await?
        };
        if changed == 0 {
            let query = self
                .store
                .connection
                .table(TABLE)
                .use_write_pdo()
                .select(["finished_at"])
                .r#where("id", "=", self.id.as_str());
            let confirmed = query
                .first_row()
                .await?
                .is_some_and(|row| matches!(row.get("finished_at"), Some(Value::Integer(_))));
            if !confirmed {
                return Err(DatabaseError::InvalidQuery("AI 网关用量结算记录不存在"));
            }
        }
        Ok(())
    }

    pub(crate) async fn finish_many(attempts: Vec<(Self, Settlement)>) -> DatabaseResult<()> {
        let Some((first, _)) = attempts.first() else {
            return Ok(());
        };
        first
            .store
            .connection
            .clone()
            .transaction_boxed(
                move |transaction| {
                    let attempts = attempts.clone();
                    Box::pin(async move {
                        for (attempt, settlement) in attempts {
                            if attempt.finish_in(transaction, &settlement).await? != 1 {
                                return Err(DatabaseError::InvalidQuery("AI 网关批量结算状态无效"));
                            }
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await
    }

    pub(crate) async fn finish_image_task(
        &self,
        settlement: Settlement,
        task_id: &str,
        status: i64,
        checkpoint: serde_json::Value,
    ) -> DatabaseResult<()> {
        let attempt = self.clone();
        let task_id = task_id.to_owned();
        self.store
            .connection
            .transaction_boxed(
                move |transaction| {
                    let attempt = attempt.clone();
                    let settlement = settlement.clone();
                    let task_id = task_id.clone();
                    let checkpoint = checkpoint.clone();
                    Box::pin(async move {
                        if !UsageStore::checkpoint_image_task(
                            transaction,
                            &task_id,
                            status,
                            checkpoint,
                        )
                        .await?
                            || attempt.finish_in(transaction, &settlement).await? != 1
                        {
                            return Err(DatabaseError::InvalidQuery("图片任务检查点结算状态无效"));
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await
    }

    async fn finish_in(
        &self,
        transaction: &mut Transaction,
        settlement: &Settlement,
    ) -> DatabaseResult<u64> {
        let changed = finish_usage(transaction.table(TABLE), &self.id, settlement).await?;
        if changed == 1 {
            if let Some(plan) = &self.charges {
                plan.settle(transaction, &self.id, settlement).await?;
                if let Some(group) = &self.budget.group {
                    group
                        .settle(transaction, plan.receivable(settlement))
                        .await?;
                }
                if let Some(account) = &self.budget.account
                    && !budget::settlements::applied(
                        transaction,
                        &self.id,
                        billing::adjustments::Direction::Cost,
                    )
                    .await?
                {
                    account.settle(transaction, plan.cost(settlement)).await?;
                }
            }
            if let Some(quota) = &self.quota {
                if matches!(settlement.state, "not_dispatched" | "not_generated") {
                    quota.settle(transaction, Some(0)).await?;
                } else if settlement.outcome == "completed" {
                    quota.settle(transaction, settlement.output_tokens).await?;
                }
            }
        }
        Ok(changed)
    }
}

async fn insert_usage(query: Builder<'_>, record: Record) -> DatabaseResult<()> {
    if !query.insert(&[record]).await? {
        return Err(DatabaseError::InvalidQuery("AI 网关用量登记失败"));
    }
    Ok(())
}

async fn finish_usage(
    query: Builder<'_>,
    id: &str,
    settlement: &Settlement,
) -> DatabaseResult<u64> {
    finish_usage_fields(query, id, settlement, settlement.observation()).await
}

async fn finish_usage_fields(
    query: Builder<'_>,
    id: &str,
    settlement: &Settlement,
    mut fields: Record,
) -> DatabaseResult<u64> {
    fields.insert("outcome".into(), settlement.outcome.into());
    fields.insert("finished_at".into(), settlement.finished_at.into());
    query
        .r#where("id", "=", id)
        .where_null("finished_at")
        .update(fields)
        .await
}

fn decode(row: &Row) -> DatabaseResult<UsageRecord> {
    let text = |column| super::managed_keys::text(row, column);
    let integer = |column| super::managed_keys::integer(row, column);
    let optional_text = |column| match row.get(column) {
        Some(Value::Text(value)) => Ok(Some(value.clone())),
        Some(Value::Null) => Ok(None),
        _ => Err(DatabaseError::InvalidScalar),
    };
    Ok(UsageRecord {
        id: text("id")?,
        request_id: text("request_id")?,
        key_id: optional_text("key_id")?,
        key: text("key_name")?,
        group: optional_text("group_name")?,
        model: text("model")?,
        provider: text("provider")?,
        upstream_model: text("upstream_model")?,
        endpoint: text("endpoint")?,
        upstream_endpoint: text("upstream_endpoint")?,
        outcome: text("outcome")?,
        status: integer("status")?,
        input_tokens: integer("input_tokens")?,
        output_tokens: integer("output_tokens")?,
        output_images: integer("output_images")?,
        audio_duration_ms: integer("audio_duration_ms")?,
        input_characters: integer("input_characters")?,
        cached_input_tokens: integer("cached_input_tokens")?,
        cache_write_input_tokens: integer("cache_write_input_tokens")?,
        reasoning_tokens: integer("reasoning_tokens")?,
        started_at: integer("started_at")?.ok_or(DatabaseError::InvalidScalar)?,
        finished_at: integer("finished_at")?,
        usage_state: text("usage_state")?,
        dispatch_started_at: integer("dispatch_started_at")?,
        upstream_request_id: optional_text("upstream_request_id")?,
        reported_model: optional_text("reported_model")?,
        consumer_invocation: optional_text("consumer_invocation")?,
        invocation_scope: optional_text("invocation_scope")?,
        model_turn: integer("model_turn")?,
        parent_invocation: optional_text("parent_invocation")?,
        parent_invocation_scope: optional_text("parent_invocation_scope")?,
        parent_model_turn: integer("parent_model_turn")?,
        parent_tool_invocation: optional_text("parent_tool_invocation")?,
        resource_id: optional_text("resource_id")?,
        resource_usage: optional_text("resource_usage")?
            .as_deref()
            .map(serde_json::from_str)
            .transpose()
            .map_err(|_| DatabaseError::InvalidScalar)?,
    })
}

impl UsageTotals {
    fn from_row(row: &Row) -> DatabaseResult<Self> {
        fn number(row: &Row, column: &str) -> DatabaseResult<Option<u64>> {
            match row.get(column) {
                Some(Value::Unsigned(value)) => Ok(Some(*value)),
                Some(Value::Integer(value)) => u64::try_from(*value)
                    .map(Some)
                    .map_err(|_| DatabaseError::InvalidScalar),
                Some(Value::Text(value)) => value
                    .parse()
                    .map(Some)
                    .map_err(|_| DatabaseError::InvalidScalar),
                Some(Value::Null) => Ok(None),
                _ => Err(DatabaseError::InvalidScalar),
            }
        }

        let count = |column| number(row, column)?.ok_or(DatabaseError::InvalidScalar);
        Ok(Self {
            requests: count("requests")?,
            attempts: count("attempts")?,
            settled_attempts: count("settled_attempts")?,
            input_tokens: number(row, "input_tokens")?,
            output_tokens: number(row, "output_tokens")?,
            output_images: number(row, "output_images")?,
            audio_duration_ms: number(row, "audio_duration_ms")?,
            input_characters: number(row, "input_characters")?,
            cache_read_tokens: number(row, "cache_read_tokens")?,
            cache_creation_tokens: number(row, "cache_creation_tokens")?,
            reasoning_tokens: number(row, "reasoning_tokens")?,
            total_tokens: number(row, "total_tokens")?,
        })
    }
}
