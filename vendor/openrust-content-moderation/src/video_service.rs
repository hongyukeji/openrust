use std::sync::Arc;

use crate::{
    Decision, ManualReviewDecision, ModerationDriver, ModerationError, ModerationManager,
    ModerationResult, ModerationStore, Operation, ProviderCancellation, QueryFailure,
    ReviewDecision, ReviewDecisionRequest, ReviewState, SubmissionFailure, TaskId, TaskStatus,
    VideoInput, VideoReview, VideoReviewGroup, VideoReviewTarget, VideoSubmission,
    rate_policy::RateOperation,
    review::{QueryOutcome, SubmissionOutcome},
    storage::Cancellation,
};

/// 点播送审流程，使用已落库的对象版本、配置修订和租约。
pub struct VideoReviewService {
    store: ModerationStore,
    manager: Arc<ModerationManager>,
}

impl VideoReviewService {
    pub fn new(store: ModerationStore, manager: Arc<ModerationManager>) -> Self {
        Self { store, manager }
    }

    /// 仅针对指定的内容修订和完整必检覆盖获取当前有效决定。
    pub async fn effective_decision(
        &self,
        target: VideoReviewTarget<'_>,
        content_id: &str,
        content_revision: &str,
    ) -> ModerationResult<Option<ReviewDecision>> {
        let Some(automatic) = self
            .automatic_decision(target, content_id, content_revision)
            .await?
        else {
            return Ok(None);
        };
        let manual = self.store.latest_decision(target).await?;
        if self
            .store
            .revision_is_withdrawn(content_id, content_revision)
            .await?
        {
            return Ok(None);
        }
        Ok(Some(match manual {
            Some(manual) => ReviewDecision::Manual(manual),
            None => ReviewDecision::Automatic(automatic),
        }))
    }

    /// 在已完成必检的内容修订上追加人工裁决。授权由调用方执行。
    pub async fn record_decision(
        &self,
        target: VideoReviewTarget<'_>,
        request: &ReviewDecisionRequest,
    ) -> ModerationResult<ManualReviewDecision> {
        let current = self
            .effective_decision(target, &request.content_id, &request.content_revision)
            .await?;
        if current.as_ref().map(ReviewDecision::revision) != Some(request.expected_revision) {
            return Err(ModerationError::ReviewConflict);
        }
        // 成功的子检查已不可改写。唯一索引仲裁同时提交的同一修订。
        self.store.append_decision(target, request).await
    }

    async fn automatic_decision(
        &self,
        target: VideoReviewTarget<'_>,
        content_id: &str,
        content_revision: &str,
    ) -> ModerationResult<Option<Decision>> {
        let matches = |review: &VideoReview| {
            review.content_id() == content_id && review.content_revision() == content_revision
        };
        match target {
            VideoReviewTarget::Single(id) => {
                let review = self.find(id).await?;
                Ok(matches(&review).then(|| review.decision()).flatten())
            }
            VideoReviewTarget::Group(id) => {
                let group = self.find_group(id).await?;
                Ok(matches(&group.checks()[0])
                    .then(|| group.decision())
                    .flatten())
            }
        }
    }

    /// 领取待提交检查。提交结果不明确或进程中断时保留未知状态供补偿。
    pub async fn submit(&self, id: &str) -> ModerationResult<VideoReview> {
        let review = self.find(id).await?;
        self.submit_review(&review).await?;
        self.find(id).await
    }

    async fn submit_review(&self, review: &VideoReview) -> ModerationResult<()> {
        if !matches!(review.state(), ReviewState::Pending | ReviewState::Running)
            || review.submission() != &VideoSubmission::Ready
        {
            return self.store.recover_submission(review).await;
        }
        let rates = self.manager.account_rates(review.profile())?;
        let budget = self
            .store
            .rate_budget(review.profile(), RateOperation::Submit, rates);
        let in_flight = self.manager.in_flight_limit(review.profile())?;
        if let Some(claim) = self
            .store
            .claim_submission(review, budget, in_flight)
            .await?
        {
            let outcome = match self.driver(&claim) {
                Ok(driver) if self.store.submission_is_live(&claim).await? => {
                    Self::send(driver.as_ref(), claim.source().clone()).await
                }
                Ok(_) => {
                    self.store.recover_submission(&claim).await?;
                    return Ok(());
                }
                Err(failure) => SubmissionOutcome::Tracking(VideoSubmission::Failed(failure)),
            };
            let submitted = self.store.finish_submission(&claim, outcome).await?;
            #[cfg(feature = "webhooks")]
            if let Some(submitted) = submitted {
                self.wake_video_callbacks(&submitted).await;
            }
            #[cfg(not(feature = "webhooks"))]
            drop(submitted);
        } else {
            self.store.recover_submission(review).await?;
        }
        Ok(())
    }

