use jiff::Timestamp;
use serde_json::{Map, Value as Json};

use crate::{
    database::{
        Connection, DatabaseError, DatabaseResult, Row, Transaction, Value,
        query::{Builder, Record},
    },
    queue::{Payload, QueueError, QueueResult, backend},
};

use super::{
    Batch, BatchCallbackAction, BatchContinuation, BatchPhase, BatchTransition,
    PendingBatchCallbacks, PendingBatchContinuation,
};

/// Persists queue batches in a configured SQL table.
#[derive(Clone)]
pub struct DatabaseBatchRepository {
    connection: Connection,
    table: String,
    jobs_table: String,
}

pub(crate) struct BatchMemberState {
    pub(crate) settled: bool,
    pub(crate) next: Option<Payload>,
    pub(crate) continuation: Option<PendingBatchContinuation>,
    pub(crate) callbacks: Option<PendingBatchCallbacks>,
}

#[derive(Clone)]
pub(crate) struct BatchMemberUpdate {
    pub(crate) job: String,
    pub(crate) succeeded: bool,
    pub(crate) skipped: bool,
    pub(crate) added: u32,
    pub(crate) rest: Vec<String>,
    pub(crate) joined: Vec<String>,
    pub(crate) failure: Option<String>,
    pub(crate) failure_timeout: Option<std::time::Duration>,
    pub(crate) next: Option<Payload>,
}

impl DatabaseBatchRepository {
    pub fn new(connection: Connection, table: impl Into<String>) -> QueueResult<Self> {
        let table = table.into();
        connection.queue_table(&table).map_err(backend)?;
        Ok(Self {
            connection,
            table,
            jobs_table: "job_batch_jobs".into(),
        })
    }

    pub(crate) fn with_jobs_table(mut self, table: String) -> QueueResult<Self> {
        self.connection.queue_table(&table).map_err(backend)?;
        self.jobs_table = table;
        Ok(self)
    }

    pub(crate) async fn insert_members(
        &self,
        transaction: &mut Transaction,
        id: &str,
        members: &[String],
    ) -> DatabaseResult<()> {
        for chunk in members.chunks(200) {
            let rows: Vec<Record> = chunk
                .iter()
                .map(|job| {
                    [
                        ("batch_id".into(), id.into()),
                        ("job_id".into(), job.as_str().into()),
                        ("status".into(), "pending".into()),
                    ]
                    .into_iter()
                    .collect()
                })
                .collect();
            transaction.table(&self.jobs_table).insert(&rows).await?;
        }
        Ok(())
    }

    async fn move_members(
        &self,
        transaction: &mut Transaction,
        id: &str,
        members: &[String],
        from: &str,
        to: &str,
    ) -> DatabaseResult<u32> {
        let mut changed = 0;
        for chunk in members.chunks(200) {
            let count = transaction
                .table(&self.jobs_table)
                .r#where("batch_id", "=", id)
                .r#where("status", "=", from)
                .where_in(
                    "job_id",
                    chunk.iter().map(|id| id.as_str().into()).collect(),
                )
                .update(
                    [("status".into(), to.into())]
                        .into_iter()
                        .collect::<Record>(),
                )
                .await?;
            let count = u32::try_from(count).map_err(|_| invalid())?;
            changed = increment(changed, count)?;
        }
        u32::try_from(changed).map_err(|_| invalid())
    }

    pub async fn store(
        &self,
        name: impl Into<String>,
        options: Map<String, Json>,
    ) -> QueueResult<Batch> {
        let batch = new_batch(name.into(), options, 0)?;
        self.connection
            .table(&self.table)
            .insert(&[insert_values(&batch).map_err(backend)?])
            .await
            .map_err(backend)?;
        Ok(batch)
    }

    pub(crate) fn uses_connection(&self, connection: &Connection) -> bool {
        self.connection.same_query_source(connection)
    }

    pub(crate) async fn begin(&self) -> QueueResult<Transaction> {
        self.connection.begin_transaction().await.map_err(backend)
    }

    pub(crate) async fn store_in_transaction(
        &self,
        transaction: &mut Transaction,
        batch: &Batch,
    ) -> QueueResult<()> {
        transaction
            .table(&self.table)
            .insert(&[insert_values(batch).map_err(backend)?])
            .await
            .map_err(backend)?;
        Ok(())
    }

