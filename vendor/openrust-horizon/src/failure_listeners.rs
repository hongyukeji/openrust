use openrust::{
    contracts::events::{Event, Listener},
    events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse},
};

use crate::{JobFailed, JobPayloadMetadata, JobRepository, TagRepository};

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

fn listener_error(source: crate::Error) -> EventError {
    EventError::Listener {
        source: Box::new(source),
    }
}
