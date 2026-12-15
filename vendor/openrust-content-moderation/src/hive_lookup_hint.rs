use openrust::http::HttpFuture;
use openrust_webhook_client::{
    Error, Result,
    hints::{HintOutcome, ProcessWebhookHint, UnverifiedHint, WebhookHint, WebhookHintPolicy},
};
use serde::Deserialize;

use crate::{
    ModerationError, ModerationManager, ModerationResult, ModerationStore, ProfileRevision,
    ReviewState, TaskId, VideoReview, VideoSubmission, credentials::valid_identifier,
    drivers::valid_hive_task, storage::ProviderTask,
};

/// Hive 通知只为已确认的任务请求提前查单，Worker 以原项目凭据查询。
pub struct HiveLookupHint {
    store: ModerationStore,
    profile: ProfileRevision,
    project: u64,
    webhook_scope: String,
    route_profile: String,
    route_revision: String,
}

impl HiveLookupHint {
    pub fn new(
        store: ModerationStore,
        manager: &ModerationManager,
        profile: ProfileRevision,
        webhook_scope: &str,
        route_profile: &str,
        route_revision: &str,
    ) -> ModerationResult<Self> {
        let configuration = manager.config_for_revision(&profile)?;
        if profile.driver() != "hive"
            || configuration["video_query_api"].as_str() != Some("v1-task-summary")
        {
            return Err(ModerationError::InvalidConfiguration("Hive lookup profile"));
        }
        let project = configuration["video_project"]
            .as_u64()
            .filter(|&project| project > 0)
            .ok_or(ModerationError::InvalidConfiguration("video_project"))?;
        if ![webhook_scope, route_profile, route_revision]
            .into_iter()
            .all(valid_identifier)
        {
            return Err(ModerationError::InvalidConfiguration(
                "Hive hint route scope",
            ));
        }
        Ok(Self {
            store,
            profile,
            project,
            webhook_scope: webhook_scope.to_owned(),
            route_profile: route_profile.to_owned(),
            route_revision: route_revision.to_owned(),
        })
    }

    fn eligible(&self, review: &VideoReview) -> bool {
        review.profile() == &self.profile
            && review.state() == ReviewState::Running
            && matches!(review.submission(), VideoSubmission::Submitted(_))
            && review.lookup_hint_id().is_none()
    }

    async fn resolve_task(&self, task: &TaskId) -> Result<Option<VideoReview>> {
        let account = self.profile.account();
        match self
            .store
            .find_provider_task("hive", account, task)
            .await
            .map_err(storage_error)?
        {
            ProviderTask::Found(review) if self.eligible(&review) => Ok(Some(*review)),
            _ => Ok(None),
        }
    }

    async fn registered(&self, hint: &WebhookHint) -> Result<Option<VideoReview>> {
        if hint.scope() != self.webhook_scope
            || hint.profile() != self.route_profile
            || hint.revision() != self.route_revision
        {
            return Ok(None);
        }
        let Some(review) = self
            .store
            .find(hint.task_id())
            .await
            .map_err(storage_error)?
        else {
            return Ok(None);
        };
        if !self.eligible(&review) {
            return Ok(None);
        }
        let VideoSubmission::Submitted(task) = review.submission() else {
            return Ok(None);
        };
        // 排队期间可能新增同号任务或清理标记；提示不能转交给另一条审核记录。
        Ok(self.resolve_task(task).await?.filter(|current| {
            current.id() == review.id() && current.check_id() == review.check_id()
        }))
    }
}

impl WebhookHintPolicy for HiveLookupHint {
    fn resolve<'a>(
        &'a self,
        scope: &'a str,
        hint: UnverifiedHint<'a>,
    ) -> HttpFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            if scope != self.webhook_scope
                || hint.profile() != self.route_profile
                || hint.revision() != self.route_revision
            {
                return Ok(None);
            }
            let body = hint.request().body();
            if body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
                return Ok(None);
            }
            let Ok(notification) = serde_json::from_slice::<Notification>(body) else {
                return Ok(None);
            };
            if notification.project_id != self.project || !valid_hive_task(&notification.id) {
                return Ok(None);
            }
            let task = TaskId::new(notification.id).map_err(storage_error)?;
            Ok(self
                .resolve_task(&task)
                .await?
                .map(|review| review.id().to_owned()))
        })
    }
}

impl ProcessWebhookHint for HiveLookupHint {
    fn is_registered<'a>(&'a self, hint: &'a WebhookHint) -> HttpFuture<'a, Result<bool>> {
        Box::pin(async move { Ok(self.registered(hint).await?.is_some()) })
    }

    fn handle<'a>(&'a self, hint: &'a WebhookHint) -> HttpFuture<'a, Result<()>> {
        Box::pin(async move { self.handle_registered(hint).await.map(|_| ()) })
    }

    fn handle_registered<'a>(
        &'a self,
        hint: &'a WebhookHint,
    ) -> HttpFuture<'a, Result<HintOutcome>> {
        Box::pin(async move {
            let Some(review) = self.registered(hint).await? else {
                return Ok(HintOutcome::Ignored);
            };
            if self
                .store
                .request_lookup_hint(&review, hint.id(), hint.expires_at())
                .await
                .map_err(storage_error)?
            {
                return Ok(HintOutcome::Completed);
            }
            // 查单可能刚写回新版本。仅对原任务重试一次，不把提示转给重用任务号的审核。
            let VideoSubmission::Submitted(task) = review.submission() else {
                return Ok(HintOutcome::Ignored);
            };
            let Some(current) = self.resolve_task(task).await? else {
                return Ok(HintOutcome::Ignored);
            };
            if current.id() != review.id()
                || current.check_id() != review.check_id()
                || current.version() <= review.version()
            {
                return Ok(HintOutcome::Ignored);
            }
            let applied = self
                .store
                .request_lookup_hint(&current, hint.id(), hint.expires_at())
                .await
                .map_err(storage_error)?;
            Ok(if applied {
                HintOutcome::Completed
            } else {
                HintOutcome::Ignored
            })
        })
    }
}

#[derive(Deserialize)]
struct Notification {
    id: String,
    project_id: u64,
}

fn storage_error(source: ModerationError) -> Error {
    Error::Runtime {
        source: Box::new(source),
    }
}