    #[cfg(feature = "webhooks")]
    async fn wake_video_callbacks(&self, review: &VideoReview) {
        use openrust::{queue::QueueFacade, support::facades::Log};
        use openrust_webhook_client::jobs::QueuedWebhookJob;

        let VideoSubmission::Submitted(task) = review.submission() else {
            return;
        };
        if review.state() != ReviewState::Running {
            return;
        }
        let Ok(config) = self.manager.config_for_revision(review.profile()) else {
            return;
        };
        let Some(scope) = config
            .get("video_callback_inbox_scope")
            .and_then(|value| value.as_str())
        else {
            return;
        };
        let key = self.store.callback_key(
            review.profile().driver(),
            review.profile().account(),
            task.as_str(),
        );
        let wake = async {
            let inbox = self.store.callback_inbox(scope)?;
            let queue = QueueFacade::manager()?;
            QueuedWebhookJob::wake_deferred_by_key(&inbox, queue, &key).await
        };
        if wake.await.is_err() {
            let _ = Log::warning(
                "内容审核回调提前唤醒失败，将按原计划重试",
                &Default::default(),
            );
        }
    }

    /// 对已确认的供应商任务执行有限预算内的一次查单，或返回目前已持久化的状态。
    pub async fn query(&self, id: &str) -> ModerationResult<VideoReview> {
        let review = self.find(id).await?;
        self.query_review(&review).await?;
        self.find(id).await
    }

    /// 先冻结本地审核，再按原配置尝试取消已确认的供应商任务。
    pub async fn cancel(&self, id: &str) -> ModerationResult<VideoReview> {
        for _ in 0..4 {
            let review = self.find(id).await?;
            if !matches!(review.state(), ReviewState::Pending | ReviewState::Running) {
                return Ok(review);
            }
            if let Some(cancellation) = self.store.cancel_active(&review).await? {
                self.finish_cancelled(&review, cancellation).await?;
                return self.find(id).await;
            }
        }
        Err(ModerationError::ReviewConflict)
    }

    /// 同一事务冻结组内未结束的检查。已结束的检查仍保留证据。
    pub async fn cancel_group(&self, id: &str) -> ModerationResult<VideoReviewGroup> {
        for _ in 0..4 {
            let group = self.find_group(id).await?;
            if !group
                .checks()
                .iter()
                .any(|check| matches!(check.state(), ReviewState::Pending | ReviewState::Running))
            {
                return Ok(group);
            }
            if let Some(frozen) = self.store.cancel_group_active(&group).await? {
                for (review, cancellation) in frozen {
                    self.finish_cancelled(&review, cancellation).await?;
                }
                return self.find_group(id).await;
            }
        }
        Err(ModerationError::ReviewConflict)
    }

    async fn find_group(&self, id: &str) -> ModerationResult<VideoReviewGroup> {
        self.store
            .find_video_group(id)
            .await?
            .ok_or(ModerationError::ReviewNotFound)
    }

    async fn finish_cancelled(
        &self,
        review: &VideoReview,
        cancellation: Cancellation,
    ) -> ModerationResult<()> {
        if let Cancellation::Provider { version, task } = cancellation {
            let result = self.cancel_provider(review, &task).await;
            self.store
                .finish_cancellation(review, version, result)
                .await?;
        }
        Ok(())
    }

    async fn cancel_provider(&self, review: &VideoReview, task: &TaskId) -> ProviderCancellation {
        let Ok(driver) = self.manager.driver_for_revision(review.profile()) else {
            return ProviderCancellation::Unavailable;
        };
        if !driver.supports(Operation::CancelVideo) {
            return ProviderCancellation::Unsupported;
        }
        match driver.cancel_video(task).await {
            Ok(()) => ProviderCancellation::Acknowledged,
            Err(ModerationError::Rejected | ModerationError::Unauthorized) => {
                ProviderCancellation::Rejected
            }
            Err(ModerationError::Unsupported(_)) => ProviderCancellation::Unsupported,
            Err(_) => ProviderCancellation::Unconfirmed,
        }
    }

    pub(crate) async fn advance(&self, review: &VideoReview) -> ModerationResult<()> {
        if matches!(review.submission(), VideoSubmission::Submitted(_)) {
            self.query_review(review).await
        } else {
            self.submit_review(review).await
        }
    }

    async fn query_review(&self, review: &VideoReview) -> ModerationResult<()> {
        if review.state() != ReviewState::Running
            || !matches!(review.submission(), VideoSubmission::Submitted(_))
        {
            return Ok(());
        }
        let rates = self.manager.account_rates(review.profile())?;
        let budget = self
            .store
            .rate_budget(review.profile(), RateOperation::Query, rates);
        let Some(claim) = self.store.claim_query(review, budget).await? else {
            return Ok(());
        };
        let VideoSubmission::Submitted(task) = claim.submission() else {
            return Err(ModerationError::ReviewStorage);
        };
        let outcome = match self.manager.driver_for_revision(claim.profile()) {
            Ok(driver) if driver.supports(Operation::QueryVideo) => {
                if !self.store.query_is_live(&claim).await? {
                    return Ok(());
                }
                Self::read_provider(driver.as_ref(), task, &claim).await
            }
            Ok(_) => query_failed(QueryFailure::Unsupported),
            Err(ModerationError::ProfileRevisionUnavailable) => {
                query_failed(QueryFailure::RevisionUnavailable)
            }
            Err(ModerationError::ProfileRevisionChanged) => {
                query_failed(QueryFailure::RevisionChanged)
            }
            Err(_) => query_failed(QueryFailure::Configuration),
        };
        self.store.finish_query(&claim, outcome).await?;
        Ok(())
    }