    pub(crate) async fn find_in_transaction(
        &self,
        transaction: &mut Transaction,
        id: &str,
    ) -> QueueResult<Option<Batch>> {
        transaction
            .table(&self.table)
            .r#where("id", "=", id)
            .first_row()
            .await
            .map_err(backend)?
            .map(decode)
            .transpose()
            .map_err(backend)
    }

    pub(crate) async fn append_in_transaction(
        &self,
        transaction: &mut Transaction,
        id: &str,
        count: u32,
    ) -> QueueResult<Option<Batch>> {
        if count == 0 {
            return self.find_in_transaction(transaction, id).await;
        }
        let changed = transaction
            .table(&self.table)
            .r#where("id", "=", id)
            .r#where("total_jobs", "<=", i64::from(i32::MAX) - i64::from(count))
            .increment_with(
                "total_jobs",
                i64::from(count),
                [("finished_at".into(), Value::Null)].into_iter().collect(),
            )
            .await
            .map_err(backend)?;
        if changed == 0 {
            return if self.find_in_transaction(transaction, id).await?.is_some() {
                Err(QueueError::InvalidPayload)
            } else {
                Ok(None)
            };
        }
        transaction
            .table(&self.table)
            .r#where("id", "=", id)
            .increment("pending_jobs", i64::from(count))
            .await
            .map_err(backend)?;
        self.find_in_transaction(transaction, id).await
    }

