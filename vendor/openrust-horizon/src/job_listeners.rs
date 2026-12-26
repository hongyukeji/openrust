use std::sync::{Arc, Weak};

use openrust::{
    contracts::{
        container::BindingResolutionError,
        events::{Dispatcher, Event, Listener},
    },
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    queue::events::RedisJobFailed,
};

use crate::{
    ForgetJobTimer, JobDeleted, JobFailed, JobPayloadMetadata, JobPending, JobPushed, JobReleased,
    JobRepository, JobReserved, JobsMigrated, MetricsRepository, Stopwatch, TagRepository,
    stopwatch::round_milliseconds,
};

/// 在 Redis 接受投递前保存待处理详情。
pub struct StoreJob(JobRepository);

impl StoreJob {
    pub const fn new(jobs: JobRepository) -> Self {
        Self(jobs)
    }

    pub(crate) async fn record(
        &self,
        event: &JobPending,
        (tags, silenced): (Vec<String>, bool),
    ) -> crate::Result<()> {
        self.0
            .queueing(
                &event.id,
                &event.connection_name,
                &event.queue,
                &event.payload,
                &tags,
                silenced,
            )
            .await
    }
}

impl Listener for StoreJob {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobPending>() {
                let metadata = JobPayloadMetadata::recorded_tags_and_silence(&event.payload)
                    .map_err(listener_error)?;
                self.record(event, metadata).await.map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 在 Redis 确认投递后记录监控标签和任务保留期限。
pub struct StoreMonitoredTags(TagRepository);

impl StoreMonitoredTags {
    pub const fn new(tags: TagRepository) -> Self {
        Self(tags)
    }

    pub(crate) async fn record(&self, event: &JobPushed, tags: &[String]) -> crate::Result<()> {
        self.0.monitor_pushed(&event.id, tags).await
    }
}

impl Listener for StoreMonitoredTags {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobPushed>() {
                let (tags, _) = JobPayloadMetadata::recorded_tags_and_silence(&event.payload)
                    .map_err(listener_error)?;
                self.record(event, &tags).await.map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 将 Redis 已保留的投递写入任务仓储。
pub struct MarkJobAsReserved(JobRepository);

impl MarkJobAsReserved {
    pub const fn new(jobs: JobRepository) -> Self {
        Self(jobs)
    }

    pub(crate) async fn record(
        &self,
        event: &JobReserved,
        (tags, silenced): (Vec<String>, bool),
    ) -> crate::Result<bool> {
        self.0.record_reservation(event, &tags, silenced).await
    }
}

impl Listener for MarkJobAsReserved {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobReserved>() {
                let metadata = JobPayloadMetadata::recorded_tags_and_silence(&event.job.payload)
                    .map_err(listener_error)?;
                self.record(event, metadata).await.map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 将 Redis 已迁回就绪队列的投递标记为待处理。
pub struct MarkJobsAsMigrated(JobRepository);

impl MarkJobsAsMigrated {
    pub const fn new(jobs: JobRepository) -> Self {
        Self(jobs)
    }

    pub(crate) async fn record(&self, event: &JobsMigrated) -> crate::Result<()> {
        self.0
            .migrate_snapshots(&event.connection_name, &event.queue, &event.payloads)
            .await
    }
}

impl Listener for MarkJobsAsMigrated {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobsMigrated>() {
                self.record(event).await.map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 保存已释放投递及其重新入队的延迟。
pub struct MarkJobAsReleased(JobRepository);

impl MarkJobAsReleased {
    pub const fn new(jobs: JobRepository) -> Self {
        Self(jobs)
    }

    pub(crate) async fn record(
        &self,
        event: &JobReleased,
        (tags, silenced): (Vec<String>, bool),
    ) -> EventResult<()> {
        let delay_ms =
            u64::try_from(event.delay.as_millis()).map_err(|_| EventError::InvalidPayload)?;
        self.0
            .record_release(event, (&tags, silenced), delay_ms)
            .await
            .map_err(listener_error)
    }
}

impl Listener for MarkJobAsReleased {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobReleased>() {
                let metadata = JobPayloadMetadata::recorded_tags_and_silence(&event.job.payload)
                    .map_err(listener_error)?;
                self.record(event, metadata).await?;
            }
            Ok(None)
        })
    }
}

/// 记录成功投递的完成状态，保留受监控的任务详情。
pub struct MarkJobAsComplete {
    jobs: JobRepository,
    tags: TagRepository,
}

impl MarkJobAsComplete {
    pub const fn new(jobs: JobRepository, tags: TagRepository) -> Self {
        Self { jobs, tags }
    }

