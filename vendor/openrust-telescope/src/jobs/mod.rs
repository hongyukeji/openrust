use crate::EntryUpdate;
use openrust::{
    contracts::queue::JobHandler,
    queue::{DispatchOptions, JobContext, Payload, QueueError, QueueFuture, QueueResult},
    support::facades::{Config, Facade},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct ProcessPendingUpdates {
    #[serde(rename = "pendingUpdates")]
    pub pending_updates: Vec<EntryUpdate>,
    pub attempt: u32,
}
impl ProcessPendingUpdates {
    pub const NAME: &str = "openrust_telescope::jobs::ProcessPendingUpdates";
    pub fn new(pending_updates: Vec<EntryUpdate>, attempt: u32) -> Self {
        Self {
            pending_updates,
            attempt,
        }
    }
    pub async fn dispatch(self) -> QueueResult<()> {
        let name = |key| -> QueueResult<Option<String>> {
            Ok(Config::get(key)
                .map_err(QueueError::from)?
                .and_then(|value| value.as_str().map(str::to_owned)))
        };
        let delay = Config::get("telescope.queue.delay")
            .map_err(QueueError::from)?
            .and_then(|value| value.as_u64())
            .filter(|value| *value > 0)
            .map(|value| std::time::Duration::from_secs(value).into());
        // 同步队列会在当前调用栈中再次派发尚未找到的条目。
        Box::pin(openrust::queue::QueueFacade::dispatch(
            Payload::new(Self::NAME, &self)?,
            DispatchOptions {
                connection: name("telescope.queue.connection")?,
                queue: name("telescope.queue.queue")?,
                delay,
                ..Default::default()
            },
            None,
        ))
        .await?;
        Ok(())
    }
}
pub(crate) struct Handler;
impl JobHandler for Handler {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let mut pending: ProcessPendingUpdates = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            pending.attempt = pending
                .attempt
                .checked_add(1)
                .ok_or(QueueError::InvalidPayload)?;
            let telescope =
                crate::facades::Telescope::get_facade_root().map_err(QueueError::from)?;
            let failed = telescope
                .without_recording(telescope.repository.update(&pending.pending_updates))
                .await
                .map_err(|source| QueueError::Execution {
                    source: std::sync::Arc::new(source),
                })?;
            if !failed.is_empty() && pending.attempt < 3 {
                ProcessPendingUpdates::new(failed, pending.attempt)
                    .dispatch()
                    .await?;
            }
            Ok(())
        })
    }
}
