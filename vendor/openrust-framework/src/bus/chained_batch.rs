use serde_json::{Map, Value};

use crate::queue::{Payload, QueueResult};

use super::PendingBatch;

/// Batch definition carried by a queued step until the worker dispatches it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChainedBatch {
    pub(crate) pending: PendingBatch,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<crate::queue::BatchId>,
}

impl ChainedBatch {
    pub(crate) fn payload(pending: PendingBatch) -> QueueResult<Payload> {
        let mut payload = Payload::new("bus.chained-batch", ())?;
        payload.chained_batch = Some(Box::new(Self { pending, id: None }));
        Ok(payload)
    }

    pub(crate) fn typed_payload(
        id: crate::queue::BatchId,
        pending: PendingBatch,
    ) -> QueueResult<Payload> {
        let mut payload = Self::payload(pending)?;
        payload.set_chained_batch_id(id);
        payload.chained_batch.as_mut().expect("batch payload").id = Some(id);
        Ok(payload)
    }

    pub(crate) fn options(
        &self,
        connection: Option<&str>,
        queue: Option<&str>,
    ) -> Map<String, Value> {
        let mut options = self.pending.options.clone();
        Self::inherit_routing(&mut options, connection, queue);
        options
    }

    pub(crate) fn inherit_routing(
        options: &mut Map<String, Value>,
        connection: Option<&str>,
        queue: Option<&str>,
    ) {
        if let Some(connection) = connection {
            options
                .entry("connection")
                .or_insert_with(|| connection.into());
        }
        if let Some(queue) = queue {
            options.entry("queue").or_insert_with(|| queue.into());
        }
    }
}

/// Serialized continuation stored with the batch callbacks in its options.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct BatchContinuation {
    pub(crate) connection: String,
    pub(crate) queue: String,
    pub(crate) next: Option<Payload>,
    pub(crate) catches: Vec<crate::queue::ChainCatchEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) parent: Option<Box<Payload>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) failure_timeout: Option<std::time::Duration>,
}

impl BatchContinuation {
    pub(crate) const OPTION: &str = "__chain";
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct PendingBatchContinuation {
    pub(crate) continuation: BatchContinuation,
    pub(crate) cancelled: bool,
}
