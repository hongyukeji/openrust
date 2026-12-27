use super::{DeferredProcessingPolicy, ProcessWebhookJob, QueueRoute, QueuedWebhookJob, Receipt};
use crate::{DatabaseWebhookStore, Error, Result, storage::text};
use openrust::database::Value;
use openrust::queue::{
    DispatchOptions, DispatchResult, Payload, QueueError, QueueFacade, QueueManager,
};
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};
use tokio::time::{Instant, timeout_at};

pub(super) const RECOVERY_JOB_PREFIX: &str = "openrust_webhook_client::dispatch_recovery::";
const RECOVERY_BUDGET: Duration = Duration::from_secs(30);
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(15);
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// 可持久化的具名队列路由。只保存连接、队列、Job 注册名及选项。
pub struct RecoveryDispatch(QueueRoute);

/// 一次有界扫描的候选、已派发和待重试数量。
#[derive(Default)]
pub struct DispatchRecoveryReport {
    pub candidates: usize,
    pub dispatched: usize,
    pub failed: usize,
}

#[derive(Default)]
pub(crate) struct DispatchFailures {
    pub(crate) authorization: usize,
    pub(crate) route: usize,
    pub(crate) enqueue: usize,
}

impl QueuedWebhookJob {
    /// 注册可恢复派发的数据库租约处理器，接收节点、恢复进程与 Worker 使用同名注册。
    pub fn register_with_database_recovery(
        queue: &QueueManager,
        name: &str,
        store: Arc<DatabaseWebhookStore>,
        handler: Arc<dyn ProcessWebhookJob>,
        lease_seconds: u32,
    ) -> Result<()> {
        Self::register_leased(
            queue,
            recovery_job_name(name)?,
            store,
            handler,
            lease_seconds,
            None,
        )
    }

    /// 延期时与业务状态同事务建立派发意图，可由独立队列后端消费。
    pub fn register_with_database_recovery_and_deferred_processing(
        queue: &QueueManager,
        name: &str,
        store: Arc<DatabaseWebhookStore>,
        handler: Arc<dyn ProcessWebhookJob>,
        lease_seconds: u32,
        policy: DeferredProcessingPolicy,
    ) -> Result<()> {
        Self::register_leased(
            queue,
            recovery_job_name(name)?,
            store,
            handler,
            lease_seconds,
            Some(policy.validate()?),
        )
    }

    pub(super) fn snapshot_recovery_route(&self) -> Result<RecoveryDispatch> {
        let connection = self
            .dispatch
            .connection
            .as_deref()
            .ok_or(Error::InvalidConfig("recover_dispatch.connection"))?;
        let queue = self
            .dispatch
            .queue
            .as_deref()
            .ok_or(Error::InvalidConfig("recover_dispatch.queue"))?;
        let job = self
            .name
            .strip_prefix(super::JOB_PREFIX)
            .ok_or(Error::InvalidRecord)?;
        let route = RecoveryDispatch(QueueRoute {
            connection: connection.into(),
            queue: queue.into(),
            job: job.into(),
            options: self.options.clone(),
            recover_deferred: false,
        });
        let manager = QueueFacade::manager()?;
        route.validate(&manager)?;
        Ok(route)
    }

    /// 扫描后通过原生队列派发。在队列确认前保留意图，超时或进程退出后可以重试。
    pub async fn recover_dispatches(
        store: &DatabaseWebhookStore,
        queue: &QueueManager,
        limit: u32,
        pretend: bool,
    ) -> Result<DispatchRecoveryReport> {
        Self::recover_with_diagnostics(store, queue, limit, pretend)
            .await
            .map(|(report, _)| report)
    }

