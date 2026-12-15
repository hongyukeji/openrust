use std::{future::Future, marker::PhantomData, sync::Arc};

use serde::de::DeserializeOwned;

use crate::{
    contracts::{
        events::{Event, Listener},
        queue::JobHandler,
    },
    queue::{JobContext, Payload, QueueError, QueueFuture, QueueResult},
};

use super::{EventContext, EventError, EventResult};

/// 事件入队与工作进程恢复载荷的契约。
pub trait QueueableEvent: Event + Sized {
    /// 监听器未指定提交时机时采用的设置。
    const AFTER_COMMIT: Option<bool> = None;

    fn encode_queued(&self) -> EventResult<serde_json::Value>;

    fn restore_queued(payload: serde_json::Value)
    -> impl Future<Output = QueueResult<Self>> + Send;
}

impl<E: Event + serde::Serialize + DeserializeOwned> QueueableEvent for E {
    fn encode_queued(&self) -> EventResult<serde_json::Value> {
        serde_json::to_value(self).map_err(|_| EventError::InvalidPayload)
    }

    async fn restore_queued(payload: serde_json::Value) -> QueueResult<Self> {
        serde_json::from_value(payload).map_err(|_| QueueError::InvalidPayload)
    }
}

/// Invokes a registered event listener through the queue worker.
pub struct CallQueuedListener<E> {
    listener: Arc<dyn Listener>,
    event: PhantomData<fn() -> E>,
}

impl<E> CallQueuedListener<E> {
    pub fn new(listener: Arc<dyn Listener>) -> Self {
        Self {
            listener,
            event: PhantomData,
        }
    }
}

impl<E: QueueableEvent> JobHandler for CallQueuedListener<E> {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let event = E::restore_queued(payload.data().clone())
                .await
                .inspect_err(|error| {
                    if matches!(error, QueueError::InvalidPayload) {
                        context.fail_without_retry();
                    }
                })?;
            self.listener
                .handle(&event, &mut EventContext::new())
                .await
                .map_err(|source| QueueError::Execution {
                    source: std::sync::Arc::new(source),
                })?;
            Ok(())
        })
    }
}