    pub(crate) async fn record(
        &self,
        id: &str,
        update: BatchMemberUpdate,
    ) -> QueueResult<Option<BatchTransition>> {
        let repository = self.clone();
        let id = id.to_owned();
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let repository = repository.clone();
                    let id = id.clone();
                    let update = update.clone();
                    Box::pin(async move {
                        let Some(row) = transaction
                            .table(&repository.table)
                            .r#where("id", "=", id.as_str())
                            .lock_for_update()
                            .first_row()
                            .await?
                        else {
                            return Ok(None);
                        };
                        let mut batch = decode(row)?;
                        if batch.tracks_members() {
                            return repository.record_members(transaction, batch, &update).await;
                        }
                        let mut before = BatchState::capture(&batch);
                        let BatchMemberUpdate {
                            job,
                            added,
                            succeeded,
                            ..
                        } = update;
                        let first =
                            batch.pending_jobs == batch.total_jobs && batch.failed_jobs == 0;
                        let was_terminal = all_jobs_terminal(&batch);
                        let mut phases = Vec::new();
                        let started;
                        let mut canceled = false;
                        if succeeded {
                            phases.push(BatchPhase::Progress);
                            batch.total_jobs = increment(batch.total_jobs, added)?;
                            batch.pending_jobs = increment(
                                batch.pending_jobs.checked_sub(1).ok_or(invalid())?,
                                added,
                            )?;
                            batch.failed_job_ids.retain(|failed| failed != &job);
                            started = first.then(|| batch.clone());
                            if batch.pending_jobs == 0 {
                                batch.finished_at = Some(now());
                                phases.push(BatchPhase::Then);
                            }
                        } else {
                            batch.failed_jobs = increment(batch.failed_jobs, 1)?;
                            if !batch.failed_job_ids.contains(&job) {
                                batch.failed_job_ids.push(job.clone());
                            }
                            if batch.allows_failures() {
                                phases.extend([BatchPhase::Progress, BatchPhase::Failure]);
                            }
                            if batch.failed_jobs == 1 {
                                phases.push(BatchPhase::Catch);
                            }
                            started = first.then(|| batch.clone());
                            if !batch.allows_failures() && !batch.cancelled() {
                                canceled = true;
                                let now = now();
                                batch.cancelled_at = Some(now);
                                batch.finished_at = Some(now);
                            }
                        }
                        let terminal = !was_terminal && all_jobs_terminal(&batch);
                        if terminal {
                            phases.push(BatchPhase::Finally);
                        }
                        let mut continuation = None;
                        let mut chain_catches = Vec::new();
                        if (canceled || terminal)
                            && let Some(raw) = batch.options.remove(BatchContinuation::OPTION)
                        {
                            before.options_changed = true;
                            let next: BatchContinuation =
                                serde_json::from_value(raw).map_err(|_| invalid())?;
                            if canceled {
                                chain_catches = next.catches;
                            } else if !batch.cancelled() {
                                continuation = Some(next);
                            }
                        }
                        before
                            .persist(transaction, &repository.table, &batch)
                            .await?;
                        Ok(Some(BatchTransition {
                            batch,
                            phases,
                            started,
                            canceled,
                            continuation,
                            chain_catches,
                            callbacks: None,
                        }))
                    })
                },
                10,
            )
            .await
            .map_err(backend)
    }

    async fn record_members(
        &self,
        transaction: &mut Transaction,
        mut batch: Batch,
        update: &BatchMemberUpdate,
    ) -> DatabaseResult<Option<BatchTransition>> {
        let mut before = BatchState::capture(&batch);
        let BatchMemberUpdate {
            job,
            succeeded,
            skipped,
            rest,
            joined,
            failure,
            next,
            ..
        } = update;
        let (job, succeeded, skipped) = (job.as_str(), *succeeded, *skipped);
        let first = batch.pending_jobs == batch.total_jobs && batch.failed_jobs == 0;
        let was_finished = batch.finished();
        let was_pending = batch.pending_jobs;
        let was_failed = batch.failed_jobs;
        let status = if skipped {
            "skipped"
        } else if succeeded {
            "succeeded"
        } else {
            "failed"
        };
        let current = [job.to_owned()];
        let mut changed = self
            .move_members(transaction, &batch.id, &current, "pending", status)
            .await?;
        let retried = succeeded
            && !skipped
            && changed == 0
            && self
                .move_members(transaction, &batch.id, &current, "failed", "succeeded")
                .await?
                != 0;
        if retried {
            changed = 1;
        }
        if changed == 0 {
            return Ok(None);
        }

        let mut phases = Vec::new();
        let mut canceled = false;
        if skipped || !succeeded {
            let skipped_count = self
                .move_members(transaction, &batch.id, rest, "pending", "skipped")
                .await?;
            let count = if skipped {
                increment(u64::from(changed), skipped_count)?
            } else {
                u64::from(skipped_count)
            };
            batch.pending_jobs = batch.pending_jobs.checked_sub(count).ok_or(invalid())?;
        }
        if succeeded && !skipped {
            let revived = if retried {
                self.move_members(transaction, &batch.id, rest, "skipped", "pending")
                    .await?
            } else {
                0
            };
            if retried {
                batch.failed_jobs = batch.failed_jobs.checked_sub(1).ok_or(invalid())?;
                batch.failed_job_ids.retain(|failed| failed != job);
            }
            self.insert_members(transaction, &batch.id, joined).await?;
            if let Some(next) = next {
                transaction
                    .table(&self.jobs_table)
                    .r#where("batch_id", "=", batch.id.as_str())
                    .r#where("job_id", "=", job)
                    .update(
                        [(
                            "chain_publication".into(),
                            serde_json::to_string(next).map_err(|_| invalid())?.into(),
                        )]
                        .into_iter()
                        .collect::<Record>(),
                    )
                    .await?;
            }
            let joined = u32::try_from(joined.len()).map_err(|_| invalid())?;
            batch.total_jobs = increment(batch.total_jobs, joined)?;
            batch.pending_jobs = increment(
                increment(
                    batch
                        .pending_jobs
                        .checked_sub(u64::from(changed))
                        .ok_or(invalid())?,
                    revived,
                )?,
                joined,
            )?;
            phases.push(BatchPhase::Progress);
        } else if !skipped {
            batch.failed_jobs = increment(batch.failed_jobs, changed)?;
            batch.failed_job_ids.push(job.to_owned());
            if batch.allows_failures() {
                phases.extend([BatchPhase::Progress, BatchPhase::Failure]);
            }
            if was_failed == 0 {
                phases.push(BatchPhase::Catch);
            }
            if !batch.allows_failures() && !batch.cancelled() {
                batch.cancelled_at = Some(now());
                canceled = true;
            }
        }
        let finished = all_jobs_terminal(&batch);
        if finished != was_finished {
            batch.finished_at = finished.then(now);
        }
        if !batch.cancelled() && was_pending > 0 && batch.pending_jobs == 0 {
            phases.push(BatchPhase::Then);
        }
        if finished && !was_finished {
            phases.push(BatchPhase::Finally);
        }
        let mut continuation = None;
        let mut chain_catches = Vec::new();
        if (canceled || finished)
            && let Some(raw) = batch.options.remove(BatchContinuation::OPTION)
        {
            before.options_changed = true;
            let mut next: BatchContinuation = serde_json::from_value(raw).map_err(|_| invalid())?;
            if canceled {
                chain_catches = std::mem::take(&mut next.catches);
                next.failure = failure.clone();
                next.failure_timeout = update.failure_timeout;
            }
            if finished && (next.parent.is_some() || !batch.cancelled()) {
                let pending = PendingBatchContinuation {
                    continuation: next.clone(),
                    cancelled: batch.cancelled(),
                };
                transaction
                    .table(&self.jobs_table)
                    .r#where("batch_id", "=", batch.id.as_str())
                    .r#where("job_id", "=", job)
                    .update(
                        [(
                            "batch_continuation".into(),
                            serde_json::to_string(&pending)
                                .map_err(|_| invalid())?
                                .into(),
                        )]
                        .into_iter()
                        .collect::<Record>(),
                    )
                    .await?;
                continuation = Some(next);
            } else if next.parent.is_some() {
                batch.options.insert(
                    BatchContinuation::OPTION.into(),
                    serde_json::to_value(next).map_err(|_| invalid())?,
                );
            }
        }
        let mut actions = std::collections::VecDeque::new();
        for phase in &phases {
            if matches!(phase, BatchPhase::Then) {
                actions.push_back(BatchCallbackAction::Finished);
            }
            actions.extend(
                phase
                    .entries(&batch)
                    .cloned()
                    .map(|entry| BatchCallbackAction::Callback(*phase, entry)),
            );
            if matches!(phase, BatchPhase::Catch) {
                actions.extend(
                    chain_catches
                        .iter()
                        .cloned()
                        .map(BatchCallbackAction::ChainCatch),
                );
            }
        }
        let callbacks = (!actions.is_empty()).then(|| PendingBatchCallbacks {
            batch: batch.clone(),
            failure: failure.clone(),
            failure_timeout: update.failure_timeout,
            actions,
        });
        if let Some(callbacks) = &callbacks {
            transaction
                .table(&self.jobs_table)
                .r#where("batch_id", "=", batch.id.as_str())
                .r#where("job_id", "=", job)
                .update(
                    [(
                        "batch_callbacks".into(),
                        serde_json::to_string(callbacks)
                            .map_err(|_| invalid())?
                            .into(),
                    )]
                    .into_iter()
                    .collect::<Record>(),
                )
                .await?;
        }
        before.persist(transaction, &self.table, &batch).await?;
        Ok(Some(BatchTransition {
            started: first.then(|| batch.clone()),
            batch,
            phases,
            canceled,
            continuation,
            chain_catches,
            callbacks,
        }))
    }

    /// 仅对跟踪成员的批次返回精确成功数。未跟踪时不能把已处理数当成成功数。
    pub async fn succeeded_jobs(&self, batch: &Batch) -> QueueResult<Option<u64>> {
        Ok(self
            .succeeded_job_counts(std::slice::from_ref(batch))
            .await?
            .remove(&batch.id))
    }

    /// 按页汇总成员状态。已跟踪但无人成功的批次返回零，未跟踪的批次不出现在映射中。
    pub async fn succeeded_job_counts(
        &self,
        batches: &[Batch],
    ) -> QueueResult<std::collections::BTreeMap<String, u64>> {
        let mut counts = std::collections::BTreeMap::new();
        for page in batches.chunks(100) {
            let mut ids = Vec::new();
            for batch in page.iter().filter(|b| b.tracks_members()) {
                counts.insert(batch.id.clone(), 0);
                ids.push(Value::from(batch.id.clone()));
            }
            if ids.is_empty() {
                continue;
            }
            let rows = self
                .connection
                .table(&self.jobs_table)
                .use_write_pdo()
                .where_in("batch_id", ids)
                .r#where("status", "=", "succeeded")
                .select(["batch_id"])
                .select_raw("COUNT(*) AS successes", vec![])
                .group_by(["batch_id"])
                .get_rows()
                .await
                .map_err(backend)?;
            for row in rows {
                let id = row.try_get::<String>("batch_id").map_err(backend)?;
                let total = row.try_get::<i64>("successes").map_err(backend)?;
                counts.insert(id, u64::try_from(total).map_err(backend)?);
            }
        }
        Ok(counts)
    }

    /// Returns batches newest first, optionally before the supplied ID.
    pub async fn get(&self, limit: u64, before: Option<&str>) -> QueueResult<Vec<Batch>> {
        self.page(limit, before, None).await
    }

    /// 按批次声明的投递目标翻页。未指定的选项按当前连接和队列默认值解析。
    pub async fn get_for_queue(
        &self,
        limit: u64,
        before: Option<&str>,
        connection: &str,
        queue: &str,
        default_connection: &str,
        default_queue: &str,
    ) -> QueueResult<Vec<Batch>> {
        self.page(
            limit,
            before,
            Some((connection, queue, default_connection, default_queue)),
        )
        .await
    }

    async fn page(
        &self,
        limit: u64,
        before: Option<&str>,
        destination: Option<(&str, &str, &str, &str)>,
    ) -> QueueResult<Vec<Batch>> {
        let mut query = self
            .connection
            .table(&self.table)
            .use_write_pdo()
            .order_by_column("id", "desc")
            .limit(limit.min(100));
        if let Some(before) = before {
            query = query.r#where("id", "<", before);
        }
        if let Some((connection, queue, default_connection, default_queue)) = destination {
            let predicate = match self.connection.get_driver_name() {
                "pgsql" => {
                    "COALESCE(options::jsonb ->> 'connection', ?) = ? AND COALESCE(options::jsonb ->> 'queue', ?) = ?"
                }
                "mysql" | "mariadb" => {
                    "BINARY COALESCE(JSON_UNQUOTE(JSON_EXTRACT(options, '$.connection')), ?) = ? AND BINARY COALESCE(JSON_UNQUOTE(JSON_EXTRACT(options, '$.queue')), ?) = ?"
                }
                "sqlite" => {
                    "COALESCE(json_extract(options, '$.connection'), ?) = ? AND COALESCE(json_extract(options, '$.queue'), ?) = ?"
                }
                _ => return Err(QueueError::InvalidBatchConnection),
            };
            query = query.where_raw(
                predicate,
                vec![
                    default_connection.into(),
                    connection.into(),
                    default_queue.into(),
                    queue.into(),
                ],
            );
        }
        query
            .get_rows()
            .await
            .map_err(backend)?
            .into_iter()
            .map(decode)
            .collect::<DatabaseResult<Vec<_>>>()
            .map_err(backend)
    }

    pub async fn find(&self, id: &str) -> QueueResult<Option<Batch>> {
        self.connection
            .table(&self.table)
            .use_write_pdo()
            .r#where("id", "=", id)
            .first_row()
            .await
            .map_err(backend)?
            .map(decode)
            .transpose()
            .map_err(backend)
    }

    pub(crate) async fn member_state(
        &self,
        id: &str,
        job: &str,
    ) -> QueueResult<Option<BatchMemberState>> {
        let row = self
            .connection
            .table(&self.jobs_table)
            .use_write_pdo()
            .r#where("batch_id", "=", id)
            .r#where("job_id", "=", job)
            .first_row()
            .await
            .map_err(backend)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let settled = match row.get("status") {
            Some(Value::Text(status)) if matches!(status.as_str(), "succeeded" | "skipped") => true,
            Some(Value::Text(status)) if matches!(status.as_str(), "pending" | "failed") => false,
            _ => return Err(QueueError::InvalidPayload),
        };
        let next = match row.get("chain_publication") {
            None | Some(Value::Null) => None,
            Some(Value::Text(payload)) => Some(serde_json::from_str(payload).map_err(backend)?),
            _ => return Err(QueueError::InvalidPayload),
        };
        let continuation = match row.get("batch_continuation") {
            None | Some(Value::Null) => None,
            Some(Value::Text(payload)) => Some(serde_json::from_str(payload).map_err(backend)?),
            _ => return Err(QueueError::InvalidPayload),
        };
        let callbacks = match row.get("batch_callbacks") {
            None | Some(Value::Null) => None,
            Some(Value::Text(payload)) => Some(serde_json::from_str(payload).map_err(backend)?),
            _ => return Err(QueueError::InvalidPayload),
        };
        Ok(Some(BatchMemberState {
            settled,
            next,
            continuation,
            callbacks,
        }))
    }

    pub(crate) async fn save_batch_callbacks(
        &self,
        id: &str,
        job: &str,
        callbacks: &PendingBatchCallbacks,
    ) -> QueueResult<()> {
        let value = if callbacks.actions.is_empty() {
            Value::Null
        } else {
            serde_json::to_string(callbacks).map_err(backend)?.into()
        };
        self.connection
            .table(&self.jobs_table)
            .r#where("batch_id", "=", id)
            .r#where("job_id", "=", job)
            .update(
                [("batch_callbacks".into(), value)]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await
            .map_err(backend)?;
        Ok(())
    }

    pub(crate) async fn finish_batch_continuation(&self, id: &str, job: &str) -> QueueResult<()> {
        self.connection
            .table(&self.jobs_table)
            .r#where("batch_id", "=", id)
            .r#where("job_id", "=", job)
            .update(
                [("batch_continuation".into(), Value::Null)]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await
            .map_err(backend)?;
        Ok(())
    }

    pub(crate) async fn finish_chain_publication(&self, id: &str, job: &str) -> QueueResult<()> {
        self.connection
            .table(&self.jobs_table)
            .r#where("batch_id", "=", id)
            .r#where("job_id", "=", job)
            .update(
                [("chain_publication".into(), Value::Null)]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await
            .map_err(backend)?;
        Ok(())
    }

    pub async fn increment_total_jobs(&self, id: &str, amount: u32) -> QueueResult<Option<Batch>> {
        self.update(id, move |batch| {
            batch.total_jobs = increment(batch.total_jobs, amount)?;
            batch.pending_jobs = increment(batch.pending_jobs, amount)?;
            batch.finished_at = None;
            Ok(())
        })
        .await
    }

    pub async fn decrement_pending_jobs(
        &self,
        id: &str,
        job_id: &str,
    ) -> QueueResult<Option<Batch>> {
        let job_id = job_id.to_owned();
        self.update(id, move |batch| {
            batch.pending_jobs = batch.pending_jobs.checked_sub(1).ok_or(invalid())?;
            batch.failed_job_ids.retain(|failed| failed != &job_id);
            Ok(())
        })
        .await
    }

    pub async fn increment_failed_jobs(
        &self,
        id: &str,
        job_id: &str,
    ) -> QueueResult<Option<Batch>> {
        let job_id = job_id.to_owned();
        self.update(id, move |batch| {
            batch.failed_jobs = increment(batch.failed_jobs, 1)?;
            if !batch.failed_job_ids.contains(&job_id) {
                batch.failed_job_ids.push(job_id.clone());
            }
            Ok(())
        })
        .await
    }

    pub async fn mark_as_finished(&self, id: &str) -> QueueResult<Option<Batch>> {
        self.update(id, |batch| {
            batch.finished_at = Some(now());
            Ok(())
        })
        .await
    }

    pub async fn cancel(&self, id: &str) -> QueueResult<Option<Batch>> {
        self.cancel_once(id).await.map(|(batch, _)| batch)
    }

    pub(crate) async fn cancel_once(&self, id: &str) -> QueueResult<(Option<Batch>, bool)> {
        let (table, id) = (self.table.clone(), id.to_owned());
        let now = crate::support::timestamp_seconds(now());
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let (table, id) = (table.clone(), id.clone());
                    Box::pin(async move {
                        let batch = transaction
                            .table(&table)
                            .r#where("id", "=", id.as_str())
                            .lock_for_update()
                            .first_row()
                            .await?
                            .map(decode)
                            .transpose()?;
                        let Some(batch) = batch else {
                            return Ok((None, false));
                        };
                        let mut changes: Record =
                            [("cancelled_at".into(), now.into())].into_iter().collect();
                        if !batch.tracks_members() {
                            changes.insert("finished_at".into(), now.into());
                        }
                        let changed = transaction
                            .table(&table)
                            .r#where("id", "=", id.as_str())
                            .where_null("cancelled_at")
                            .update(changes)
                            .await?
                            != 0;
                        let batch = transaction
                            .table(&table)
                            .r#where("id", "=", id.as_str())
                            .first_row()
                            .await?
                            .map(decode)
                            .transpose()?;
                        Ok((batch, changed))
                    })
                },
                10,
            )
            .await
            .map_err(backend)
    }

    pub async fn delete(&self, id: &str) -> QueueResult<bool> {
        let mut transaction = self.begin().await?;
        let batch = transaction
            .table(&self.table)
            .r#where("id", "=", id)
            .lock_for_update()
            .first_row()
            .await
            .map_err(backend)?
            .map(decode)
            .transpose()
            .map_err(backend)?;
        let Some(batch) = batch else {
            transaction.commit().await.map_err(backend)?;
            return Ok(false);
        };
        let deleted = self.delete_locked(&mut transaction, &batch).await?;
        transaction.commit().await.map_err(backend)?;
        Ok(deleted)
    }

    async fn delete_locked(
        &self,
        transaction: &mut Transaction,
        batch: &Batch,
    ) -> QueueResult<bool> {
        if batch.tracks_members() {
            transaction
                .table(&self.jobs_table)
                .r#where("batch_id", "=", batch.id.as_str())
                .delete()
                .await
                .map_err(backend)?;
        }
        transaction
            .table(&self.table)
            .r#where("id", "=", batch.id.as_str())
            .delete()
            .await
            .map(|rows| rows != 0)
            .map_err(backend)
    }

    pub async fn prune(&self, before: Timestamp) -> QueueResult<u64> {
        self.prune_matching(|query| {
            query.where_not_null("finished_at").r#where(
                "finished_at",
                "<",
                crate::support::timestamp_seconds(before),
            )
        })
        .await
    }

    pub async fn prune_unfinished(&self, before: Timestamp) -> QueueResult<u64> {
        self.prune_matching(|query| {
            query.where_null("finished_at").r#where(
                "created_at",
                "<",
                crate::support::timestamp_seconds(before),
            )
        })
        .await
    }

    pub async fn prune_cancelled(&self, before: Timestamp) -> QueueResult<u64> {
        self.prune_matching(|query| {
            query.where_not_null("cancelled_at").r#where(
                "created_at",
                "<",
                crate::support::timestamp_seconds(before),
            )
        })
        .await
    }

    async fn prune_matching(
        &self,
        predicate: impl for<'a> Fn(Builder<'a>) -> Builder<'a>,
    ) -> QueueResult<u64> {
        let mut total = 0;
        loop {
            let mut transaction = self.begin().await?;
            let batches = predicate(transaction.table(&self.table))
                .order_by_column("id", "asc")
                .limit(200)
                .lock_for_update()
                .get_rows()
                .await
                .map_err(backend)?
                .into_iter()
                .map(decode)
                .collect::<DatabaseResult<Vec<_>>>()
                .map_err(backend)?;
            if batches.is_empty() {
                transaction.commit().await.map_err(backend)?;
                return Ok(total);
            }
            // 只清理本轮锁定的批次。普通批次可能没有成员表。
            let mut tracked = Vec::new();
            let mut ids = Vec::with_capacity(batches.len());
            for batch in batches {
                if batch.tracks_members() {
                    tracked.push(batch.id.clone().into());
                }
                ids.push(batch.id.into());
            }
            if !tracked.is_empty() {
                transaction
                    .table(&self.jobs_table)
                    .where_in("batch_id", tracked)
                    .delete()
                    .await
                    .map_err(backend)?;
            }
            let count = transaction
                .table(&self.table)
                .where_in("id", ids)
                .delete()
                .await
                .map_err(backend)?;
            transaction.commit().await.map_err(backend)?;
            total += count;
            if count == 0 {
                return Ok(total);
            }
        }
    }

    async fn update(
        &self,
        id: &str,
        apply: impl Fn(&mut Batch) -> DatabaseResult<()> + Clone + Send + 'static,
    ) -> QueueResult<Option<Batch>> {
        let table = self.table.clone();
        let id = id.to_owned();
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let table = table.clone();
                    let id = id.clone();
                    let apply = apply.clone();
                    Box::pin(async move {
                        let Some(row) = transaction
                            .table(&table)
                            .r#where("id", "=", id.as_str())
                            .lock_for_update()
                            .first_row()
                            .await?
                        else {
                            return Ok(None);
                        };
                        let mut batch = decode(row)?;
                        let before = BatchState::capture(&batch);
                        apply(&mut batch)?;
                        before.persist(transaction, &table, &batch).await?;
                        Ok(Some(batch))
                    })
                },
                10,
            )
            .await
            .map_err(backend)
    }
}