    pub(crate) async fn recover_with_diagnostics(
        store: &DatabaseWebhookStore,
        queue: &QueueManager,
        limit: u32,
        pretend: bool,
    ) -> Result<(DispatchRecoveryReport, DispatchFailures)> {
        let mut failures = DispatchFailures::default();
        let rows = store.due_dispatch_intents(limit).await?;
        let mut report = DispatchRecoveryReport {
            candidates: rows.len(),
            ..Default::default()
        };
        if pretend {
            return Ok((report, failures));
        }
        store.expire_deferred_dispatches(limit).await?;
        store.prune_settled_dispatches(limit).await?;
        let stop_at = Instant::now() + RECOVERY_BUDGET;
        let mut unavailable = std::collections::HashSet::new();
        for row in rows {
            if Instant::now() >= stop_at {
                break;
            }
            let id = text(&row, "call_id")?;
            let retry_after = match row.get("processing_retry_after") {
                Some(Value::Null) => None,
                Some(Value::Integer(seconds)) if (60..=86_400).contains(seconds) => Some(*seconds),
                _ => return Err(Error::InvalidRecord),
            };
            let Some(metadata) = store.dispatch_metadata(id).await? else {
                continue;
            };
            let route = text(&row, "route").and_then(QueueRoute::decode);
            // 仅在已确认入列的有限次补派前探测。实际派发一旦开始，即使确认丢失也不能退还预算。
            if !matches!(row.get("enqueued_at"), None | Some(Value::Null))
                && let Ok(route) = &route
            {
                let key = (route.connection.clone(), route.queue.clone());
                if unavailable.contains(&key)
                    || !matches!(
                        timeout_at(
                            stop_at.min(Instant::now() + PROBE_TIMEOUT),
                            queue.probe_recovery_queue(&route.connection, &route.queue)
                        )
                        .await,
                        Ok(Ok(()))
                    )
                {
                    unavailable.insert(key);
                    if store
                        .defer_unreachable(id, metadata.replay_generation)
                        .await?
                    {
                        failures.enqueue += 1;
                    }
                    continue;
                }
            }
            if Instant::now() >= stop_at {
                break;
            }
            let Some(token) = store.claim_dispatch(id, metadata.replay_generation).await? else {
                continue;
            };
            let receipt = Receipt {
                id,
                scope: &metadata.scope,
                profile: &metadata.profile,
                revision: &metadata.revision,
                replay_generation: metadata.replay_generation,
            };
            let Ok(Ok(replay_until)) = timeout_at(
                stop_at.min(Instant::now() + ATTEMPT_TIMEOUT),
                crate::replay::authorize_generation(store, id, metadata.replay_generation),
            )
            .await
            else {
                failures.authorization += 1;
                continue;
            };
            let Ok(route) = route else {
                failures.route += 1;
                continue;
            };
            if Instant::now() >= stop_at
                || !matches!(
                    timeout_at(
                        stop_at.min(Instant::now() + ATTEMPT_TIMEOUT),
                        RecoveryDispatch(route).enqueue(queue, receipt, replay_until),
                    )
                    .await,
                    Ok(Ok(()))
                )
            {
                failures.enqueue += 1;
                continue;
            }
            store
                .finish_dispatch(id, &token, retry_after, metadata.tracks_deadline)
                .await?;
            report.dispatched += 1;
        }
        report.failed = failures.authorization + failures.route + failures.enqueue;
        Ok((report, failures))
    }
}

impl RecoveryDispatch {
    pub(crate) fn encode(&self) -> Result<String> {
        self.0.encode()
    }

    fn validate(&self, queue: &QueueManager) -> Result<String> {
        let route = &self.0;
        for (setting, name) in [
            ("recover_dispatch.connection", &route.connection),
            ("recover_dispatch.queue", &route.queue),
        ] {
            if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
                return Err(Error::InvalidConfig(setting));
            }
        }
        if route
            .options
            .timeout
            .is_none_or(|timeout| timeout.is_zero())
        {
            return Err(Error::InvalidConfig("recover_dispatch.timeout"));
        }
        let name = recovery_job_name(&route.job)?;
        if !queue.has_handler(&name) {
            return Err(QueueError::UnknownJob(name).into());
        }
        if !queue.connection_is_direct_worker_queue(&route.connection)? {
            return Err(Error::InvalidConfig("recover_dispatch.connection"));
        }
        Ok(name)
    }

    async fn enqueue(
        self,
        queue: &QueueManager,
        receipt: Receipt<'_>,
        replay_until: Option<SystemTime>,
    ) -> Result<()> {
        let name = self.validate(queue)?;
        receipt.validate()?;
        let mut route = self.0;
        if replay_until.is_some() {
            route.options.retry_until = replay_until;
        }
        let payload = Payload::new(&name, receipt)?.with_options(route.options);
        let options = DispatchOptions {
            connection: Some(route.connection),
            queue: Some(route.queue),
            after_commit: Some(false),
            ..Default::default()
        };
        match queue.dispatch(payload, options, None).await? {
            DispatchResult::Queued(_) => Ok(()),
            _ => Err(Error::DispatchFailed),
        }
    }
}

fn recovery_job_name(name: &str) -> Result<String> {
    crate::factories::validate_reference("process_webhook_job", name)?;
    Ok(format!("{RECOVERY_JOB_PREFIX}{name}"))
}
