use crate::queue::{QueueFuture, QueueResult};

use super::Batch;

/// A named callback compiled into both the application and the queue worker.
/// The optional string contains the terminal job failure for failure callbacks.
pub type BatchCallback = for<'a> fn(&'a Batch, Option<&'a str>) -> QueueFuture<'a, QueueResult<()>>;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum BatchPhase {
    Before,
    Progress,
    Then,
    Catch,
    Finally,
    Failure,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum BatchCallbackAction {
    Finished,
    Callback(BatchPhase, serde_json::Value),
    ChainCatch(crate::queue::ChainCatchEntry),
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct PendingBatchCallbacks {
    #[serde(with = "super::events::BatchSnapshot")]
    pub(crate) batch: Batch,
    pub(crate) failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) failure_timeout: Option<std::time::Duration>,
    pub(crate) actions: std::collections::VecDeque<BatchCallbackAction>,
}

impl BatchPhase {
    pub(crate) const ALL: &[Self] = &[
        Self::Before,
        Self::Progress,
        Self::Then,
        Self::Catch,
        Self::Finally,
        Self::Failure,
    ];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::Progress => "progress",
            Self::Then => "then",
            Self::Catch => "catch",
            Self::Finally => "finally",
            Self::Failure => "failure",
        }
    }

    pub(crate) fn takes_failure(self) -> bool {
        matches!(self, Self::Progress | Self::Catch | Self::Failure)
    }

    pub(crate) fn entries(self, batch: &Batch) -> impl Iterator<Item = &serde_json::Value> {
        batch
            .options
            .get(self.key())
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
    }
}

pub(crate) struct BatchTransition {
    pub(crate) batch: Batch,
    pub(crate) phases: Vec<BatchPhase>,
    pub(crate) started: Option<Batch>,
    pub(crate) canceled: bool,
    pub(crate) continuation: Option<super::BatchContinuation>,
    pub(crate) chain_catches: Vec<crate::queue::ChainCatchEntry>,
    pub(crate) callbacks: Option<PendingBatchCallbacks>,
}