fn all_jobs_terminal(batch: &Batch) -> bool {
    usize::try_from(batch.pending_jobs).is_ok_and(|pending| pending == batch.failed_job_ids.len())
}

pub(crate) fn new_batch(
    name: String,
    options: Map<String, Json>,
    count: u32,
) -> QueueResult<Batch> {
    let count = u64::from(count);
    let mut batch = Batch::new(
        crate::queue::BatchId::generate(),
        Some(name),
        (count, count, 0),
        now(),
        None,
        None,
    );
    batch.options = options;
    Ok(batch)
}

fn insert_values(batch: &Batch) -> DatabaseResult<Record> {
    let mut values = state(batch, None)?;
    values.extend([
        ("id".into(), batch.id.as_str().into()),
        ("name".into(), batch.name.as_str().into()),
        (
            "options".into(),
            Json::Object(batch.options.clone()).to_string().into(),
        ),
        (
            "created_at".into(),
            crate::support::timestamp_seconds(batch.created_at).into(),
        ),
    ]);
    Ok(values)
}

fn increment(value: u64, amount: u32) -> DatabaseResult<u64> {
    value
        .checked_add(u64::from(amount))
        .filter(|value| i32::try_from(*value).is_ok())
        .ok_or(invalid())
}

// 行锁内只保存标量快照。一次结算只会追加或移除失败 ID，不会就地替换。
struct BatchState {
    total: u64,
    pending: u64,
    failed: u64,
    failed_ids: usize,
    cancelled: Option<Timestamp>,
    finished: Option<Timestamp>,
    options_changed: bool,
}

