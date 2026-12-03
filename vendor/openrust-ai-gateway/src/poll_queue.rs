use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::queue::JobHandler,
    database::{DatabaseError, DatabaseResult},
    queue::{
        DispatchOptions, DispatchResult, JobContext, JobOptions, Payload, QueueError, QueueFuture,
        QueueManager, QueueResult, UniqueJob,
    },
    support::{Str, facades::Queue},
};
use serde::{Deserialize, Serialize};

use crate::{
    gateway::Gateway,
    managed_keys::{integer, now, text},
    protocol::{ark_videos, response_state, xai_videos},
    storage::StorageFeature,
    usage::{UsageStore, ark_video_tasks, background_responses, xai_video_tasks},
};

const JOB: &str = "ai-gateway:poll-resource";
const QUEUE: &str = "ai-gateway-polls";

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Resource {
    Responses,
    ArkVideo,
    XaiVideo,
}

impl Resource {
    pub(crate) const ALL: &[Self] = &[Self::Responses, Self::ArkVideo, Self::XaiVideo];

    fn feature(self) -> StorageFeature {
        match self {
            Self::Responses => StorageFeature::Usage,
            Self::ArkVideo => StorageFeature::ArkVideos,
            Self::XaiVideo => StorageFeature::XaiVideos,
        }
    }

    fn outcome(self) -> &'static str {
        match self {
            Self::Responses => background_responses::PENDING,
            Self::ArkVideo => ark_video_tasks::PENDING,
            Self::XaiVideo => xai_video_tasks::PENDING,
        }
    }

    async fn due(self, store: &UsageStore, limit: u64) -> DatabaseResult<Vec<Poll>> {
        if matches!(self, Self::ArkVideo) {
            return Ok(store
                .due_ark_videos(limit)
                .await?
                .into_iter()
                .map(|(attempt, _, due)| Poll {
                    resource: self,
                    attempt,
                    due,
                })
                .collect());
        }
        store
            .deferred_due(self.outcome(), now(), limit)
            .await?
            .iter()
            .map(|row| {
                Ok(Poll {
                    resource: self,
                    attempt: text(row, "id")?,
                    due: integer(row, "background_poll_at")?.ok_or(DatabaseError::InvalidScalar)?,
                })
            })
            .collect()
    }
}

#[derive(Deserialize, Serialize)]
struct Poll {
    resource: Resource,
    attempt: String,
    due: i64,
}

pub(crate) fn worker_connection(
    selected: Option<&str>,
) -> QueueResult<(Arc<QueueManager>, String)> {
    let queue = Queue::manager()?;
    let name = queue.connection(selected)?.get_connection_name();
    if !queue.connection_is_direct_worker_queue(&name)? {
        return Err(QueueError::InvalidConfiguration);
    }
    Ok((queue, name))
}

pub(crate) fn register(queue: &QueueManager, gateway: Arc<Gateway>) -> QueueResult<()> {
    queue.register(JOB, Arc::new(PollJob(gateway)))
}

pub(crate) async fn dispatch(
    gateway: &Gateway,
    limit: u64,
    resources: &[Resource],
) -> QueueResult<u64> {
    let (queue, connection) = worker_connection(gateway.queue_connection.as_deref())?;
    let mut dispatched = 0;
    for &resource in resources {
        let Some(store) = gateway.store_for(resource.feature()) else {
            continue;
        };
        for poll in resource
            .due(store, limit)
            .await
            .map_err(QueueError::execution)?
        {
            let payload = Payload::new(JOB, &poll)?.with_options(JobOptions {
                timeout: Some(Duration::from_secs(30)),
                ..JobOptions::default()
            });
            let result = queue
                .dispatch(
                    payload,
                    DispatchOptions {
                        connection: Some(connection.clone()),
                        queue: Some(QUEUE.into()),
                        ..DispatchOptions::default()
                    },
                    None,
                )
                .await?;
            dispatched += u64::from(matches!(result, DispatchResult::Queued(_)));
        }
    }
    Ok(dispatched)
}

struct PollJob(Arc<Gateway>);

impl JobHandler for PollJob {
    fn unique_job(&self, payload: &Payload) -> Option<UniqueJob> {
        let poll = Poll::deserialize(payload.data()).ok()?;
        Some(UniqueJob {
            id: format!("{}:{}:{}", poll.resource.outcome(), poll.attempt, poll.due),
            for_seconds: Some(60),
            ..UniqueJob::default()
        })
    }

    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let poll = Poll::deserialize(payload.data()).map_err(|_| QueueError::InvalidPayload)?;
            if !Str::is_ulid(&poll.attempt) || poll.due > now() {
                return Err(QueueError::InvalidPayload);
            }
            Box::pin(run(&self.0, poll))
                .await
                .map_err(QueueError::execution)
        })
    }
}

async fn run(gateway: &Gateway, poll: Poll) -> DatabaseResult<()> {
    let Some(store) = gateway.store_for(poll.resource.feature()) else {
        return Ok(());
    };
    let outcome = poll.resource.outcome();
    let Some(row) = store
        .deferred_poll(outcome, &poll.attempt, poll.due)
        .await?
    else {
        return Ok(());
    };
    // 缓存锁降低重复消息。用量账本的条件更新决定是否发起本次上游查询。
    if !store
        .claim_deferred(outcome, &poll.attempt, poll.due, now().saturating_add(60))
        .await?
    {
        return Ok(());
    }
    match poll.resource {
        Resource::Responses => {
            response_state::poll_background(gateway, store, &poll.attempt, &row).await?;
        }
        Resource::ArkVideo => {
            ark_videos::poll(gateway, store, &text(&row, "resource_id")?).await?;
        }
        Resource::XaiVideo => {
            xai_videos::poll(gateway, store, &text(&row, "resource_id")?).await?;
        }
    }
    Ok(())
}
