use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::{
    bus::{
        BatchCallbackAction, BatchMemberUpdate, BatchPhase, DatabaseBatchRepository,
        PendingBatchCallbacks, PendingBatchContinuation,
        events::{BatchCanceled, BatchFinished, BatchStarted, emit},
    },
    cache::{
        CacheManager, Repository,
        rate_limiting::counters::{self, Admission, Quota},
    },
    container::Container,
    contracts::{
        container::Container as _,
        database::LostConnectionDetector,
        debug::{Exception, ExceptionHandler},
        events::Event,
        queue::{Job, JobHandler, Queue},
    },
    support::facades::{application_scope, isolated_scope},
};

use super::{
    ChainUpdate, JobContext, JobPopCallback, JobPopper, Payload, QueueError, QueueManager,
    QueueResult, WorkerOptions, WorkerStopReason,
    events::{
        JobAttempted, JobExceptionOccurred, JobFailed, JobInterrupted, JobPopped, JobPopping,
        JobProcessed, JobProcessing, JobReleased, JobReleasedAfterException, JobSnapshot,
        JobTimedOut, Looping, WorkerIdle, WorkerQueuePaused, WorkerQueueResumed, WorkerStarting,
        WorkerStopping, attempt_duration, attempt_exception_message,
    },
    failed::{FailedJob, FailedJobProviderInterface},
    job_popper::{WorkerReservationGuard, poll_reservation},
    worker_attempt_marker::AttemptMarker,
    worker_options::MEBIBYTE,
    worker_signals::WorkerSignalState,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkResult {
    Idle,
    Processed,
    /// 任务显式请求删除，仍按成功推进任务链。
    Deleted,
    /// 已被更新的防抖任务替代。
    Debounced,
    /// 因模型缺失且允许丢弃而跳过。
    MissingModels,
    /// 异常后已按退避策略重新入队。
    Retrying,
    Released,
    TimedOut,
    Failed,
}

#[derive(Default)]
pub(super) struct WorkerCadence {
    pub single_run: bool,
    pub rest: Duration,
    pub stop_when_empty_for: Option<Duration>,
    pub signal_state: Option<watch::Receiver<WorkerSignalState>>,
}

pub(super) enum WorkerStatus<'a> {
    Paused(&'a WorkerQueuePaused),
    Resumed(&'a WorkerQueueResumed),
    Job(&'a dyn Job, Option<JobOutcome<'a>>),
    Stopped(&'a WorkerStopping),
}

pub(super) type RunningHandler = Mutex<Option<Arc<dyn JobHandler>>>;

#[derive(Default)]
struct AttemptStatus {
    marker: Option<AttemptMarker>,
    stop_on_timeout: bool,
    timed_out: bool,
    handled_failure: bool,
    cause: Option<QueueError>,
    duration: Option<f64>,
}

pub(super) struct JobOutcome<'a> {
    pub result: WorkResult,
    pub elapsed: Duration,
    pub cause: Option<&'a QueueError>,
}

/// Processes reserved jobs and coordinates retry and shutdown.
pub struct Worker {
    round_robin: bool,
    app: Arc<Container>,
    failed: Arc<dyn FailedJobProviderInterface>,
    reservation_guard: Option<WorkerReservationGuard>,
}

impl Worker {
    fn cloud_active(&self) -> bool {
        #[cfg(feature = "sqs")]
        {
            crate::foundation::cloud::worker::active(&self.app)
        }
        #[cfg(not(feature = "sqs"))]
        {
            false
        }
    }

    pub fn new(app: Arc<Container>) -> QueueResult<Self> {
        let failed = app.get::<dyn FailedJobProviderInterface>("queue.failer")?;
        Ok(Self {
            app,
            failed,
            reservation_guard: None,
            round_robin: false,
        })
    }

    /// 内建多队列领取成功后，从下一队列开始扫描。自定义领取回调仍自行决定顺序。
    pub fn with_round_robin(mut self, enabled: bool) -> Self {
        self.round_robin = enabled;
        self
    }

    pub(super) fn with_reservation_guard(mut self, guard: Option<WorkerReservationGuard>) -> Self {
        self.reservation_guard = guard;
        self
    }

    /// Sets or removes a custom reservation callback in this worker's application.
    pub fn pop_using(&self, name: &str, callback: Option<JobPopCallback>) -> QueueResult<()> {
        self.app.make::<QueueManager>()?.pop_using(name, callback);
        Ok(())
    }

    pub async fn run_next_job(
        &self,
        connection: &dyn Queue,
        queue: Option<&str>,
        options: &WorkerOptions,
    ) -> QueueResult<WorkResult> {
        let manager = self.app.make::<QueueManager>()?;
        let connection_name = connection.get_connection_name();
        let name = connection_name.as_str();
        let queue_name = queue.unwrap_or_else(|| connection.default_queue());
        manager
            .emit_control_event(JobPopping {
                connection_name: name.into(),
                queue: Some(queue_name.into()),
            })
            .await?;
        let job = if let Some(callback) = manager.pop_callback(&options.name) {
            isolated_scope(self.app.clone(), async {
                callback(JobPopper::new(connection, false, None, None), queue_name).await
            })
            .await?
        } else {
            if manager.polls_interruptions()
                && !self.cloud_active()
                && manager.is_paused(name, queue_name).await?
            {
                manager
                    .emit_control_event(WorkerQueuePaused {
                        connection: name.into(),
                        queue: queue_name.into(),
                    })
                    .await?;
                return Ok(WorkResult::Idle);
            }
            connection.pop(queue).await?
        };
        let Some(mut job) = job else {
            return Ok(WorkResult::Idle);
        };
        if let Some(event) = manager.job_popped_event(name, job.as_ref())?
            && !self.accept_popped(&manager, event).await
        {
            return Ok(WorkResult::Idle);
        }
        self.process(job.as_mut(), options, &mut AttemptStatus::default(), None)
            .await
    }

    pub async fn daemon(
        &self,
        connection: &dyn Queue,
        queues: &[&str],
        options: &WorkerOptions,
        shutdown: &CancellationToken,
    ) -> QueueResult<u64> {
        self.daemon_with_status(
            connection,
            queues,
            options,
            &WorkerCadence::default(),
            shutdown,
            |_| {},
        )
        .await
        .map(|(processed, _)| processed)
    }

    pub(super) async fn daemon_with_status(
        &self,
        connection: &dyn Queue,
        queues: &[&str],
        options: &WorkerOptions,
        cadence: &WorkerCadence,
        shutdown: &CancellationToken,
        mut status: impl FnMut(WorkerStatus<'_>) + Send,
    ) -> QueueResult<(u64, i32)> {
        let manager = self.app.make::<QueueManager>()?;
        let maintenance = if options.force
            || cadence.single_run
            || !self
                .app
                .bound::<dyn crate::contracts::foundation::MaintenanceMode>()
        {
            None
        } else {
            Some(
                self.app
                    .make::<dyn crate::contracts::foundation::MaintenanceMode>()?,
            )
        };
        let control = manager
            .polls_interruptions()
            .then_some(())
            .filter(|_| !self.cloud_active())
            .map(|_| manager.worker_control())
            .transpose()?;
        let initial_restart = if let Some(control) = &control {
            control.restart_generation().await?
        } else {
            None
        };
        let default_queue = [connection.default_queue()];
        let queues = if queues.is_empty() {
            &default_queue[..]
        } else {
            queues
        };
        let connection_name = connection.get_connection_name();
        let name = connection_name.as_str();
        let start = tokio::time::Instant::now();
        let deadline = options.max_time.and_then(|limit| start.checked_add(limit));
        let queue_names = queues.join(",");
        let mut next_queue = 0;
        if !cadence.single_run {
            manager
                .emit_control_event(WorkerStarting {
                    connection_name: name.into(),
                    queue: queue_names.clone(),
                    worker_options: options.clone(),
                })
                .await?;
        }
        let mut processed = 0;
        let mut idle_since = start;
        let mut last_job_processed_at = None;
        let mut paused: Vec<&str> = Vec::new();
        let mut signal_state = cadence.signal_state.clone();
        let mut stop_memory = None;
        let mut stop_after_restart_check = false;
        let reason = loop {
            if shutdown.is_cancelled() {
                break WorkerStopReason::Interrupted;
            }
            if current_signal_state(&signal_state) == WorkerSignalState::Stopping {
                shutdown.cancelled().await;
                break WorkerStopReason::Interrupted;
            }
            if let Some(control) = &control {
                match control.restart_generation().await {
                    Ok(generation) if generation != initial_restart => {
                        break WorkerStopReason::ReceivedRestartSignal;
                    }
                    Ok(_) => {}
                    Err(error) if !cadence.single_run && self.lost_connection(&error)? => {
                        self.report_worker_error(&error).await;
                        if options.stop_on_lost_connection {
                            break WorkerStopReason::LostConnection;
                        }
                        tokio::select! {
                            biased;
                            () = shutdown.cancelled() => break WorkerStopReason::Interrupted,
                            () = wait_until(deadline) => break WorkerStopReason::MaxTimeExceeded,
                            () = tokio::time::sleep(Duration::from_secs(1)) => continue,
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            if stop_after_restart_check {
                break WorkerStopReason::QueueEmpty;
            }
            if options
                .max_time
                .is_some_and(|limit| start.elapsed() >= limit)
            {
                break WorkerStopReason::MaxTimeExceeded;
            }
            if options.max_jobs.is_some_and(|limit| processed >= limit) {
                break WorkerStopReason::MaxJobsExceeded;
            }
            let idle_deadline = cadence
                .stop_when_empty_for
                .and_then(|limit| idle_since.checked_add(limit));
            let signal = current_signal_state(&signal_state);
            let worker_paused = signal != WorkerSignalState::Running
                && !(self.cloud_active() && signal_is_paused(signal));
            let reservation = async {
                if worker_paused {
                    return Ok((false, None));
                }
                if let Some(maintenance) = &maintenance
                    && maintenance.active().await.map_err(super::backend)?
                {
                    return Ok((false, None));
                }
                if !cadence.single_run
                    && !manager
                        .allows_polling(Looping {
                            connection_name: name.into(),
                            queue: queue_names.clone(),
                            worker_options: options.clone(),
                        })
                        .await?
                {
                    return Ok((false, None));
                }
                manager
                    .emit_control_event(JobPopping {
                        connection_name: name.into(),
                        queue: Some(queue_names.clone()),
                    })
                    .await?;
                if let Some(guard) = &self.reservation_guard
                    && !guard().await?
                {
                    return Ok((false, None));
                }
                let popper = JobPopper::new(
                    connection,
                    options.stop_when_empty || queues.len() > 1,
                    idle_deadline,
                    self.reservation_guard.as_ref(),
                );
                if let Some(callback) = manager.pop_callback(&options.name) {
                    let job = isolated_scope(self.app.clone(), async {
                        callback(popper, &queue_names).await
                    })
                    .await?;
                    return Ok((true, job));
                }
                if let Some(control) = &control {
                    let observed = control.paused_queues(name, queues).await?;
                    for queue in observed
                        .iter()
                        .copied()
                        .filter(|queue| !paused.contains(queue))
                    {
                        let event = WorkerQueuePaused {
                            connection: name.into(),
                            queue: queue.into(),
                        };
                        status(WorkerStatus::Paused(&event));
                        manager.emit_control_event(event).await?;
                    }
                    for queue in paused
                        .iter()
                        .copied()
                        .filter(|queue| !observed.contains(queue))
                    {
                        let event = WorkerQueueResumed {
                            connection: name.into(),
                            queue: queue.into(),
                        };
                        status(WorkerStatus::Resumed(&event));
                        manager.emit_control_event(event).await?;
                    }
                    paused = observed;
                }
                for offset in 0..queues.len() {
                    let index = (next_queue + offset) % queues.len();
                    let queue = &queues[index];
                    if shutdown.is_cancelled()
                        || deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline)
                    {
                        break;
                    }
                    if paused.contains(queue) {
                        continue;
                    }
                    if let Some(job) = popper.pop(Some(queue)).await? {
                        if self.round_robin {
                            next_queue = (index + 1) % queues.len();
                        }
                        return Ok((true, Some(job)));
                    }
                }
                Ok((true, None))
            };
            let reservation = match poll_reservation(reservation, shutdown, deadline).await {
                Ok(result) => result,
                Err(reason) => break reason,
            };
            let (polled, job) = match reservation {
                Ok(reservation) => reservation,
                Err(error) if !cadence.single_run && self.lost_connection(&error)? => {
                    self.report_worker_error(&error).await;
                    if options.stop_on_lost_connection {
                        break WorkerStopReason::LostConnection;
                    }
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => break WorkerStopReason::Interrupted,
                        () = wait_until(deadline) => break WorkerStopReason::MaxTimeExceeded,
                        () = tokio::time::sleep(Duration::from_secs(1)) => continue,
                    }
                }
                Err(error) => return Err(error),
            };
            let job = if let Some(job) = job {
                if let Some(event) = manager.job_popped_event(name, job.as_ref())?
                    && !self.accept_popped(&manager, event).await
                {
                    None
                } else {
                    Some(job)
                }
            } else {
                None
            };
            let had_job = job.is_some();
            if let Some(mut job) = job {
                let started = tokio::time::Instant::now();
                status(WorkerStatus::Job(job.as_ref(), None));
                let mut attempt = AttemptStatus {
                    stop_on_timeout: !cadence.single_run && options.kill_on_timeout,
                    ..Default::default()
                };
                let result = Box::pin(self.process(
                    job.as_mut(),
                    options,
                    &mut attempt,
                    signal_state.as_ref(),
                ))
                .await;
                let stopping_for_timeout = attempt.stop_on_timeout && attempt.timed_out;
                let cause = attempt.cause.as_ref();
                let mut disconnected = false;
                match result {
                    Ok(result) => {
                        if !cadence.single_run
                            && !attempt.handled_failure
                            && let Some(error) = cause
                        {
                            disconnected = self.lost_connection(error)?;
                        }
                        status(WorkerStatus::Job(
                            job.as_ref(),
                            Some(JobOutcome {
                                result,
                                elapsed: started.elapsed(),
                                cause,
                            }),
                        ));
                    }
                    Err(error) if stopping_for_timeout => {
                        self.report_worker_error(&error).await;
                    }
                    Err(error) if !cadence.single_run && self.lost_connection(&error)? => {
                        self.report_worker_error(&error).await;
                        disconnected = true;
                    }
                    Err(error) => return Err(error),
                }
                processed += 1;
                idle_since = tokio::time::Instant::now();
                last_job_processed_at = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .map(|elapsed| elapsed.as_secs());
                if stopping_for_timeout {
                    break WorkerStopReason::TimedOut;
                }
                if disconnected && options.stop_on_lost_connection {
                    break WorkerStopReason::LostConnection;
                }
                if !cadence.rest.is_zero() {
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => break WorkerStopReason::Interrupted,
                        () = wait_until(deadline) => break WorkerStopReason::MaxTimeExceeded,
                        () = tokio::time::sleep(cadence.rest) => {},
                    }
                }
            } else if polled && !cadence.single_run {
                manager
                    .emit_control_event(WorkerIdle {
                        connection_name: name.into(),
                        queue: queue_names.clone(),
                        worker_options: options.clone(),
                    })
                    .await?;
            }
            if shutdown.is_cancelled() {
                break WorkerStopReason::Interrupted;
            }
            if current_signal_state(&signal_state) == WorkerSignalState::Stopping {
                shutdown.cancelled().await;
                break WorkerStopReason::Interrupted;
            }
            if !cadence.single_run && options.memory != 0 {
                let used = current_memory().ok_or_else(|| {
                    super::backend(std::io::Error::other(
                        "could not read queue worker memory usage",
                    ))
                })?;
                if used >= options.memory {
                    stop_memory = Some(used);
                    break WorkerStopReason::MaxMemoryExceeded;
                }
            }
            if !had_job {
                if polled && options.stop_when_empty {
                    break WorkerStopReason::QueueEmpty;
                }
                if !options.stop_when_empty
                    && idle_deadline.is_some_and(|limit| tokio::time::Instant::now() >= limit)
                {
                    break WorkerStopReason::QueueEmptyFor;
                }
                let sleep = if !polled && options.sleep.is_zero() {
                    Duration::from_secs(1)
                } else {
                    options.sleep
                };
                tokio::select! {
                    biased;
                    () = shutdown.cancelled() => break WorkerStopReason::Interrupted,
                    () = wait_until(deadline) => break WorkerStopReason::MaxTimeExceeded,
                    () = wait_until(idle_deadline) => {},
                    () = signal_state_changed(&mut signal_state) => continue,
                    () = tokio::time::sleep(sleep) => {},
                }
                if !polled && options.stop_when_empty {
                    stop_after_restart_check = true;
                }
            }
        };
        let exit_code = match reason {
            WorkerStopReason::MaxMemoryExceeded => 12,
            WorkerStopReason::TimedOut => i32::from(options.timed_out_exit_code),
            _ => 0,
        };
        let event = WorkerStopping {
            status: exit_code,
            worker_options: options.clone(),
            reason,
            jobs_processed: processed,
            last_job_processed_at,
            memory_usage: stop_memory.or_else(current_memory).map(memory_mib),
            connection_name: name.into(),
            queue: queue_names,
        };
        status(WorkerStatus::Stopped(&event));
        if !cadence.single_run {
            manager.emit_control_event(event).await?;
        }
        Ok((processed, exit_code))
    }

    async fn accept_popped(&self, manager: &QueueManager, event: JobPopped) -> bool {
        let Err(error) = manager.emit_control_event(event).await else {
            return true;
        };
        self.report_worker_error(&error).await;
        // Keep the reservation intact so the driver retries it after the lease expires.
        tokio::time::sleep(Duration::from_secs(1)).await;
        false
    }

    fn lost_connection(&self, error: &QueueError) -> QueueResult<bool> {
        if self.app.bound::<dyn LostConnectionDetector>() {
            let detector = self.app.make::<dyn LostConnectionDetector>()?;
            return Ok(detector.caused_by_lost_connection(error));
        }
        Ok(crate::database::LostConnectionDetector.caused_by_lost_connection(error))
    }

    pub(super) async fn report_worker_error(&self, error: &QueueError) {
        if let Ok(handler) = self.app.make::<dyn ExceptionHandler>() {
            application_scope(self.app.clone(), async {
                let shared = crate::contracts::debug::SharedException::new(error.clone());
                let _ = handler.report(&Exception::Error(&shared)).await;
            })
            .await;
        }
    }

    async fn emit_job_event<E: Event>(
        &self,
        manager: &QueueManager,
        job: &mut dyn Job,
        name: &str,
        build: impl FnOnce(String, JobSnapshot) -> E,
    ) -> QueueResult<()> {
        if manager.observes_worker_event(name)? {
            let event = build(job.get_connection_name().into(), JobSnapshot::from_job(job));
            manager.emit_control_event(event).await?;
        }
        Ok(())
    }

    async fn observe_job_event<E: Event>(
        &self,
        manager: &QueueManager,
        job: &mut dyn Job,
        name: &str,
        build: impl FnOnce(String, JobSnapshot) -> E,
    ) {
        if let Err(error) = self.emit_job_event(manager, job, name, build).await {
            self.report_worker_error(&error).await;
        }
    }

    async fn process(
        &self,
        job: &mut dyn Job,
        options: &WorkerOptions,
        attempt: &mut AttemptStatus,
        signals: Option<&watch::Receiver<WorkerSignalState>>,
    ) -> QueueResult<WorkResult> {
        use crate::foundation::observability::{self, JobOutcome, Operation, Outcome};
        observability::begin(
            self.app.as_ref(),
            Operation::Job {
                name: job.payload().name(),
                attempt: job.attempts(),
                trace: job.payload().trace_context.as_ref(),
            },
        )
        .run(
            async {
                // 任务可能在当前 Worker 内再次入队，避免观测层内嵌整个尝试过程。
                let result = Box::pin(self.process_attempt(job, options, attempt, signals)).await;
                (result, attempt.timed_out)
            },
            |(result, timed_out)| {
                Outcome::Job(match result {
                    _ if *timed_out => JobOutcome::TimedOut,
                    Ok(WorkResult::Processed) => JobOutcome::Processed,
                    Ok(WorkResult::Deleted) => JobOutcome::Deleted,
                    Ok(WorkResult::Debounced) => JobOutcome::Debounced,
                    Ok(WorkResult::MissingModels) => JobOutcome::MissingModels,
                    Ok(WorkResult::Released) => JobOutcome::Released,
                    Ok(WorkResult::Retrying) => JobOutcome::Retrying,
                    Ok(WorkResult::TimedOut) => JobOutcome::TimedOut,
                    Ok(WorkResult::Idle) => JobOutcome::Idle,
                    Ok(WorkResult::Failed) | Err(_) => JobOutcome::Failed,
                })
            },
        )
        .await
        .0
    }

    async fn process_attempt(
        &self,
        job: &mut dyn Job,
        options: &WorkerOptions,
        attempt: &mut AttemptStatus,
        signals: Option<&watch::Receiver<WorkerSignalState>>,
    ) -> QueueResult<WorkResult> {
        let batch = BatchCompletion::resolve(&self.app, job)?;
        if let Some(batch) = &batch
            && let Some(snapshot) = batch.repository.find(&batch.id).await?
            && snapshot.tracks_members()
            && let Some(member) = batch.repository.member_state(&batch.id, &batch.job).await?
        {
            if let Some(callbacks) = member.callbacks {
                Box::pin(batch.resume_callbacks(&self.app, job.payload(), callbacks, None)).await?;
            }
            if let Some(continuation) = member.continuation {
                Box::pin(batch.resume_continuation(&self.app, continuation, None)).await?;
            }
            if let Some(next) = member.next {
                self.publish_batch_chain(job, batch, next).await?;
                self.release_unique_lock(job.payload()).await;
                return Ok(WorkResult::Processed);
            }
            if member.settled {
                job.delete().await?;
                self.release_unique_lock(job.payload()).await;
                return Ok(WorkResult::Processed);
            }
        }
        if let Some(failed) = self.failed.find(job.uuid()).await?
            && failed.payload.delivery_id == job.payload().delivery_id
        {
            if let Some(batch) = &batch {
                Box::pin(batch.record(
                    &self.app,
                    job.payload(),
                    Some(&failed.exception),
                    None,
                    None,
                    false,
                ))
                .await?;
            }
            job.mark_as_failed();
            job.delete().await?;
            job.observe_worker_failure(&failed.exception).await;
            self.release_unique_lock(job.payload()).await;
            return Ok(WorkResult::Failed);
        }
        if let Some(batch) = &batch
            && batch
                .repository
                .find(&batch.id)
                .await?
                .is_some_and(|batch| batch.tracks_members() && batch.cancelled())
        {
            batch
                .record(&self.app, job.payload(), None, None, None, true)
                .await?;
            job.delete().await?;
            self.release_unique_lock(job.payload()).await;
            return Ok(WorkResult::Deleted);
        }
        let manager = self.app.make::<QueueManager>()?;
        let deferred = crate::concurrency::DeferredCallbacks::default();
        // Pin the attempt before task-local scopes wrap its polling state.
        let result = deferred
            .scope(Box::pin(isolated_scope(
                self.app.clone(),
                self.attempt(job, options, &manager, batch.as_ref(), attempt, signals),
            )))
            .await;
        self.finish_attempt_marker(&mut attempt.marker).await;
        if attempt.stop_on_timeout && attempt.timed_out {
            return result;
        }
        self.observe_job_event(&manager, job, JobAttempted::NAME, |connection_name, job| {
            JobAttempted {
                connection_name,
                job,
                exception: attempt
                    .cause
                    .as_ref()
                    .or(result.as_ref().err())
                    .map(attempt_exception_message),
                duration: attempt.duration,
            }
        })
        .await;
        if !deferred.is_empty() {
            isolated_scope(
                self.app.clone(),
                deferred.invoke_with(
                    matches!(
                        result,
                        Ok(WorkResult::Processed
                            | WorkResult::Deleted
                            | WorkResult::Debounced
                            | WorkResult::MissingModels
                            | WorkResult::Released)
                    ) && attempt.cause.is_none(),
                    |error| async move {
                        if let Ok(handler) = self.app.make::<dyn ExceptionHandler>() {
                            let shared = crate::contracts::debug::SharedException::from_arc(
                                std::sync::Arc::from(error),
                            );
                            let _ = handler.report(&Exception::Error(&shared)).await;
                        }
                    },
                ),
            )
            .await;
        }
        if !attempt.handled_failure
            && let Some(error) = attempt.cause.as_ref()
            // 普通重试只记日志；连接故障仍须上报，是否停机由应用策略决定。
            && (!matches!(result, Ok(WorkResult::Retrying))
                || crate::database::LostConnectionDetector.caused_by_lost_connection(error))
        {
            self.report_worker_error(error).await;
        }
        result
    }

    async fn finish_attempt_marker(&self, marker: &mut Option<AttemptMarker>) {
        if let Some(marker) = marker.take()
            && let Err(error) = marker.finish().await
        {
            self.report_worker_error(&error).await;
        }
    }

    fn exception_cache(&self) -> QueueResult<Arc<Repository>> {
        self.app
            .make::<CacheManager>()?
            .store(None)
            .map_err(super::backend)
    }

    async fn exceeds_max_exceptions(&self, uuid: &str, maximum: u32) -> QueueResult<bool> {
        let repository = self.exception_cache()?;
        let quota = Quota {
            key: counters::key("queue-job-exceptions", "", uuid),
            max: u64::from(maximum.max(1)),
            decay: 86_400,
            charge: true,
        };
        let reached = match counters::admit(repository.as_ref(), std::slice::from_ref(&quota))
            .await
            .map_err(super::backend)?
        {
            Admission::Allowed(buckets) => buckets[0].count >= u64::from(maximum),
            Admission::Denied { .. } => true,
        };
        if reached {
            counters::clear(repository.as_ref(), &quota.key)
                .await
                .map_err(super::backend)?;
        }
        Ok(reached)
    }

    fn retry_now(&self) -> SystemTime {
        crate::time::as_system_time(crate::support::utc_now_for(Some(&self.app)))
    }

    async fn attempt(
        &self,
        job: &mut dyn Job,
        options: &WorkerOptions,
        manager: &QueueManager,
        batch: Option<&BatchCompletion>,
        status: &mut AttemptStatus,
        signals: Option<&watch::Receiver<WorkerSignalState>>,
    ) -> QueueResult<WorkResult> {
        let preflight = self
            .emit_job_event(manager, job, JobProcessing::NAME, |connection_name, job| {
                JobProcessing {
                    connection_name,
                    job,
                }
            })
            .await;
        let tries = job.options().max_tries.unwrap_or(options.tries);
        let already_exhausted =
            preflight.is_ok() && exceeds_attempts(job, tries, false, self.retry_now());
        let crash_exhausted = if preflight.is_ok()
            && !already_exhausted
            && job.options().count_crashes_as_exceptions
            && let Some(maximum) = job.options().max_exceptions
        {
            let uuid = job.uuid().to_owned();
            let (marker, previous) = AttemptMarker::begin(self.exception_cache()?, &uuid).await?;
            status.marker = Some(marker);
            previous && self.exceeds_max_exceptions(&uuid, maximum).await?
        } else {
            false
        };
        let timeout = job.options().timeout.unwrap_or(options.timeout);
        let running = Mutex::new(None);
        let mut context = JobContext {
            running_handler: (signals.is_some() || !timeout.is_zero()).then_some(&running),
            ..JobContext::default()
        };
        let result = match preflight {
            Err(error) => Err(error),
            Ok(()) if already_exhausted || crash_exhausted => Err(QueueError::MaxAttempts),
            Ok(()) => {
                let started = tokio::time::Instant::now();
                let hydrated = job.payload().context.clone();
                let result = if job.options().hard_timeout {
                    if !job.supports_isolated_execution() || job.payload().chained_batch.is_some() {
                        return Err(QueueError::InvalidConfiguration);
                    }
                    match super::isolated_job::execute(&self.app, job, &mut context, timeout).await
                    {
                        Ok(Some(result)) => result,
                        Ok(None) => {
                            status.timed_out = true;
                            Err(QueueError::Timeout)
                        }
                        Err(error) => Err(error),
                    }
                } else {
                    // Keep the scoped execution future out of the worker's attempt frame.
                    application_scope(self.app.clone(), Box::pin(async {
                    use crate::log::context::Context;
                    let context_repository = Context::repository().map_err(super::backend)?;
                    Context::hooks()
                        .map_err(super::backend)?
                        .hydrate(&hydrated, &context_repository);
                    let signal_job = (signals.is_some()
                        && manager.observes_worker_event(JobInterrupted::NAME)?)
                    .then(|| {
                        (
                            job.get_connection_name().to_owned(),
                            JobSnapshot::from_job(job),
                        )
                    });
                    let execution = async {
                        let fire = async {
                            if super::debounce::superseded(job.payload()).await? {
                                return Err(QueueError::Debounced);
                            }
                            if job.payload().chained_batch.is_some() {
                                // Keep the nested batch state out of the worker future's stack frame.
                                Box::pin(manager.execute_chained_batch(
                                    job.payload(),
                                    job.get_connection_name(),
                                    job.get_queue(),
                                ))
                                .await
                            } else {
                                job.fire(&mut context).await
                            }
                        };
                        let Some(mut signals) = signals.cloned() else {
                            return fire.await;
                        };
                        tokio::pin!(fire);
                        tokio::select! {
                            biased;
                            signal = wait_for_interruption(&mut signals) => {
                                if let Some(handler) = active_handler(&running) {
                                    self.notify_job(manager, handler.as_ref(), signal, || {
                                        Ok(signal_job.map(|(connection_name, job)| JobInterrupted {
                                            connection_name, job, signal,
                                        }))
                                    }).await;
                                }
                                fire.await
                            }
                            result = &mut fire => result,
                        }
                    };
                    if timeout.is_zero() {
                        return execution.await;
                    }
                    match tokio::time::timeout(timeout, execution).await {
                        Ok(result) => result,
                        Err(_) => {
                            status.timed_out = true;
                            if let Some(handler) = active_handler(&running) {
                                let signal = timeout_signal();
                                let job = &mut *job;
                                self.notify_job(manager, handler.as_ref(), signal, move || {
                                    Ok(manager.observes_worker_event(JobInterrupted::NAME)?.then(
                                        || JobInterrupted {
                                            connection_name: job.get_connection_name().into(),
                                            job: JobSnapshot::from_job(job),
                                            signal,
                                        },
                                    ))
                                })
                                .await;
                            }
                            Err(QueueError::Timeout)
                        }
                    }
                }))
                .await
                };
                status.duration = Some(attempt_duration(started.elapsed()));
                result
            }
        };

        let result = if result.is_ok()
            && context
                .release_after
                .is_some_and(|delay| retry_expires_within(job, self.retry_now(), delay))
        {
            context.fail_immediately = true;
            Err(QueueError::MaxAttempts)
        } else {
            result
        };
        let result = if let Some(batch) = batch {
            let effect = isolated_scope(self.app.clone(), async {
                if context.cancel_batch {
                    crate::bus::Bus::cancel_batch(&batch.id).await?;
                }
                if result.is_ok()
                    && context.release_after.is_none()
                    && !context.batch_additions.is_empty()
                {
                    let jobs = std::mem::take(&mut context.batch_additions);
                    if manager.append_batch(&batch.id, jobs).await?.is_none() {
                        return Err(QueueError::InvalidPayload);
                    }
                }
                Ok(())
            })
            .await;
            result.and(effect)
        } else {
            result
        };
        let missing_model = result.as_ref().is_err_and(QueueError::is_missing_model);
        let discard = (missing_model && job.payload().delete_when_missing_models)
            || matches!(&result, Err(QueueError::Debounced));
        let mut chain_recorded = false;
        let result = if result.is_ok() && !discard && context.release_after.is_none() {
            let edited_next = context.chain_update.as_ref().map(|edit| edit.next.clone());
            let next = edited_next
                .clone()
                .or_else(|| job.payload().next_chain_job());
            if let Some(batch) = batch
                && job.payload().chained_batch.is_none()
                && batch
                    .repository
                    .find(&batch.id)
                    .await?
                    .is_some_and(|batch| batch.tracks_members())
            {
                // 先持久化成员结算与续链，其他 Worker 才能看到完整成员记录。
                if let Some(next) = next {
                    batch
                        .record_with_publication(
                            &self.app,
                            job.payload(),
                            context.chain_update.as_ref(),
                            next.clone(),
                        )
                        .await?;
                    self.publish_batch_chain(job, batch, next).await?;
                } else {
                    batch
                        .record(&self.app, job.payload(), None, None, None, false)
                        .await?;
                    job.delete().await?;
                }
                chain_recorded = true;
                Ok(())
            } else {
                self.complete(job, edited_next).await
            }
        } else {
            result
        };
        if let Err(error) = result
            && !discard
        {
            if context.settled_failure {
                self.finish_attempt_marker(&mut status.marker).await;
                if let Some(batch) = batch {
                    let message = attempt_exception_message(&error);
                    Box::pin(batch.record(
                        &self.app,
                        job.payload(),
                        Some(&message),
                        None,
                        Some(&error),
                        false,
                    ))
                    .await?;
                }
                job.delete().await?;
                self.release_unique_lock(job.payload()).await;
                status.handled_failure = true;
                status.cause = Some(error);
                return Ok(WorkResult::Failed);
            }
            let timed_out = matches!(error, QueueError::Timeout);
            let stop_for_timeout = status.stop_on_timeout && status.timed_out;
            status.handled_failure = context.fail_immediately || missing_model;
            // 限流等待不计入普通异常次数，超出重试窗口时保留原始限流错误。
            let limited = super::typed_job::rate_limit(&error)
                .map(|limit| Duration::from(limit.retry_after()));
            let exceeded_exceptions = if !status.handled_failure
                && limited.is_none()
                && !already_exhausted
                && !crash_exhausted
                && let Some(maximum) = job.options().max_exceptions
            {
                let uuid = job.uuid().to_owned();
                self.exceeds_max_exceptions(&uuid, maximum).await?
            } else {
                false
            };
            let policy_stops_retries = !status.handled_failure
                && !already_exhausted
                && !crash_exhausted
                && !stop_for_timeout
                && match context.stop_retries {
                    Some(stop) => stop,
                    None => {
                        application_scope(self.app.clone(), async {
                            self.app
                                .make::<dyn ExceptionHandler>()
                                .is_ok_and(|handler| {
                                    handler.should_stop_retries(&Exception::Error(&error))
                                })
                        })
                        .await
                    }
                };
            let configured = &job.options().backoff;
            let retry_now = self.retry_now();
            if let Some(wait) = limited
                && !status.handled_failure
                && !policy_stops_retries
                && !retry_expires_within(job, retry_now, wait)
            {
                self.finish_attempt_marker(&mut status.marker).await;
                job.release(wait).await?;
                self.observe_job_event(manager, job, JobReleased::NAME, |connection_name, job| {
                    JobReleased {
                        connection_name,
                        job,
                    }
                })
                .await;
                return Ok(WorkResult::Released);
            }
            let backoff = if configured.is_empty() {
                &options.backoff
            } else {
                configured
            };
            let index = usize::try_from(job.attempts().saturating_sub(1)).unwrap_or(usize::MAX);
            let delay = backoff
                .get(index)
                .or_else(|| backoff.last())
                .copied()
                .unwrap_or_default();
            let release_delay = context.release_after.unwrap_or(delay);
            let terminal = status.handled_failure
                || limited.is_some()
                || crash_exhausted
                || exceeded_exceptions
                || policy_stops_retries
                || retry_expires_within(job, retry_now, release_delay)
                || (stop_for_timeout || context.release_after.is_none())
                    && (already_exhausted
                        || exceeds_attempts(job, tries, true, retry_now)
                        || timed_out && job.options().fail_on_timeout);
            self.finish_attempt_marker(&mut status.marker).await;
            let error = status.cause.insert(error);
            let failure = if terminal {
                // Keep terminal failure settlement out of the attempt future's stack frame.
                let result =
                    Box::pin(self.fail(manager, job, error, batch, timed_out.then_some(timeout)))
                        .await;
                if matches!(result, Ok(WorkResult::Failed)) && job.has_failed() {
                    let exception = attempt_exception_message(error);
                    self.observe_job_event(
                        manager,
                        job,
                        JobFailed::NAME,
                        |connection_name, job| JobFailed {
                            connection_name,
                            job,
                            exception: exception.clone(),
                        },
                    )
                    .await;
                    job.observe_worker_failure(&exception).await;
                }
                result
            } else {
                Ok(WorkResult::TimedOut)
            };
            if timed_out {
                self.observe_job_event(manager, job, JobTimedOut::NAME, |connection_name, job| {
                    JobTimedOut {
                        connection_name,
                        job,
                        timeout,
                    }
                })
                .await;
            }
            if stop_for_timeout {
                // Leave a retryable reservation untouched for the driver's lease to expire.
                return failure;
            }
            if status.handled_failure {
                return failure;
            }
            let failure = failure?;
            self.observe_job_event(
                manager,
                job,
                JobExceptionOccurred::NAME,
                |connection_name, job| JobExceptionOccurred {
                    connection_name,
                    job,
                    exception: attempt_exception_message(error),
                },
            )
            .await;
            if terminal {
                return Ok(failure);
            }

            job.release(release_delay).await?;
            if context.release_after.is_none() {
                tracing::warn!(
                    job = job.payload().name(),
                    attempt = job.attempts(),
                    retry_in_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                    "任务执行失败，已安排重试：{}",
                    attempt_exception_message(error)
                );
                self.observe_job_event(
                    manager,
                    job,
                    JobReleasedAfterException::NAME,
                    |connection_name, job| JobReleasedAfterException {
                        connection_name,
                        job,
                        backoff: delay,
                        exception: attempt_exception_message(error),
                    },
                )
                .await;
                return Ok(WorkResult::Retrying);
            }
            return Ok(WorkResult::Released);
        }

        self.finish_attempt_marker(&mut status.marker).await;
        let released = if let Some(delay) = context.release_after.filter(|_| !discard) {
            job.release(delay).await?;
            true
        } else {
            let edit = context.chain_update.take();
            if let Some(batch) = batch
                && !chain_recorded
                && (discard
                    || job
                        .payload()
                        .chained_batch
                        .as_ref()
                        .is_none_or(|batch| batch.id.is_none()))
            {
                batch
                    .record(&self.app, job.payload(), None, edit.as_ref(), None, discard)
                    .await?;
            }
            if discard {
                job.delete().await?;
            }
            self.release_unique_lock(job.payload()).await;
            false
        };
        self.observe_job_event(manager, job, JobProcessed::NAME, |connection_name, job| {
            JobProcessed {
                connection_name,
                job,
                duration: status.duration.unwrap_or_default(),
            }
        })
        .await;
        if released {
            self.observe_job_event(manager, job, JobReleased::NAME, |connection_name, job| {
                JobReleased {
                    connection_name,
                    job,
                }
            })
            .await;
            Ok(WorkResult::Released)
        } else if discard {
            Ok(if missing_model {
                WorkResult::MissingModels
            } else {
                WorkResult::Debounced
            })
        } else if context.deleted {
            Ok(WorkResult::Deleted)
        } else {
            Ok(WorkResult::Processed)
        }
    }

    async fn notify_job(
        &self,
        manager: &QueueManager,
        handler: &dyn JobHandler,
        signal: i32,
        event: impl FnOnce() -> QueueResult<Option<JobInterrupted>>,
    ) {
        let Some(handler) = handler.interruptible() else {
            return;
        };
        let result = async {
            handler.interrupted(signal)?;
            if let Some(event) = event()? {
                manager.emit_control_event(event).await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            self.report_worker_error(&error).await;
        }
    }

    async fn complete(&self, job: &mut dyn Job, edited_next: Option<Payload>) -> QueueResult<()> {
        if job.payload().chained_batch.is_none()
            && let Some(next) = edited_next.or_else(|| job.payload().next_chain_job())
        {
            let mut next = next.for_dispatch().into_owned();
            if job.payload().unique_id.is_some() {
                super::unique_job::release(&self.app, job.payload()).await?;
            }
            if next.chain_route.is_none() && next.dispatch_options.is_none() {
                return job.advance_chain(&next).await;
            }
            let manager = self.app.make::<QueueManager>()?;
            let mut options = next.chain_options(job.get_connection_name(), job.get_queue());
            if next
                .chained_batch
                .as_ref()
                .is_some_and(|batch| batch.id.is_some())
            {
                let (connection, queue) = manager.route_chain_step(&options)?;
                isolated_scope(
                    self.app.clone(),
                    Box::pin(manager.execute_chained_batch(&next, &connection, &queue)),
                )
                .await?;
                return job.delete().await;
            }
            let target = manager.connection(options.connection.as_deref())?;
            if target.get_connection_name() == job.get_connection_name() {
                let unique = if next.unique_id.is_some()
                    && let Some(policy) = manager
                        .command_handler(next.name())
                        .and_then(|handler| handler.unique_job(&next))
                {
                    let Some(guard) =
                        super::unique_job::acquire(&self.app, &mut next, policy).await?
                    else {
                        return job.delete().await;
                    };
                    Some(guard)
                } else {
                    None
                };
                let claim = application_scope(
                    self.app.clone(),
                    super::debounce::claim(&mut next, &mut options),
                )
                .await?;
                let result = job
                    .advance_chain_to(&next, options.queue.as_deref(), options.delay)
                    .await;
                if let Some(claim) = claim {
                    application_scope(self.app.clone(), claim.finish(result.is_ok())).await;
                }
                if let Some(guard) = unique {
                    if result.is_ok() {
                        guard.hand_off();
                    } else {
                        guard.release().await.map_err(super::backend)?;
                    }
                }
                return result;
            }
            isolated_scope(self.app.clone(), async {
                use crate::log::context::Context;
                let context = Context::repository().map_err(super::backend)?;
                Context::hooks()
                    .map_err(super::backend)?
                    .hydrate(&next.context, &context);
                if next.debounce_id.is_some() {
                    super::debounce::dispatch(next, options).await
                } else {
                    manager.dispatch(next, options, None).await
                }
            })
            .await?;
            return job.delete().await;
        }
        job.delete().await
    }

    async fn publish_batch_chain(
        &self,
        job: &mut dyn Job,
        batch: &BatchCompletion,
        next: Payload,
    ) -> QueueResult<()> {
        if batch
            .repository
            .find(&batch.id)
            .await?
            .is_some_and(|batch| batch.cancelled())
        {
            let successor = BatchCompletion {
                repository: batch.repository.clone(),
                queue: batch.queue.clone(),
                id: batch.id.clone(),
                job: next.uuid().to_owned(),
            };
            successor
                .record(&self.app, &next, None, None, None, true)
                .await?;
            job.delete().await?;
        } else {
            self.complete(job, Some(next)).await?;
        }
        batch
            .repository
            .finish_chain_publication(&batch.id, &batch.job)
            .await
    }

    async fn fail(
        &self,
        manager: &QueueManager,
        job: &mut dyn Job,
        error: &QueueError,
        batch: Option<&BatchCompletion>,
        failure_timeout: Option<Duration>,
    ) -> QueueResult<WorkResult> {
        // 日志在确认预留前持久化，同时让失败观察者先看到原任务终态。
        job.mark_as_failed();
        let failed = FailedJob::new(job, error);
        self.failed.log(&failed).await?;
        if let Some(batch) = batch {
            let timeout = failure_timeout.map(super::typed_job::timeout_cause);
            Box::pin(batch.record(
                &self.app,
                job.payload(),
                Some(&failed.exception),
                None,
                Some(timeout.as_ref().unwrap_or(error)),
                false,
            ))
            .await?;
        }
        job.settle_worker_failure(error).await?;
        let payload = job.payload();
        self.release_unique_lock(payload).await;
        if !payload.chain_catches().is_empty() {
            isolated_scope(
                self.app.clone(),
                manager.run_chain_callbacks_with_timeout(
                    payload,
                    error,
                    payload.chain_catches(),
                    failure_timeout,
                ),
            )
            .await;
        }
        if error.is_missing_model() {
            return Ok(WorkResult::Failed);
        }
        let mut context = JobContext {
            job_id: Some(job.get_job_id().to_owned()),
            connection: job.get_connection_name().into(),
            queue: job.get_queue().into(),
            attempts: job.attempts(),
            failure_timeout,
            ..JobContext::default()
        };
        let callback = isolated_scope(
            self.app.clone(),
            Box::pin(async {
                use crate::log::context::Context;
                let repository = Context::repository().map_err(super::backend)?;
                Context::hooks()
                    .map_err(super::backend)?
                    .hydrate(&payload.context, &repository);
                manager
                    .run_failed_handler(&mut context, payload, error)
                    .await
            }),
        );
        if let Err(callback_error) = callback.await {
            self.report_worker_error(&callback_error).await;
        }
        Ok(WorkResult::Failed)
    }

    async fn release_unique_lock(&self, payload: &Payload) {
        if let Err(error) = super::unique_job::release(&self.app, payload).await {
            self.report_worker_error(&error).await;
        }
    }
}

pub(super) fn current_memory() -> Option<u64> {
    memory_stats::memory_stats().and_then(|usage| u64::try_from(usage.physical_mem).ok())
}

fn memory_mib(bytes: u64) -> f64 {
    bytes as f64 / MEBIBYTE as f64
}

fn active_handler(running: &RunningHandler) -> Option<Arc<dyn JobHandler>> {
    running
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

async fn wait_for_interruption(signals: &mut watch::Receiver<WorkerSignalState>) -> i32 {
    while signals.changed().await.is_ok() {
        if let WorkerSignalState::Interrupted(signal) = *signals.borrow_and_update() {
            return signal;
        }
    }
    std::future::pending().await
}

fn timeout_signal() -> i32 {
    #[cfg(unix)]
    {
        rustix::process::Signal::ALARM.as_raw()
    }
    #[cfg(not(unix))]
    {
        14
    }
}

fn current_signal_state(state: &Option<watch::Receiver<WorkerSignalState>>) -> WorkerSignalState {
    state
        .as_ref()
        .map_or(WorkerSignalState::Running, |state| *state.borrow())
}

async fn signal_state_changed(state: &mut Option<watch::Receiver<WorkerSignalState>>) {
    if let Some(state) = state
        && state.changed().await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

struct BatchCompletion {
    repository: DatabaseBatchRepository,
    queue: Arc<QueueManager>,
    id: String,
    job: String,
}

#[derive(Default)]
struct BatchJobOutcome<'a> {
    failure: Option<&'a str>,
    cause: Option<&'a QueueError>,
    skipped: bool,
    next: Option<Payload>,
}

impl BatchCompletion {
    fn resolve(app: &Container, job: &dyn Job) -> QueueResult<Option<Self>> {
        let Some(id) = job.payload().batch_id() else {
            return Ok(None);
        };
        let queue = app.make::<QueueManager>()?;
        Ok(Some(Self {
            repository: queue.batch_repository()?,
            queue,
            id: id.to_owned(),
            job: job.uuid().to_owned(),
        }))
    }

    async fn record(
        &self,
        app: &Arc<Container>,
        job: &super::Payload,
        failure: Option<&str>,
        edit: Option<&ChainUpdate>,
        cause: Option<&QueueError>,
        skipped: bool,
    ) -> QueueResult<()> {
        self.record_inner(
            app,
            job,
            edit,
            BatchJobOutcome {
                failure,
                cause,
                skipped,
                next: None,
            },
        )
        .await
    }

    async fn record_with_publication(
        &self,
        app: &Arc<Container>,
        job: &Payload,
        edit: Option<&ChainUpdate>,
        next: Payload,
    ) -> QueueResult<()> {
        self.record_inner(
            app,
            job,
            edit,
            BatchJobOutcome {
                next: Some(next),
                ..Default::default()
            },
        )
        .await
    }

    async fn record_inner(
        &self,
        app: &Arc<Container>,
        job: &Payload,
        edit: Option<&ChainUpdate>,
        outcome: BatchJobOutcome<'_>,
    ) -> QueueResult<()> {
        let BatchJobOutcome {
            failure,
            cause,
            skipped,
            next,
        } = outcome;
        let rest: Vec<String> = job
            .chain
            .iter()
            .flat_map(|chain| &chain.remaining)
            .map(|job| job.uuid().to_owned())
            .collect();
        let joined = edit.map_or_else(Vec::new, |edit| {
            std::iter::once(&edit.next)
                .chain(edit.next.chain.iter().flat_map(|chain| &chain.remaining))
                .filter(|job| !rest.iter().any(|id| id == job.uuid()))
                .map(|job| job.uuid().to_owned())
                .collect()
        });
        let typed_failure = cause.map(super::typed_job::job_error);
        let Some(transition) = self
            .repository
            .record(
                &self.id,
                BatchMemberUpdate {
                    job: self.job.clone(),
                    succeeded: failure.is_none(),
                    skipped,
                    added: edit.map_or(0, |edit| edit.added),
                    rest,
                    joined,
                    failure_timeout: typed_failure
                        .as_ref()
                        .and_then(|error| error.downcast_ref::<super::JobTimedOut>())
                        .map(|timeout| timeout.after().into()),
                    failure: typed_failure
                        .as_ref()
                        .map(ToString::to_string)
                        .or_else(|| failure.map(str::to_owned)),
                    next,
                },
            )
            .await?
        else {
            return Ok(());
        };
        isolated_scope(app.clone(), async {
            if let Some(batch) = transition.started {
                emit(BatchStarted { batch }).await;
            }
            if transition.canceled {
                emit(BatchCanceled {
                    batch: transition.batch.clone(),
                    exception: failure.map(str::to_owned),
                })
                .await;
            }
            if let Some(callbacks) = transition.callbacks {
                Box::pin(self.resume_callbacks(app, job, callbacks, cause)).await?;
            } else if !transition.batch.tracks_members() {
                for phase in transition.phases {
                    if matches!(phase, BatchPhase::Then) {
                        emit(BatchFinished {
                            batch: transition.batch.clone(),
                        })
                        .await;
                    }
                    self.queue
                        .run_batch_callbacks(&transition.batch, &[phase], failure, cause)
                        .await;
                    if matches!(phase, BatchPhase::Catch)
                        && let Some(failure) = failure
                        && !transition.chain_catches.is_empty()
                    {
                        let fallback = QueueError::ChainedBatchFailed(failure.to_owned());
                        let error = cause.unwrap_or(&fallback);
                        self.queue
                            .run_chain_callbacks(job, error, &transition.chain_catches)
                            .await;
                    }
                }
            }
            if let Some(continuation) = transition.continuation {
                if transition.batch.tracks_members() {
                    Box::pin(self.resume_continuation(
                        app,
                        PendingBatchContinuation {
                            continuation,
                            cancelled: transition.batch.cancelled(),
                        },
                        cause,
                    ))
                    .await?;
                } else {
                    let _ = Box::pin(self.queue.dispatch_batch_continuation(
                        continuation,
                        transition.batch.cancelled(),
                        cause,
                    ))
                    .await;
                }
            }
            Ok(())
        })
        .await
    }

    async fn resume_callbacks(
        &self,
        app: &Arc<Container>,
        job: &Payload,
        mut callbacks: PendingBatchCallbacks,
        cause: Option<&QueueError>,
    ) -> QueueResult<()> {
        let timeout = callbacks
            .failure_timeout
            .map(super::typed_job::timeout_cause);
        let cause = timeout.as_ref().or(cause);
        isolated_scope(app.clone(), async {
            while let Some(action) = callbacks.actions.pop_front() {
                match action {
                    BatchCallbackAction::Finished => {
                        emit(BatchFinished {
                            batch: callbacks.batch.clone(),
                        })
                        .await
                    }
                    BatchCallbackAction::Callback(phase, entry) => {
                        self.queue
                            .run_batch_callback(
                                &callbacks.batch,
                                phase,
                                &entry,
                                callbacks.failure.as_deref(),
                                cause,
                            )
                            .await
                    }
                    BatchCallbackAction::ChainCatch(entry) => {
                        if let Some(failure) = callbacks.failure.as_deref() {
                            let fallback = QueueError::ChainedBatchFailed(failure.to_owned());
                            self.queue
                                .run_chain_callbacks(job, cause.unwrap_or(&fallback), &[entry])
                                .await;
                        }
                    }
                }
                self.repository
                    .save_batch_callbacks(&self.id, &self.job, &callbacks)
                    .await?;
            }
            Ok(())
        })
        .await
    }

    async fn resume_continuation(
        &self,
        app: &Arc<Container>,
        pending: PendingBatchContinuation,
        cause: Option<&QueueError>,
    ) -> QueueResult<()> {
        isolated_scope(
            app.clone(),
            Box::pin(self.queue.dispatch_batch_continuation(
                pending.continuation,
                pending.cancelled,
                cause,
            )),
        )
        .await?;
        self.repository
            .finish_batch_continuation(&self.id, &self.job)
            .await
    }
}

pub(super) async fn record_nested_batch(
    app: &Arc<Container>,
    parent: &Payload,
    cancelled: bool,
    cause: Option<&QueueError>,
) -> QueueResult<()> {
    let queue = app.make::<QueueManager>()?;
    let id = parent
        .batch_id()
        .ok_or(QueueError::InvalidPayload)?
        .to_owned();
    let completion = BatchCompletion {
        repository: queue.batch_repository()?,
        queue,
        id,
        job: parent.uuid().to_owned(),
    };
    let fallback = QueueError::ChainedBatchFailed("子批次已取消".into());
    let error = cancelled.then(|| cause.unwrap_or(&fallback));
    let failure = error.map(attempt_exception_message);
    completion
        .record(app, parent, failure.as_deref(), None, error, false)
        .await?;
    if let Some(member) = completion
        .repository
        .member_state(&completion.id, &completion.job)
        .await?
    {
        if let Some(callbacks) = member.callbacks {
            Box::pin(completion.resume_callbacks(app, parent, callbacks, error)).await?;
        }
        if let Some(continuation) = member.continuation {
            Box::pin(completion.resume_continuation(app, continuation, error)).await?;
        }
    }
    Ok(())
}

fn retry_expires_within(job: &dyn Job, now: SystemTime, delay: Duration) -> bool {
    // 绝对期限以驱动提供的任务选项为准。比较剩余时间，避免极长退避导致时刻溢出。
    job.options()
        .retry_until
        .is_some_and(|deadline| delay >= deadline.duration_since(now).unwrap_or_default())
        || job.payload().retry_window_expires_within(now, delay)
}

fn exceeds_attempts(job: &dyn Job, tries: u32, including_current: bool, now: SystemTime) -> bool {
    if job.options().retry_for.is_some() || job.options().retry_until.is_some() {
        return retry_expires_within(job, now, Duration::ZERO);
    }
    tries != 0 && (job.attempts() > tries || including_current && job.attempts() == tries)
}

async fn wait_until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

fn signal_is_paused(signal: WorkerSignalState) -> bool {
    #[cfg(unix)]
    {
        signal == WorkerSignalState::Paused
    }
    #[cfg(not(unix))]
    {
        let _ = signal;
        false
    }
}