impl BatchState {
    fn capture(batch: &Batch) -> Self {
        Self {
            total: batch.total_jobs,
            pending: batch.pending_jobs,
            failed: batch.failed_jobs,
            failed_ids: batch.failed_job_ids.len(),
            cancelled: batch.cancelled_at,
            finished: batch.finished_at,
            options_changed: false,
        }
    }

    async fn persist(
        self,
        transaction: &mut Transaction,
        table: &str,
        batch: &Batch,
    ) -> DatabaseResult<()> {
        let changes = state(batch, Some(&self))?;
        if !changes.is_empty() {
            transaction
                .table(table)
                .r#where("id", "=", batch.id.as_str())
                .update(changes)
                .await?;
        }
        Ok(())
    }
}

fn state(batch: &Batch, old: Option<&BatchState>) -> DatabaseResult<Record> {
    let mut values = Record::new();
    for (key, current, previous) in [
        ("total_jobs", batch.total_jobs, old.map(|b| b.total)),
        ("pending_jobs", batch.pending_jobs, old.map(|b| b.pending)),
        ("failed_jobs", batch.failed_jobs, old.map(|b| b.failed)),
    ] {
        if Some(current) != previous {
            let count = i32::try_from(current).map_err(|_| invalid())?;
            values.insert(key.into(), Value::Integer(count.into()));
        }
    }
    if old.is_none_or(|b| b.failed_ids != batch.failed_job_ids.len()) {
        values.insert(
            "failed_job_ids".into(),
            serde_json::to_string(&batch.failed_job_ids)
                .map_err(|_| invalid())?
                .into(),
        );
    }
    if old.is_none_or(|b| b.options_changed) {
        values.insert(
            "options".into(),
            serde_json::to_string(&batch.options)
                .map_err(|_| invalid())?
                .into(),
        );
    }
    for (key, current, previous) in [
        ("cancelled_at", batch.cancelled_at, old.map(|b| b.cancelled)),
        ("finished_at", batch.finished_at, old.map(|b| b.finished)),
    ] {
        if Some(current) != previous {
            values.insert(
                key.into(),
                current.map_or(Value::Null, |date| {
                    crate::support::timestamp_seconds(date).into()
                }),
            );
        }
    }
    Ok(values)
}