    pub(crate) async fn record(
        &self,
        event: &JobDeleted,
        (tags, silenced): (Vec<String>, bool),
        duration: f64,
        count_metrics: bool,
    ) -> crate::Result<()> {
        let monitored = self.tags.monitored(&tags).await?;
        self.jobs
            .record_completion(event, (&tags, silenced), monitored, duration, count_metrics)
            .await
    }
}

impl Listener for MarkJobAsComplete {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobDeleted>()
                && !event.failed
            {
                let metadata = JobPayloadMetadata::recorded_tags_and_silence(&event.job.payload)
                    .map_err(listener_error)?;
                self.record(event, metadata, round_milliseconds(event.duration), false)
                    .await
                    .map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 记录成功投递的队列和任务指标，然后结束相应尝试的计时。
pub struct UpdateJobMetrics {
    metrics: MetricsRepository,
    watch: Arc<Stopwatch>,
}

impl UpdateJobMetrics {
    pub const fn new(metrics: MetricsRepository, watch: Arc<Stopwatch>) -> Self {
        Self { metrics, watch }
    }

    pub(crate) fn duration(watch: &Stopwatch, event: &JobDeleted) -> f64 {
        watch
            .check_attempt(&event.job.id, event.job.attempts)
            .unwrap_or_else(|| round_milliseconds(event.duration))
    }
}

impl Listener for UpdateJobMetrics {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobDeleted>()
                && !event.failed
            {
                let duration = Self::duration(&self.watch, event);
                self.metrics
                    .record_completion(event, duration)
                    .await
                    .map_err(listener_error)?;
                ForgetJobTimer::record(&self.watch, &event.job);
            }
            Ok(None)
        })
    }
}

/// 将 Redis 已确认的失败转发为 Horizon 失败事件。
pub struct MarshalFailedEvent(Weak<dyn Dispatcher>);

impl MarshalFailedEvent {
    /// 目标分发器由调用方持有，监听器只保留其弱引用。
    pub fn new(dispatcher: Arc<dyn Dispatcher>) -> Self {
        Self(Arc::downgrade(&dispatcher))
    }
}

impl Listener for MarshalFailedEvent {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<RedisJobFailed>() {
                let dispatcher = self.0.upgrade().ok_or(EventError::Unavailable(
                    BindingResolutionError::FacadeNotSet,
                ))?;
                dispatcher
                    .dispatch(
                        Arc::new(JobFailed {
                            connection_name: event.connection_name.clone(),
                            job: event.job.clone(),
                            exception: event.exception.clone(),
                        }),
                        context,
                    )
                    .await?;
            }
            Ok(None)
        })
    }
}

/// 将已确认失败的投递写入任务仓储。
pub struct MarkJobAsFailed(JobRepository);

impl MarkJobAsFailed {
    pub const fn new(jobs: JobRepository) -> Self {
        Self(jobs)
    }
}

impl Listener for MarkJobAsFailed {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobFailed>() {
                let (tags, silenced) =
                    JobPayloadMetadata::recorded_tags_and_silence(&event.job.payload)
                        .map_err(listener_error)?;
                self.0
                    .record_failed_state(event, &tags, silenced)
                    .await
                    .map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

/// 按失败记录的保留时间为任务建立失败标签索引。
pub struct StoreTagsForFailedJob(TagRepository);

impl StoreTagsForFailedJob {
    pub const fn new(tags: TagRepository) -> Self {
        Self(tags)
    }
}

impl Listener for StoreTagsForFailedJob {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobFailed>() {
                let (tags, _) = JobPayloadMetadata::recorded_tags_and_silence(&event.job.payload)
                    .map_err(listener_error)?;
                self.0
                    .record_failed_tags(&event.job.id, &tags)
                    .await
                    .map_err(listener_error)?;
            }
            Ok(None)
        })
    }
}

pub(crate) fn listener_error(source: crate::Error) -> EventError {
    EventError::Listener {
        source: Box::new(source),
    }
}
