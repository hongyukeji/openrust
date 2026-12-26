use openrust::{
    contracts::events::{Event, Listener},
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
};

use crate::{
    JobFailed, JobPayloadMetadata, JobPending, JobPushed, JobRepository, JobReserved, JobsMigrated,
    TagRepository,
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