fn decode(row: Row) -> DatabaseResult<Batch> {
    let text = |key| match row.get(key) {
        Some(Value::Text(value)) => Ok(value.as_str()),
        _ => Err(invalid()),
    };
    let count = |key| match row.get(key) {
        Some(Value::Integer(value)) => u64::try_from(*value).map_err(|_| invalid()),
        _ => Err(invalid()),
    };
    let time = |key| match row.get(key) {
        Some(Value::Integer(value)) => Timestamp::from_second(*value)
            .ok()
            .map(Some)
            .ok_or(invalid()),
        Some(Value::Null) => Ok(None),
        _ => Err(invalid()),
    };
    let options = match row.get("options") {
        Some(Value::Null) => Map::new(),
        Some(Value::Text(value)) => serde_json::from_str(value).map_err(|_| invalid())?,
        _ => return Err(invalid()),
    };
    Ok(Batch {
        id: text("id")?.into(),
        name: text("name")?.into(),
        total_jobs: count("total_jobs")?,
        pending_jobs: count("pending_jobs")?,
        failed_jobs: count("failed_jobs")?,
        failed_job_ids: serde_json::from_str(text("failed_job_ids")?).map_err(|_| invalid())?,
        options,
        cancelled_at: time("cancelled_at")?,
        created_at: time("created_at")?.ok_or(invalid())?,
        finished_at: time("finished_at")?,
    })
}

fn now() -> Timestamp {
    Timestamp::from_second(crate::support::timestamp_seconds(Timestamp::now()))
        .expect("valid whole second")
}

const fn invalid() -> DatabaseError {
    DatabaseError::InvalidQuery("job batch state")
}
