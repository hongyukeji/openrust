use super::{HintOutcome, ProcessWebhookHint, storage::HintStore, valid_identifier, wire::Receipt};
use crate::{Error, jobs::queue_error};
use openrust::{
    contracts::queue::JobHandler,
    queue::{JobContext, Payload, QueueError, QueueFuture, QueueResult},
};
use serde::Deserialize;
use std::sync::Arc;

pub(super) struct HintJob {
    store: HintStore,
    handler: Arc<dyn ProcessWebhookHint>,
}

impl HintJob {
    fn claim_key(context: &JobContext<'_>) -> QueueResult<String> {
        let id = context.job_id().ok_or(QueueError::InvalidConfiguration)?;
        // 队列名和记录 ID 均可能包含分隔符，按结构编码以保留字段边界。
        let identity = serde_json::to_string(&(
            context.connection(),
            context.queue(),
            id,
            context.attempts(),
        ))
        .map_err(|_| QueueError::InvalidConfiguration)?;
        Ok(crate::storage::scope_key(&identity))
    }

    fn receipt(payload: &Payload) -> QueueResult<Receipt<'_>> {
        let receipt =
            Receipt::deserialize(payload.data()).map_err(|_| QueueError::InvalidPayload)?;
        if receipt.id.len() != 36 || !valid_identifier(receipt.revision) {
            return Err(QueueError::InvalidPayload);
        }
        Ok(receipt)
    }

    pub(super) fn new(store: HintStore, handler: Arc<dyn ProcessWebhookHint>) -> Self {
        Self { store, handler }
    }
}

impl JobHandler for HintJob {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let receipt = Self::receipt(payload)?;
            let claim = Self::claim_key(context)?;
            let Some(hint) = self
                .store
                .claim(receipt.id, receipt.revision, &claim)
                .await
                .map_err(queue_error)?
            else {
                return Ok(());
            };
            let registration = self.handler.is_registered(&hint).await;
            if !self
                .store
                .can_process(&hint, &claim)
                .await
                .map_err(queue_error)?
            {
                return Ok(());
            }
            let result = match registration {
                Ok(true) => self.handler.handle_registered(&hint).await,
                Ok(false) => Ok(HintOutcome::Ignored),
                Err(error) => Err(error),
            };
            let status = match result {
                Ok(HintOutcome::Completed) => "completed",
                Ok(HintOutcome::Ignored) => "ignored",
                Err(_) => "failed",
            };
            let settled = self
                .store
                .finish(&hint, &claim, status)
                .await
                .map_err(queue_error)?;
            if settled && status == "failed" {
                return Err(queue_error(Error::HintProcessingFailed));
            }
            Ok(())
        })
    }

    fn failed<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        _: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let receipt = Self::receipt(payload)?;
            let claim = Self::claim_key(context)?;
            self.store
                .fail_unfinished(receipt.id, receipt.revision, &claim)
                .await
                .map_err(queue_error)
        })
    }
}
