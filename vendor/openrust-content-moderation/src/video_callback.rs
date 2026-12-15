use openrust_webhook_client::{Error, Result, jobs::WebhookProcessingOutcome, models::WebhookCall};

use crate::{
    ModerationError, ModerationResult, ModerationStore, ReviewState, TaskId,
    credentials::valid_identifier, storage::ProviderTask,
};

pub(crate) struct CallbackConfirmation {
    store: ModerationStore,
    driver: &'static str,
    account: String,
    route_profile: String,
    route_revision: String,
    webhook_scope: String,
}

impl CallbackConfirmation {
    pub(crate) fn new(
        store: ModerationStore,
        driver: &'static str,
        account: &str,
        webhook_scope: &str,
        route_profile: &str,
        route_revision: &str,
    ) -> ModerationResult<Self> {
        if ![account, route_profile, route_revision]
            .into_iter()
            .all(valid_identifier)
            || webhook_scope.is_empty()
            || webhook_scope.len() > 128
            || webhook_scope.chars().any(char::is_control)
        {
            return Err(ModerationError::InvalidConfiguration(
                "moderation callback scope",
            ));
        }
        Ok(Self {
            store,
            driver,
            account: account.to_owned(),
            route_profile: route_profile.to_owned(),
            route_revision: route_revision.to_owned(),
            webhook_scope: webhook_scope.to_owned(),
        })
    }

    pub(crate) fn accepts(&self, call: &WebhookCall) -> bool {
        call.scope() == self.webhook_scope
            && call.name() == self.route_profile
            && call.revision() == self.route_revision
    }

    pub(crate) fn deferred_key(&self, task: &str) -> [u8; 32] {
        self.store.callback_key(self.driver, &self.account, task)
    }

    pub(crate) async fn confirm(
        &self,
        receipt: &str,
        task: TaskId,
    ) -> Result<WebhookProcessingOutcome> {
        use WebhookProcessingOutcome::{Completed, Deferred, PermanentFailure};
        let mut review = match self
            .store
            .find_provider_task(self.driver, &self.account, &task)
            .await
            .map_err(storage_error)?
        {
            ProviderTask::Retired => return Ok(Completed),
            ProviderTask::Missing => return Ok(Deferred { delay_seconds: 10 }),
            ProviderTask::Ambiguous => return Ok(PermanentFailure),
            ProviderTask::Found(review) => review,
        };
        let mut retried = false;
        loop {
            if matches!(
                review.state(),
                ReviewState::Cancelled | ReviewState::Expired
            ) {
                self.store
                    .note_late_callback(&review, receipt)
                    .await
                    .map_err(storage_error)?;
                return Ok(Completed);
            }
            if review.state() != ReviewState::Running || review.confirmation_callback_id().is_some()
            {
                return Ok(Completed);
            }
            if self
                .store
                .request_confirmation(&review, receipt)
                .await
                .map_err(storage_error)?
            {
                return Ok(Completed);
            }

            // 查单写回可能推进版本。重读归属和终态，只对原审核的新版本立即重试一次。
            let current = match self
                .store
                .find_provider_task(self.driver, &self.account, &task)
                .await
                .map_err(storage_error)?
            {
                ProviderTask::Retired | ProviderTask::Missing => return Ok(Completed),
                ProviderTask::Ambiguous => return Ok(PermanentFailure),
                ProviderTask::Found(current) => current,
            };
            if current.id() != review.id()
                || current.check_id() != review.check_id()
                || current.profile() != review.profile()
            {
                return Ok(PermanentFailure);
            }
            if current.state() == ReviewState::Running
                && current.confirmation_callback_id().is_none()
                && (retried || current.version() <= review.version())
            {
                return Ok(Deferred { delay_seconds: 10 });
            }
            review = current;
            retried = true;
        }
    }
}

fn storage_error(source: ModerationError) -> Error {
    Error::Runtime {
        source: Box::new(source),
    }
}
