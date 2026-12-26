//! 接收端人工重放的授权与调度入口。
use crate::{DatabaseWebhookStore, Error, Result, WebhookConfigRepository, WebhookStore as _};
use openrust::{
    container::Container,
    contracts::{container::Container as _, foundation::Application as _},
    http::HttpFuture,
    support::facades::{App, Facade as _},
};
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

const POLICY: &str = "webhook-client.replay-policy";

#[derive(Clone, Debug, serde::Serialize)]
pub struct ExhaustedReceipt {
    pub id: String,
    pub scope: String,
    pub profile: String,
    pub revision: String,
    pub replay_generation: u32,
}

/// 只向应用授权器传递接收记录身份和操作审计字段。
pub struct ReplayRequest {
    pub receipt: ExhaustedReceipt,
    pub generation: u32,
    pub actor: String,
    pub reason: String,
}

pub struct ReplayLimits {
    pub max_generations: u32,
    pub lifetime_seconds: u32,
}

pub trait ReplayPolicy: Send + Sync {
    /// 应用负责验证可信操作身份、范围和当前配置／凭据修订许可。
    fn authorize<'a>(
        &'a self,
        request: &'a ReplayRequest,
    ) -> HttpFuture<'a, Result<Option<ReplayLimits>>>;

    /// 应用可另外明确授权重放业务终态失败的接收记录。
    fn authorize_terminal<'a>(
        &'a self,
        _request: &'a ReplayRequest,
    ) -> HttpFuture<'a, Result<Option<ReplayLimits>>> {
        Box::pin(async { Ok(None) })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplaySource {
    Exhausted,
    Terminal,
}

struct Policy(Arc<dyn ReplayPolicy>);

pub fn register_policy(container: &Container, policy: Arc<dyn ReplayPolicy>) -> Result<()> {
    container.instance_named(POLICY, Arc::new(Policy(policy)))?;
    Ok(())
}

async fn check(request: &ReplayRequest, source: ReplaySource) -> Result<ReplayLimits> {
    let app = App::get_facade_root()?;
    let policy = app
        .container()
        .get::<Policy>(POLICY)
        .map_err(|_| Error::ReplayDenied)?;
    let limits = match source {
        ReplaySource::Exhausted => policy.0.authorize(request),
        ReplaySource::Terminal => policy.0.authorize_terminal(request),
    }
    .await?
    .ok_or(Error::ReplayDenied)?;
    if !(1..=10).contains(&limits.max_generations)
        || !(60..=86_400).contains(&limits.lifetime_seconds)
        || request.generation > limits.max_generations
    {
        return Err(Error::ReplayDenied);
    }
    let config = app.config()?;
    match config.get("webhook-client.require_replay_revision") {
        None | Some(serde_json::Value::Bool(false)) => {}
        Some(serde_json::Value::Bool(true)) => {
            let repository = app.container().make::<WebhookConfigRepository>()?;
            let receipt = &request.receipt;
            if repository
                .get_config_revision(
                    &receipt.scope,
                    &receipt.profile,
                    &receipt.revision,
                    SystemTime::now(),
                )
                .map_err(|_| Error::ReplayDenied)?
                .is_none()
            {
                return Err(Error::ReplayDenied);
            }
        }
        _ => return Err(Error::InvalidConfig("require_replay_revision")),
    }
    Ok(limits)
}

/// 从仍保留原始受信任接收记录的耗尽意图创建一次有界重放。
pub async fn request(
    store: &DatabaseWebhookStore,
    id: &str,
    actor: &str,
    reason: &str,
) -> Result<u32> {
    for (value, limit) in [(actor, 128), (reason, 512)] {
        if value.trim().is_empty() || value.len() > limit || value.chars().any(char::is_control) {
            return Err(Error::InvalidConfig("replay.actor/reason"));
        }
    }
    let (receipt, source) = store
        .replay_receipt(id)
        .await?
        .ok_or(Error::ReplayUnavailable)?;
    let generation = receipt.replay_generation + 1;
    let request = ReplayRequest {
        receipt,
        generation,
        actor: actor.into(),
        reason: reason.into(),
    };
    let limits = check(&request, source).await?;
    // 复用正文读取及附件摘要校验，历史记录仍须具备完整的有效载荷。
    store.find(id).await?.ok_or(Error::ReplayUnavailable)?;
    store
        .schedule_replay(&request, source, limits.lifetime_seconds)
        .await?;
    Ok(generation)
}

pub(crate) async fn authorize_generation(
    store: &DatabaseWebhookStore,
    id: &str,
    generation: u32,
) -> Result<Option<SystemTime>> {
    if generation == 0 {
        return Ok(None);
    }
    let (request, expires_at, source) = store
        .active_replay(id, generation)
        .await?
        .ok_or(Error::ReplayDenied)?;
    check(&request, source).await?;
    SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(expires_at))
        .ok_or(Error::InvalidRecord)
        .map(Some)
}