    async fn find(&self, id: &str) -> ModerationResult<VideoReview> {
        self.store
            .find(id)
            .await?
            .ok_or(ModerationError::ReviewNotFound)
    }

    fn driver(&self, claim: &VideoReview) -> Result<Arc<dyn ModerationDriver>, SubmissionFailure> {
        match self.manager.driver_for_revision(claim.profile()) {
            Ok(driver) => Ok(driver),
            Err(ModerationError::ProfileRevisionUnavailable) => {
                Err(SubmissionFailure::RevisionUnavailable)
            }
            Err(ModerationError::ProfileRevisionChanged) => Err(SubmissionFailure::RevisionChanged),
            Err(_) => Err(SubmissionFailure::Configuration),
        }
    }

    async fn send(driver: &dyn ModerationDriver, source: crate::StoredMedia) -> SubmissionOutcome {
        let source = VideoInput::new(source);
        let result = if let Some(inspection) = driver.inspect_video(&source) {
            match inspection.await {
                Ok(assessment) => return SubmissionOutcome::Inspected(assessment),
                Err(error) => Err(error),
            }
        } else if driver.supports(Operation::SubmitVideo) {
            driver.submit_video(&source).await
        } else {
            Err(ModerationError::Unsupported(Operation::SubmitVideo))
        };
        SubmissionOutcome::Tracking(match result {
            Ok(task) => VideoSubmission::Submitted(task),
            Err(ModerationError::InvalidConfiguration(_)) => {
                VideoSubmission::Failed(SubmissionFailure::Configuration)
            }
            Err(ModerationError::InvalidInput(_)) => {
                VideoSubmission::Failed(SubmissionFailure::Input)
            }
            Err(ModerationError::Unsupported(_)) => {
                VideoSubmission::Failed(SubmissionFailure::Unsupported)
            }
            Err(ModerationError::MediaUnavailable) => {
                VideoSubmission::Failed(SubmissionFailure::Media)
            }
            Err(ModerationError::Unauthorized) => {
                VideoSubmission::Failed(SubmissionFailure::Unauthorized)
            }
            Err(ModerationError::Rejected) => VideoSubmission::Failed(SubmissionFailure::Rejected),
            Err(ModerationError::Throttled) => {
                VideoSubmission::Failed(SubmissionFailure::Throttled)
            }
            Err(_) => VideoSubmission::Unknown,
        })
    }

    async fn read_provider(
        driver: &dyn ModerationDriver,
        task: &TaskId,
        review: &VideoReview,
    ) -> QueryOutcome {
        let mut retry_after = None;
        match driver.query_video_with_retry(task, &mut retry_after).await {
            Ok(TaskStatus::Pending | TaskStatus::Running) => QueryOutcome::Waiting,
            Ok(TaskStatus::Succeeded(assessment)) => {
                let complete = assessment.covers(review.profile().required_modalities());
                QueryOutcome::Stop {
                    state: if complete {
                        ReviewState::Succeeded
                    } else {
                        ReviewState::Failed
                    },
                    failure: (!complete).then_some(QueryFailure::IncompleteCoverage),
                    assessment: Some(assessment),
                }
            }
            Ok(TaskStatus::Failed) => query_failed(QueryFailure::ProviderFailed),
            Ok(TaskStatus::Cancelled) => query_terminal(ReviewState::Cancelled),
            Ok(TaskStatus::Expired) => query_terminal(ReviewState::Expired),
            Err(ModerationError::Throttled) => {
                QueryOutcome::Retry(QueryFailure::Throttled, retry_after)
            }
            Err(ModerationError::Timeout) => QueryOutcome::Retry(QueryFailure::Timeout, None),
            Err(ModerationError::ServiceUnavailable) => {
                QueryOutcome::Retry(QueryFailure::ServiceUnavailable, retry_after)
            }
            Err(ModerationError::Unauthorized) => query_failed(QueryFailure::Unauthorized),
            Err(ModerationError::Rejected) => query_failed(QueryFailure::Rejected),
            Err(ModerationError::Unsupported(_)) => query_failed(QueryFailure::Unsupported),
            Err(ModerationError::InvalidConfiguration(_)) => {
                query_failed(QueryFailure::Configuration)
            }
            Err(_) => query_failed(QueryFailure::Protocol),
        }
    }
}

fn query_terminal(state: ReviewState) -> QueryOutcome {
    QueryOutcome::Stop {
        state,
        failure: None,
        assessment: None,
    }
}

fn query_failed(failure: QueryFailure) -> QueryOutcome {
    QueryOutcome::Stop {
        state: ReviewState::Failed,
        failure: Some(failure),
        assessment: None,
    }
}
