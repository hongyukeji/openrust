use std::{
    collections::{BTreeMap, HashSet},
    io,
    sync::Arc,
};

use openrust::{
    cache::limiters::ConcurrencyLease,
    config::Environment,
    container::ServiceKey,
    database::{DatabaseError, DatabaseResult},
    log::Logger,
    support::{Date, DateTimezone, Str, facades::Facade},
};
use openrust_ai::{AiManager, TextEndpoint, TextProvider};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::{
    accounts::{Account, MAX_SECONDS},
    billing::{Amount, ChargePlan, PriceBook},
    budget::{Budget, BudgetReservation, BudgetReservations, BudgetScope},
    codex_catalog::CodexMetadata,
    invocation::CallIdentity,
    managed_keys::KeyStore,
    output_quota::{OutputQuota, QuotaReservation},
    session_affinity::{self, SessionAffinity},
    usage::{Settlement, UsageAttempt, UsageOwner, UsageStore},
};

#[derive(Default, Deserialize)]
struct Configuration {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    unversioned_paths: bool,
    #[serde(default)]
    models: BTreeMap<String, ModelConfiguration>,
    #[serde(default)]
    accounts: BTreeMap<String, AccountConfiguration>,
    account_cache_store: Option<String>,
    account_session_ttl: Option<i64>,
    image_tasks_disk: Option<String>,
    queue_connection: Option<String>,
    image_tasks_queue_connection: Option<String>,
    #[serde(default)]
    image_task_result_origins: HashSet<String>,
    #[serde(default)]
    video_task_result_origins: HashSet<String>,
    #[serde(default)]
    groups: BTreeMap<String, GroupConfiguration>,
    #[serde(default)]
    keys: BTreeMap<String, KeyConfiguration>,
    #[serde(default)]
    billing: PriceBook,
}

#[derive(Deserialize)]
struct ModelConfiguration {
    #[serde(flatten)]
    primary: TargetConfiguration,
    endpoints: Option<Vec<String>>,
    codex: Option<CodexMetadata>,
    #[serde(default)]
    responses_state: bool,
    #[serde(default)]
    responses_websocket: bool,
    #[serde(default)]
    allow_text_token_count: bool,
    #[serde(default)]
    gemini_cached_contents: bool,
    #[serde(default)]
    gemini_image_batches: bool,
    #[serde(default)]
    xai_video_tasks: bool,
    #[serde(default)]
    ark_video_tasks: bool,
    #[serde(default)]
    server_tools: HashSet<ResponsesServerTool>,
    #[serde(default)]
    file_search_collections: HashSet<String>,
    #[serde(default)]
    mcp_servers: BTreeMap<String, String>,
    #[serde(default)]
    fallbacks: Vec<TargetConfiguration>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum ResponsesServerTool {
    WebSearch,
    XSearch,
    CodeInterpreter,
    FileSearch,
    Mcp,
}

impl ResponsesServerTool {
    fn kind(self) -> &'static str {
        match self {
            Self::WebSearch => "web_search",
            Self::XSearch => "x_search",
            Self::CodeInterpreter => "code_interpreter",
            Self::FileSearch => "file_search",
            Self::Mcp => "mcp",
        }
    }
}

#[derive(Deserialize)]
struct TargetConfiguration {
    provider: String,
    model: String,
}

#[derive(Deserialize)]
struct AccountConfiguration {
    cooldown_seconds: Option<i64>,
    max_concurrent_requests: Option<usize>,
    budget: Option<Budget>,
    platform: Option<AccountPlatform>,
    models: Option<HashSet<String>>,
    #[serde(default)]
    mixed_scheduling: bool,
    #[serde(default)]
    fallback_on_unauthorized: bool,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum AccountPlatform {
    Antigravity,
}

#[derive(Deserialize)]
struct GroupConfiguration {
    quota: Option<OutputQuota>,
    budget: Option<Budget>,
    rate_multiplier: Option<Amount>,
    models: HashSet<String>,
    providers: Option<HashSet<String>>,
}

struct Group {
    name: String,
    quota: Option<OutputQuota>,
    budget: Option<Budget>,
    rate_multiplier: Option<Amount>,
    models: HashSet<String>,
    providers: Option<HashSet<String>>,
}

#[derive(Deserialize)]
struct KeyConfiguration {
    key_env: String,
    group: Option<String>,
    models: Option<HashSet<String>>,
    requests_per_minute: Option<u64>,
}

#[derive(Clone)]
pub(crate) struct Key {
    pub(crate) name: String,
    managed_id: Option<String>,
    digest: Option<[u8; 32]>,
    group: Option<Arc<Group>>,
    models: Option<HashSet<String>>,
    pub(crate) requests_per_minute: Option<u64>,
    antigravity_only: bool,
}

impl Key {
    pub(crate) fn for_antigravity(&self) -> Self {
        Self {
            antigravity_only: true,
            ..self.clone()
        }
    }

    pub(crate) fn rate_multiplier(&self) -> Option<Amount> {
        self.group.as_ref().and_then(|group| group.rate_multiplier)
    }

    pub(crate) fn limiter_key(&self) -> String {
        match &self.managed_id {
            Some(id) => format!("ai-gateway:managed-key:{id}"),
            None => format!("ai-gateway:{}", self.name),
        }
    }

    pub(crate) fn usage_owner(&self) -> UsageOwner<'_> {
        match (&self.managed_id, &self.digest) {
            (Some(id), _) => UsageOwner::Managed(id),
            (_, Some(digest)) => UsageOwner::Static(format!(
                "{:x}",
                Sha256::new()
                    .chain_update(b"ai-gateway.usage")
                    .chain_update(digest)
                    .chain_update(self.name.as_bytes())
                    .finalize(),
            )),
            _ => unreachable!("authorized keys have an identifier"),
        }
    }

    pub(crate) fn relay_scope(&self, model: &str, target: &Target) -> String {
        let digest = self.digest.as_ref().expect("authorized key has a digest");
        let mut hash = Sha256::new();
        hash.update(b"ai-gateway.relay-state");
        hash.update(digest);
        hash.update(session_affinity::key(&[
            &self.name,
            self.managed_id.as_deref().unwrap_or_default(),
            model,
            &target.affinity_key,
        ]));
        format!("{:x}", hash.finalize())
    }

    pub(crate) fn output_quota(&self) -> Option<OutputQuota> {
        self.group.as_ref().and_then(|group| group.quota)
    }

    pub(crate) fn live_has_budget_or_quota(&self, target: &Target) -> bool {
        self.group
            .as_ref()
            .is_some_and(|group| group.quota.is_some() || group.budget.is_some())
            || target
                .account
                .as_ref()
                .is_some_and(|account| account.budget.is_some())
    }

    pub(crate) fn output_reservation(
        &self,
        endpoint: TextEndpoint,
        target: &Target,
        payload: &mut Value,
    ) -> Result<Option<QuotaReservation>, &'static str> {
        let Some((group, quota)) = self
            .group
            .as_ref()
            .and_then(|group| group.quota.map(|quota| (group, quota)))
        else {
            return Ok(None);
        };
        Ok(quota
            .prepare(
                endpoint,
                target.provider.supports_endpoint(TextEndpoint::Responses),
                payload,
            )?
            .map(|amount| QuotaReservation::new(&group.name, quota, amount)))
    }

    pub(crate) fn allows_model(&self, name: &str) -> bool {
        self.models
            .as_ref()
            .is_none_or(|models| models.contains(name))
            && self
                .group
                .as_ref()
                .is_none_or(|group| group.models.contains(name))
    }

    fn allows_target(&self, target: &Target) -> bool {
        let allowed_platform = match &target.account {
            Some(account) if account.antigravity => {
                self.antigravity_only || account.mixed_scheduling
            }
            _ => !self.antigravity_only,
        };
        allowed_platform
            && self
                .group
                .as_ref()
                .and_then(|group| group.providers.as_ref())
                .is_none_or(|providers| providers.contains(&target.provider_name))
    }
}

const ENDPOINTS: [TextEndpoint; 24] = [
    TextEndpoint::Live,
    TextEndpoint::XaiRealtime,
    TextEndpoint::XaiWebSearch,
    TextEndpoint::XaiXSearch,
    TextEndpoint::SystemOne,
    TextEndpoint::AlphaSearch,
    TextEndpoint::ChatCompletions,
    TextEndpoint::Responses,
    TextEndpoint::CountResponseTokens,
    TextEndpoint::CompactResponses,
    TextEndpoint::Messages,
    TextEndpoint::CountMessageTokens,
    TextEndpoint::GeminiGenerateContent,
    TextEndpoint::GeminiStreamGenerateContent,
    TextEndpoint::GeminiCountTokens,
    TextEndpoint::GeminiEmbedContent,
    TextEndpoint::GeminiBatchEmbedContents,
    TextEndpoint::GeminiBatchGenerateContent,
    TextEndpoint::GeminiAsyncBatchEmbedContent,
    TextEndpoint::Embeddings,
    TextEndpoint::ImagesGenerations,
    TextEndpoint::ImagesEdits,
    TextEndpoint::XaiTextToSpeech,
    TextEndpoint::XaiSpeechToText,
];

#[derive(Clone)]
pub(crate) struct Target {
    pub(crate) affinity_key: String,
    pub(crate) provider_name: String,
    pub(crate) provider: Arc<dyn TextProvider>,
    pub(crate) upstream_model: String,
    pub(crate) account: Option<Arc<Account>>,
}

pub(crate) struct Model {
    pub(crate) codex: Option<CodexMetadata>,
    pub(crate) responses_state: bool,
    pub(crate) responses_websocket: bool,
    allow_text_token_count: bool,
    pub(crate) gemini_cached_contents: bool,
    gemini_image_batches: bool,
    xai_video_tasks: bool,
    ark_video_tasks: bool,
    server_tools: HashSet<ResponsesServerTool>,
    file_search_collections: HashSet<String>,
    mcp_servers: BTreeMap<String, String>,
    targets: Vec<Target>,
    endpoints: Vec<TextEndpoint>,
}

impl Model {
    pub(crate) fn ark_video_targets<'a>(
        &'a self,
        key: &'a Key,
    ) -> impl Iterator<Item = &'a Target> {
        self.ark_video_recovery_targets()
            .filter(|target| key.allows_target(target))
    }

    pub(crate) fn ark_video_recovery_targets(&self) -> impl Iterator<Item = &Target> {
        self.targets
            .iter()
            .filter(|target| self.ark_video_tasks && target.provider.ark_video_gateway().is_some())
    }

    pub(crate) fn video_targets<'a>(&'a self, key: &'a Key) -> impl Iterator<Item = &'a Target> {
        self.video_recovery_targets()
            .filter(|target| key.allows_target(target))
    }

    pub(crate) fn video_recovery_targets(&self) -> impl Iterator<Item = &Target> {
        self.targets
            .iter()
            .filter(|target| self.xai_video_tasks && target.provider.xai_video_gateway().is_some())
    }
    pub(crate) fn supports_gemini_image_batches(&self, key: &Key) -> bool {
        self.gemini_image_batches
            && self
                .targets_for(TextEndpoint::GeminiBatchGenerateContent, key)
                .any(|(target, _)| target.provider.gemini_batch_gateway().is_some())
    }

    pub(crate) fn supports_vertex_image_batches(&self, key: &Key) -> bool {
        self.gemini_image_batches
            && self
                .targets_for(TextEndpoint::GeminiBatchGenerateContent, key)
                .any(|(target, _)| target.provider.vertex_batch_provider().is_some())
    }

    pub(crate) fn background_targets(&self) -> impl Iterator<Item = &Target> {
        self.targets.iter().filter(|target| {
            self.responses_state
                && self.endpoints.contains(&TextEndpoint::Responses)
                && target.provider.supports_background_responses()
        })
    }

    pub(crate) fn live_targets(&self) -> impl Iterator<Item = &Target> {
        self.targets.iter().filter(|target| {
            self.endpoints.contains(&TextEndpoint::Live) && target.provider.live_gateway().is_some()
        })
    }

    pub(crate) fn allows_server_tool(&self, kind: &str, tool: &Value) -> bool {
        let allowed = match kind {
            "web_search" | "web_search_preview" => ResponsesServerTool::WebSearch,
            "x_search" => ResponsesServerTool::XSearch,
            "code_interpreter" => ResponsesServerTool::CodeInterpreter,
            "file_search" => ResponsesServerTool::FileSearch,
            "mcp" => ResponsesServerTool::Mcp,
            _ => return false,
        };
        if !self.server_tools.contains(&allowed) {
            return false;
        }
        match allowed {
            ResponsesServerTool::WebSearch | ResponsesServerTool::XSearch => true,
            // 只允许新沙箱，禁止复用客户端指定的容器。
            ResponsesServerTool::CodeInterpreter => {
                tool.as_object().is_some_and(|fields| fields.len() == 1)
            }
            ResponsesServerTool::FileSearch => {
                let Ok(tool) = openrust_ai::ProviderTool::deserialize(tool) else {
                    return false;
                };
                tool.is_valid()
                    && matches!(tool, openrust_ai::ProviderTool::FileSearch { vector_store_ids, .. }
                        if vector_store_ids.iter().all(|id| self.file_search_collections.contains(id)))
            }
            ResponsesServerTool::Mcp => {
                tool.as_object().is_some_and(|fields| fields.len() == 4)
                    && tool["require_approval"] == "always"
                    && tool["server_label"]
                        .as_str()
                        .and_then(|label| self.mcp_servers.get(label))
                        .is_some_and(|url| tool["server_url"] == url.as_str())
            }
        }
    }

    pub(crate) fn supports_key(&self, key: &Key) -> bool {
        self.endpoints
            .iter()
            .any(|endpoint| self.supports_for(*endpoint, key))
    }

    pub(crate) fn supports_for(&self, endpoint: TextEndpoint, key: &Key) -> bool {
        self.targets_for(endpoint, key).any(|(target, _)| {
            !endpoint.is_gemini_batch() || target.provider.gemini_batch_gateway().is_some()
        })
    }

    pub(crate) fn targets_for<'a>(
        &'a self,
        endpoint: TextEndpoint,
        key: &'a Key,
    ) -> impl Iterator<Item = (&'a Target, TextEndpoint)> {
        self.targets
            .iter()
            .filter(move |target| self.endpoints.contains(&endpoint) && key.allows_target(target))
            .filter_map(move |target| {
                resolve_model_endpoint(
                    target.provider.as_ref(),
                    endpoint,
                    self.allow_text_token_count,
                )
                .map(|upstream| (target, upstream))
            })
    }
}

fn resolve_model_endpoint(
    provider: &dyn TextProvider,
    endpoint: TextEndpoint,
    allow_text_token_count: bool,
) -> Option<TextEndpoint> {
    resolve_endpoint(provider, endpoint)
        .filter(|upstream| allow_text_token_count || !provider.relay_count_is_text_only(*upstream))
}

fn resolve_endpoint(provider: &dyn TextProvider, endpoint: TextEndpoint) -> Option<TextEndpoint> {
    if endpoint == TextEndpoint::AlphaSearch {
        return provider.alpha_search_endpoint();
    }
    if endpoint.is_xai_search() {
        return provider
            .supports_standalone_search()
            .then_some(TextEndpoint::Responses);
    }
    if endpoint == TextEndpoint::Live {
        return provider.live_gateway().map(|_| endpoint);
    }
    if endpoint.is_gemini_batch() {
        return (provider.gemini_batch_gateway().is_some()
            || endpoint == TextEndpoint::GeminiBatchGenerateContent
                && provider.vertex_batch_provider().is_some())
        .then_some(endpoint);
    }
    if provider.supports_endpoint(endpoint) {
        return Some(endpoint);
    }
    let translated: &[TextEndpoint] = match endpoint {
        TextEndpoint::Responses => &[TextEndpoint::Messages, TextEndpoint::ChatCompletions],
        TextEndpoint::ChatCompletions => &[TextEndpoint::Messages],
        TextEndpoint::Messages => &[TextEndpoint::Responses, TextEndpoint::ChatCompletions],
        TextEndpoint::CountResponseTokens => &[
            TextEndpoint::CountMessageTokens,
            TextEndpoint::GeminiCountTokens,
        ],
        TextEndpoint::CountMessageTokens => &[
            TextEndpoint::CountResponseTokens,
            TextEndpoint::GeminiCountTokens,
        ],
        _ => &[],
    };
    translated
        .iter()
        .copied()
        .find(|endpoint| provider.supports_endpoint(*endpoint))
}

pub(crate) struct Gateway {
    pub(crate) models: BTreeMap<String, Model>,
    pub(crate) unversioned_paths: bool,
    pub(crate) account_cache_store: Option<String>,
    pub(crate) account_session_ttl: Option<i64>,
    accounts: BTreeMap<String, Arc<Account>>,
    groups: BTreeMap<String, Arc<Group>>,
    keys: Vec<Arc<Key>>,
    pub(crate) managed_keys: Option<KeyStore>,
    pub(crate) usage_store: Option<UsageStore>,
    pub(crate) image_tasks_disk: Option<String>,
    pub(crate) queue_connection: Option<String>,
    pub(crate) image_tasks_queue_connection: Option<String>,
    pub(crate) image_task_result_origins: HashSet<String>,
    pub(crate) video_task_result_origins: HashSet<String>,
    pub(crate) upload_directory: std::path::PathBuf,
    billing: Option<PriceBook>,
    logger: Arc<Logger>,
}

impl Facade for Gateway {
    type Service = Self;

    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<Self>()
    }
}

impl Gateway {
    pub(crate) fn operational_routes(&self) -> Vec<crate::operations::RouteSummary> {
        self.models
            .iter()
            .map(|(name, model)| crate::operations::RouteSummary {
                model: name.clone(),
                targets: model
                    .targets
                    .iter()
                    .map(|target| (target.provider_name.clone(), target.upstream_model.clone()))
                    .collect(),
            })
            .collect()
    }

    pub(crate) fn operational_limits(&self) -> Vec<crate::operations::GroupLimit> {
        self.groups
            .iter()
            .filter_map(|(group, policy)| {
                let quota = policy.quota;
                let budget = policy.budget.as_ref();
                (quota.is_some() || budget.is_some()).then(|| crate::operations::GroupLimit {
                    group: group.clone(),
                    daily_output_tokens: quota.map(|q| q.output_tokens_per_day),
                    request_output_tokens: quota.map(|q| q.max_output_tokens),
                    daily_budget: budget.map(|b| (b.currency.clone(), b.daily_limit())),
                })
            })
            .collect()
    }

    pub(crate) fn store_for(&self, feature: crate::storage::StorageFeature) -> Option<&UsageStore> {
        self.usage_store
            .as_ref()
            .filter(|store| store.supports(feature))
    }

    pub(crate) fn configure(
        config: Option<Value>,
        env: &Environment,
        ai: &AiManager,
        logger: Arc<Logger>,
        managed_keys: Option<KeyStore>,
        usage_store: Option<UsageStore>,
        upload_directory: std::path::PathBuf,
    ) -> Result<Option<Self>, io::Error> {
        let config = config.unwrap_or_else(|| json!({}));
        // 关闭时允许保留待启用的配置，启动时不会解析连接或 Key。
        if config.get("enabled") == Some(&Value::Bool(false)) {
            return Ok(None);
        }
        let config: Configuration =
            serde_json::from_value(config).map_err(|_| invalid("ai_gateway 配置无效"))?;
        if !config.enabled {
            return Ok(None);
        }
        if config
            .account_session_ttl
            .is_some_and(|seconds| !(1..=MAX_SECONDS).contains(&seconds))
        {
            return Err(invalid("account_session_ttl 必须介于 1 和 86400 秒"));
        }
        let billing = config.billing.enabled(usage_store.is_some())?;
        let mut accounts = BTreeMap::new();
        for (name, policy) in config.accounts {
            let antigravity = policy.platform == Some(AccountPlatform::Antigravity);
            if policy
                .cooldown_seconds
                .is_some_and(|seconds| !(1..=MAX_SECONDS).contains(&seconds))
                || policy.max_concurrent_requests == Some(0)
                || (policy.mixed_scheduling && !antigravity)
                || policy.models.as_ref().is_some_and(|models| {
                    models.is_empty() || models.iter().any(|model| model.trim().is_empty())
                })
                || policy
                    .budget
                    .as_ref()
                    .is_some_and(|budget| billing.is_none() || !budget.valid())
                || ai.get_instance_config(&name).is_err()
            {
                return Err(invalid(format!("上游账号 {name} 的连接或冷却配置无效")));
            }
            let mut account = Account::new(
                &name,
                policy.cooldown_seconds,
                policy.max_concurrent_requests,
                policy.budget,
                antigravity,
                policy.mixed_scheduling,
            );
            account.models = policy.models;
            account.fallback_on_unauthorized = policy.fallback_on_unauthorized;
            accounts.insert(name, Arc::new(account));
        }
        let models = config
            .models
            .into_iter()
            .map(|(name, model)| {
                if model
                    .codex
                    .as_ref()
                    .is_some_and(|metadata| !metadata.is_valid())
                {
                    return Err(invalid(format!("公开模型 {name} 的 Codex 描述无效")));
                }
                if name.trim().is_empty() {
                    return Err(invalid("ai_gateway.models 的公开模型名称不能为空"));
                }
                let mut seen = HashSet::new();
                let mut targets = Vec::new();
                for target in std::iter::once(model.primary).chain(model.fallbacks) {
                    if target.model.trim().is_empty() {
                        return Err(invalid(format!("公开模型 {name} 的上游模型名称不能为空")));
                    }
                    if !seen.insert((target.provider.clone(), target.model.clone())) {
                        return Err(invalid(format!("公开模型 {name} 的上游目标重复")));
                    }
                    let account = accounts.get(&target.provider);
                    if account.is_some_and(|account| !account.allows_model(&target.model)) {
                        continue;
                    }
                    let provider = ai
                        .text_provider(Some(&target.provider))
                        .map_err(|_| invalid(format!("公开模型 {name} 的上游连接无效")))?;
                    targets.push(Target {
                        affinity_key: session_affinity::key(&[&target.provider, &target.model]),
                        provider,
                        upstream_model: target.model,
                        account: account.cloned(),
                        provider_name: target.provider,
                    });
                }
                let endpoints: Vec<_> = ENDPOINTS
                    .into_iter()
                    .filter(|endpoint| {
                        targets.iter().any(|target| {
                            (!endpoint.is_gemini_batch()
                                || target.provider.vertex_batch_provider().is_none()
                                || model.gemini_image_batches)
                                && resolve_model_endpoint(
                                    target.provider.as_ref(),
                                    *endpoint,
                                    model.allow_text_token_count,
                                )
                                .is_some()
                        })
                    })
                    .filter(|endpoint| {
                        model.endpoints.as_ref().map_or(
                            !endpoint.is_image()
                                && !endpoint.is_xai_voice()
                                && !endpoint.is_xai_search()
                                && *endpoint != TextEndpoint::SystemOne
                                && *endpoint != TextEndpoint::AlphaSearch
                                && *endpoint != TextEndpoint::CompactResponses
                                && !endpoint.is_gemini_embedding()
                                && !endpoint.is_gemini_batch()
                                && *endpoint != TextEndpoint::Live,
                            |configured| configured.iter().any(|path| path == endpoint.path()),
                        )
                    })
                    .collect();
                if endpoints.is_empty()
                    || model
                        .endpoints
                        .as_ref()
                        .is_some_and(|configured| configured.len() != endpoints.len())
                {
                    return Err(invalid(format!(
                        "公开模型 {name} 的端点为空、重复或不受该连接支持"
                    )));
                }
                if model.responses_state
                    && (!endpoints.contains(&TextEndpoint::Responses)
                        || !targets
                            .iter()
                            .any(|target| target.provider.supports_response_state()))
                {
                    return Err(invalid("Responses 持久状态需要原生 Responses 连接"));
                }
                if model.responses_websocket
                    && (!endpoints.contains(&TextEndpoint::Responses)
                        || !targets
                            .iter()
                            .any(|target| target.provider.supports_responses_websocket()))
                {
                    return Err(invalid("Responses WebSocket 需要原生 Responses 连接"));
                }
                if endpoints
                    .iter()
                    .any(|endpoint| endpoint.is_gemini_batch() || *endpoint == TextEndpoint::Live)
                    && usage_store.is_none()
                {
                    return Err(invalid("Gemini 批任务和 Live 会话需要启用持久化用量"));
                }
                if model.xai_video_tasks
                    && (usage_store.is_none()
                        || !targets
                            .iter()
                            .any(|target| target.provider.xai_video_gateway().is_some()))
                {
                    return Err(invalid("xAI 视频任务需要原生连接和持久化用量"));
                }
                if model.ark_video_tasks
                    && (usage_store.is_none()
                        || !targets
                            .iter()
                            .any(|target| target.provider.ark_video_gateway().is_some()))
                {
                    return Err(invalid("方舟视频任务需要原生连接和持久化用量"));
                }
                if model.gemini_image_batches
                    && !endpoints.contains(&TextEndpoint::GeminiBatchGenerateContent)
                {
                    return Err(invalid(format!(
                        "公开模型 {name} 的图片批次需要 Gemini 批量生成端点"
                    )));
                }
                if model.gemini_cached_contents
                    && (usage_store.is_none()
                        || ![
                            TextEndpoint::GeminiGenerateContent,
                            TextEndpoint::GeminiStreamGenerateContent,
                        ]
                        .into_iter()
                        .any(|endpoint| {
                            endpoints.contains(&endpoint)
                                && targets.iter().any(|target| {
                                    target.provider.gemini_cache_gateway().is_some()
                                        && resolve_endpoint(target.provider.as_ref(), endpoint)
                                            .is_some()
                                })
                        }))
                {
                    return Err(invalid("Gemini 缓存需要持久化用量和 Gemini 生成端点"));
                }
                if model.server_tools.iter().any(|tool| {
                    let responses = endpoints.contains(&TextEndpoint::Responses)
                        && targets.iter().any(|target| {
                            target.provider.supports_responses_server_tool(tool.kind())
                        });
                    let realtime = endpoints.contains(&TextEndpoint::XaiRealtime)
                        && !matches!(
                            tool,
                            ResponsesServerTool::CodeInterpreter | ResponsesServerTool::Mcp
                        )
                        && targets
                            .iter()
                            .any(|target| target.provider.xai_realtime_gateway().is_some());
                    let standalone_search = match tool {
                        ResponsesServerTool::WebSearch => {
                            endpoints.contains(&TextEndpoint::XaiWebSearch)
                                || endpoints.contains(&TextEndpoint::AlphaSearch)
                        }
                        ResponsesServerTool::XSearch => {
                            endpoints.contains(&TextEndpoint::XaiXSearch)
                        }
                        _ => false,
                    };
                    !responses && !realtime && !standalone_search
                }) {
                    return Err(invalid(format!(
                        "公开模型 {name} 的服务端工具需要支持该工具的原生上游"
                    )));
                }
                if model
                    .server_tools
                    .contains(&ResponsesServerTool::FileSearch)
                    == model.file_search_collections.is_empty()
                    || model
                        .file_search_collections
                        .iter()
                        .any(|id| !valid_reported_identifier(id))
                {
                    return Err(invalid(format!("公开模型 {name} 的文件搜索集合授权无效")));
                }
                if model.server_tools.contains(&ResponsesServerTool::Mcp)
                    == model.mcp_servers.is_empty()
                    || (!model.mcp_servers.is_empty() && !model.responses_websocket)
                    || model.mcp_servers.iter().any(|(label, url)| {
                        !label
                            .as_bytes()
                            .first()
                            .is_some_and(u8::is_ascii_alphabetic)
                            || label.len() > 128
                            || !label.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')
                            })
                            || !url::Url::parse(url).is_ok_and(|url| {
                                url.scheme() == "https"
                                    && matches!(url.host(), Some(url::Host::Domain(_)))
                                    && url.username().is_empty()
                                    && url.password().is_none()
                                    && url.query().is_none()
                                    && url.fragment().is_none()
                            })
                    })
                {
                    return Err(invalid(format!("公开模型 {name} 的 MCP 服务授权无效")));
                }
                Ok((
                    name,
                    Model {
                        targets,
                        endpoints,
                        codex: model.codex,
                        responses_state: model.responses_state,
                        responses_websocket: model.responses_websocket,
                        allow_text_token_count: model.allow_text_token_count,
                        gemini_cached_contents: model.gemini_cached_contents,
                        gemini_image_batches: model.gemini_image_batches,
                        xai_video_tasks: model.xai_video_tasks,
                        ark_video_tasks: model.ark_video_tasks,
                        server_tools: model.server_tools,
                        mcp_servers: model.mcp_servers,
                        file_search_collections: model.file_search_collections,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;

        let mut groups = BTreeMap::new();
        for (name, group) in config.groups {
            if name.trim().is_empty()
                || name.chars().count() > 128
                || name.chars().any(char::is_control)
                || group.models.iter().any(|model| !models.contains_key(model))
                || group.providers.as_ref().is_some_and(|providers| {
                    providers
                        .iter()
                        .any(|provider| ai.get_instance_config(provider).is_err())
                })
            {
                return Err(invalid(format!("网关分组 {name} 的模型或连接配置无效")));
            }
            if group
                .quota
                .is_some_and(|quota| !quota.valid() || usage_store.is_none())
            {
                return Err(invalid(format!(
                    "网关分组 {name} 的输出配额无效或用量账本未启用"
                )));
            }
            if group
                .budget
                .as_ref()
                .is_some_and(|budget| billing.is_none() || !budget.valid())
            {
                return Err(invalid(format!(
                    "网关分组 {name} 的货币预算无效或计费未启用"
                )));
            }
            groups.insert(
                name.clone(),
                Arc::new(Group {
                    name,
                    quota: group.quota,
                    budget: group.budget,
                    rate_multiplier: group.rate_multiplier,
                    models: group.models,
                    providers: group.providers,
                }),
            );
        }

        let mut keys = Vec::<Arc<Key>>::new();
        for (name, key) in config.keys {
            if key
                .requests_per_minute
                .is_some_and(|limit| limit == 0 || limit > i64::MAX as u64)
            {
                return Err(invalid(format!("Key {name} 的每分钟请求限额无效")));
            }
            let group = key
                .group
                .map(|group| {
                    groups
                        .get(&group)
                        .cloned()
                        .ok_or_else(|| invalid(format!("Key {name} 的分组未配置")))
                })
                .transpose()?;
            if key
                .models
                .as_ref()
                .is_some_and(|scope| scope.iter().any(|model| !models.contains_key(model)))
            {
                return Err(invalid(format!("Key {name} 授权了未发布的模型")));
            }
            if key.models.is_none() && group.is_none() {
                return Err(invalid(format!("Key {name} 必须指定分组或模型")));
            }
            let value = env
                .get_utf8(&key.key_env)
                .ok()
                .flatten()
                .filter(|value| !value.is_empty() && !value.chars().any(char::is_whitespace))
                .ok_or_else(|| invalid(format!("Key {name} 的环境凭证缺失或无效")))?;
            let digest: [u8; 32] = Sha256::digest(value.as_bytes()).into();
            if keys
                .iter()
                .filter_map(|key| key.digest.as_ref())
                .any(|existing| bool::from(existing.ct_eq(&digest)))
            {
                return Err(invalid("ai_gateway.keys 的凭证重复"));
            }
            keys.push(Arc::new(Key {
                name,
                managed_id: None,
                digest: Some(digest),
                models: key.models,
                group,
                requests_per_minute: key.requests_per_minute,
                antigravity_only: false,
            }));
        }
        Ok(Some(Self {
            models,
            unversioned_paths: config.unversioned_paths,
            account_cache_store: config.account_cache_store,
            account_session_ttl: config.account_session_ttl,
            accounts,
            keys,
            groups,
            managed_keys,
            billing,
            usage_store,
            image_tasks_disk: config.image_tasks_disk,
            queue_connection: config.queue_connection,
            image_tasks_queue_connection: config.image_tasks_queue_connection,
            image_task_result_origins: config.image_task_result_origins,
            video_task_result_origins: config.video_task_result_origins,
            upload_directory,
            logger,
        }))
    }

    pub(crate) fn has_group(&self, name: &str) -> bool {
        self.groups.contains_key(name)
    }

    pub(crate) fn has_antigravity_accounts(&self) -> bool {
        self.accounts.values().any(|account| account.antigravity)
    }

    pub(crate) fn group_budget(&self, name: &str) -> Option<&Budget> {
        self.groups.get(name)?.budget.as_ref()
    }

    pub(crate) fn account_budget(&self, name: &str) -> Option<&Budget> {
        self.accounts.get(name)?.budget.as_ref()
    }

    pub(crate) async fn authorize(&self, bearer: &str) -> DatabaseResult<Option<Arc<Key>>> {
        let digest: [u8; 32] = Sha256::digest(bearer.as_bytes()).into();
        let mut matched = None;
        for key in &self.keys {
            if key
                .digest
                .as_ref()
                .is_some_and(|expected| expected.ct_eq(&digest).into())
            {
                matched = Some(key);
            }
        }
        if let Some(key) = matched {
            return Ok(Some(key.clone()));
        }
        let Some(store) = &self.managed_keys else {
            return Ok(None);
        };
        let Some(record) = store.authenticate(bearer).await? else {
            return Ok(None);
        };
        let Some(group) = self.groups.get(&record.group) else {
            return Ok(None);
        };
        Ok(Some(Arc::new(Key {
            name: record.name,
            managed_id: Some(record.id),
            digest: Some(digest),
            group: Some(group.clone()),
            models: None,
            requests_per_minute: record
                .requests_per_minute
                .and_then(|limit| u64::try_from(limit).ok()),
            antigravity_only: false,
        })))
    }

    pub(crate) async fn usage(
        &self,
        key: &Key,
        name: &str,
        target: &Target,
        endpoints: (TextEndpoint, TextEndpoint),
        identity: CallIdentity<'_>,
        admission: AttemptAdmission,
    ) -> Result<Vec<Call>, UsageAdmission> {
        let (endpoint, upstream_endpoint) = endpoints;
        self.record_usage(
            key,
            name,
            target,
            UsageRoute {
                endpoint: endpoint.path(),
                image_metered: target.provider.relay_meters_images(upstream_endpoint),
            },
            identity,
            admission,
        )
        .await
    }

    pub(crate) fn video_charges(
        &self,
        key: &Key,
        model: &str,
        target: &Target,
        max_seconds: Option<i64>,
    ) -> Result<(Option<ChargePlan>, BudgetReservations), &'static str> {
        let charges = self.video_charge_plan(key, model, target);
        let group = if let Some(group) = &key.group
            && let Some(budget) = &group.budget
        {
            let atoms = charges.as_ref().and_then(|plan| match max_seconds {
                Some(seconds) => plan.video_receivable_ceiling(&budget.currency, seconds),
                None => plan.ark_video_receivable_ceiling(&budget.currency),
            });
            budget.reserve_amount(BudgetScope::Group(&group.name), atoms)?
        } else {
            None
        };
        let account = if let Some(budget) = target
            .account
            .as_ref()
            .and_then(|account| account.budget.as_ref())
        {
            let atoms = charges.as_ref().and_then(|plan| match max_seconds {
                Some(_) => plan.video_cost_ceiling(&budget.currency),
                None => plan.ark_video_cost_ceiling(&budget.currency),
            });
            budget.reserve_amount(BudgetScope::Account(&target.provider_name), atoms)?
        } else {
            None
        };
        Ok((charges, BudgetReservations { group, account }))
    }

    fn video_charge_plan(&self, key: &Key, model: &str, target: &Target) -> Option<ChargePlan> {
        self.billing.as_ref().map(|prices| {
            prices.select(
                &target.provider_name,
                &target.upstream_model,
                model,
                key.rate_multiplier(),
                false,
                None,
            )
        })
    }

    pub(crate) async fn video_usage(
        &self,
        key: &Key,
        task: (&str, &str, &'static str),
        target: &Target,
        operation: &'static str,
        lease: Option<ConcurrencyLease>,
        pricing: (Option<ChargePlan>, BudgetReservations),
    ) -> Result<Call, UsageAdmission> {
        let (charges, budget) = pricing;
        let (id, model, endpoint) = task;
        self.record_usage(
            key,
            model,
            target,
            UsageRoute {
                endpoint,
                image_metered: false,
            },
            CallIdentity {
                request_id: id,
                invocation: None,
            },
            AttemptAdmission {
                input_characters: None,
                resource_id: Some(id.into()),
                image_task_id: None,
                lease,
                quota: None,
                budget,
                count: 1,
                charges,
                operation,
                hide_chat_usage: false,
            },
        )
        .await
        .map(|mut attempts| attempts.pop().expect("视频任务只登记一次出站"))
    }

    pub(crate) async fn cache_usage(
        &self,
        key: &Key,
        cache: &crate::usage::gemini_caches::Cache,
        target: &Target,
        operation: &'static str,
        lease: Option<ConcurrencyLease>,
    ) -> Result<Call, UsageAdmission> {
        let request_id = Str::ulid().to_string();
        let identity = CallIdentity {
            request_id: &request_id,
            invocation: None,
        };
        let admission = AttemptAdmission {
            input_characters: None,
            resource_id: Some(format!("cachedContents/{}", cache.id)),
            image_task_id: None,
            lease,
            quota: None,
            budget: BudgetReservations::default(),
            count: 1,
            charges: self.billing.as_ref().map(|prices| {
                prices.select(
                    &target.provider_name,
                    &target.upstream_model,
                    &cache.model,
                    key.rate_multiplier(),
                    false,
                    None,
                )
            }),
            operation,
            hide_chat_usage: false,
        };
        self.record_usage(
            key,
            &cache.model,
            target,
            UsageRoute {
                endpoint: operation,
                image_metered: false,
            },
            identity,
            admission,
        )
        .await
        .map(|mut attempts| attempts.pop().expect("缓存变更只登记一次尝试"))
    }

    async fn record_usage(
        &self,
        key: &Key,
        name: &str,
        target: &Target,
        route: UsageRoute,
        identity: CallIdentity<'_>,
        admission: AttemptAdmission,
    ) -> Result<Vec<Call>, UsageAdmission> {
        let AttemptAdmission {
            mut lease,
            quota: reservation,
            budget,
            count,
            charges,
            operation,
            hide_chat_usage,
            resource_id,
            image_task_id,
            input_characters,
        } = admission;
        let mut context: openrust::log::LogContext = [
            ("key".into(), json!(key.name)),
            ("key_id".into(), json!(key.managed_id)),
            (
                "group".into(),
                json!(key.group.as_ref().map(|group| &group.name)),
            ),
            ("request_id".into(), json!(identity.request_id)),
            ("model".into(), json!(name)),
            ("upstream_model".into(), json!(target.upstream_model)),
            ("provider".into(), json!(target.provider_name)),
            ("endpoint".into(), json!(route.endpoint)),
            ("resource_id".into(), json!(resource_id)),
            ("upstream_endpoint".into(), json!(operation)),
            ("input_tokens".into(), Value::Null),
            ("output_tokens".into(), Value::Null),
            ("image_metered".into(), json!(route.image_metered)),
        ]
        .into_iter()
        .collect();
        if let Some(characters) = input_characters {
            context.insert("input_characters".into(), json!(characters));
        }
        if let Some(invocation) = identity.invocation {
            context.insert("consumer_invocation".into(), json!(invocation.id));
            context.insert("model_turn".into(), json!(invocation.model_turn));
            if let Some(parent) = &invocation.parent {
                context.insert("parent_invocation".into(), json!(parent.id));
                context.insert("parent_model_turn".into(), json!(parent.model_turn));
                context.insert(
                    "parent_tool_invocation".into(),
                    json!(parent.tool_invocation),
                );
            }
        }
        let attempts = match &self.usage_store {
            Some(store) => {
                let retry_after = reservation.as_ref().map(QuotaReservation::retry_after);
                let budget_retry = budget.group.as_ref().map(BudgetReservation::retry_after);
                let account_budget_retry =
                    budget.account.as_ref().map(BudgetReservation::retry_after);
                if let Some(reservation) = &reservation {
                    context.insert("reserved_output_tokens".into(), json!(reservation.amount));
                }
                store
                    .begin_many(
                        (&context, image_task_id),
                        reservation,
                        key.usage_owner(),
                        charges,
                        budget,
                        count,
                    )
                    .await
                    .map_err(|error| match error {
                        DatabaseError::InvalidQuery(crate::budget::DENIED) => budget_retry
                            .map_or(UsageAdmission::Unavailable, UsageAdmission::BudgetLimited),
                        DatabaseError::InvalidQuery(crate::budget::ACCOUNT_DENIED) => {
                            account_budget_retry.map_or(
                                UsageAdmission::Unavailable,
                                UsageAdmission::AccountBudgetLimited,
                            )
                        }
                        _ => UsageAdmission::Unavailable,
                    })?
                    .ok_or_else(|| {
                        retry_after
                            .map(UsageAdmission::Limited)
                            .unwrap_or(UsageAdmission::Unavailable)
                    })?
            }
            None => Vec::new(),
        };
        let mut attempts = attempts.into_iter();
        Ok((0..count)
            .map(|_| {
                let attempt = attempts.next();
                let mut context = context.clone();
                if let Some(attempt) = &attempt {
                    context.insert("attempt_id".into(), json!(attempt.id));
                }
                Call {
                    logger: self.logger.clone(),
                    provider: target.provider.clone(),
                    context,
                    reported_cost_usd_ticks: None,
                    attempt,
                    outcome: "cancelled",
                    dispatch_started: false,
                    hide_chat_usage,
                    affinity: None,
                    lease: lease.take(),
                }
            })
            .collect())
    }

    pub(crate) fn budget_reservations(
        &self,
        key: &Key,
        target: &Target,
        endpoint: TextEndpoint,
        payload: &mut Value,
        charges: Option<&ChargePlan>,
    ) -> Result<BudgetReservations, &'static str> {
        if endpoint.is_counting() && target.provider.relay_count_is_free(endpoint) {
            return Ok(BudgetReservations::default());
        }
        let group = key.group.as_ref().and_then(|group| {
            group
                .budget
                .as_ref()
                .map(|budget| (BudgetScope::Group(&group.name), budget))
        });
        let account = target.account.as_ref().and_then(|account| {
            account
                .budget
                .as_ref()
                .map(|budget| (BudgetScope::Account(&target.provider_name), budget))
        });
        if group.is_none() && account.is_none() {
            return Ok(BudgetReservations::default());
        }
        let cap = key
            .output_quota()
            .map(|quota| quota.max_output_tokens)
            .into_iter()
            .chain(group.map(|(_, budget)| budget.max_output_tokens))
            .chain(account.map(|(_, budget)| budget.max_output_tokens))
            .min();
        let native_openai = target.provider.supports_endpoint(TextEndpoint::Responses);
        let mut prepare = |setting: Option<(BudgetScope<'_>, &Budget)>| match setting {
            Some((scope, budget)) => {
                budget.prepare(scope, endpoint, native_openai, payload, charges, cap)
            }
            None => Ok(None),
        };
        Ok(BudgetReservations {
            group: prepare(group)?,
            account: prepare(account)?,
        })
    }

    pub(crate) fn image_batch_budget(
        &self,
        key: &Key,
        target: &Target,
        count: i32,
        charges: Option<&ChargePlan>,
    ) -> Result<BudgetReservations, &'static str> {
        let reserve = |scope, budget: &Budget, cost| {
            let atoms = charges.and_then(|plan| {
                plan.batch_image_ceiling(&budget.currency, i64::from(count), cost)
            });
            budget.reserve_amount(scope, atoms)
        };
        let group = match key
            .group
            .as_ref()
            .and_then(|group| group.budget.as_ref().map(|budget| (&group.name, budget)))
        {
            Some((name, budget)) => reserve(BudgetScope::Group(name), budget, false)?,
            None => None,
        };
        let account = match target
            .account
            .as_ref()
            .and_then(|account| account.budget.as_ref())
        {
            Some(budget) => reserve(BudgetScope::Account(&target.provider_name), budget, true)?,
            None => None,
        };
        Ok(BudgetReservations { group, account })
    }

    pub(crate) fn realtime_budget(
        &self,
        key: &Key,
        target: &Target,
        charges: Option<&ChargePlan>,
    ) -> Result<BudgetReservations, &'static str> {
        if key
            .group
            .as_ref()
            .is_some_and(|group| group.quota.is_some())
            || target
                .account
                .as_ref()
                .is_some_and(|account| account.budget.is_some())
        {
            return Err("实时会话暂无法预占输出 Token 配额或上游账户预算");
        }
        let group = if let Some(group) = &key.group
            && let Some(budget) = &group.budget
        {
            let ceiling =
                charges.and_then(|plan| plan.realtime_receivable_ceiling(&budget.currency));
            budget.reserve_amount(BudgetScope::Group(&group.name), ceiling)?
        } else {
            None
        };
        Ok(BudgetReservations {
            group,
            account: None,
        })
    }

    pub(crate) fn charge_plan(
        &self,
        key: &Key,
        name: &str,
        target: &Target,
        endpoint: TextEndpoint,
        payload: &Value,
    ) -> Option<ChargePlan> {
        let by_image = target.provider.relay_meters_images(endpoint);
        let billable = by_image
            || endpoint.is_embedding()
            || endpoint.is_xai_voice()
            || matches!(
                endpoint,
                TextEndpoint::Responses
                    | TextEndpoint::CompactResponses
                    | TextEndpoint::ChatCompletions
                    | TextEndpoint::Messages
                    | TextEndpoint::SystemOne
                    | TextEndpoint::GeminiGenerateContent
                    | TextEndpoint::GeminiStreamGenerateContent
                    | TextEndpoint::GeminiBatchGenerateContent
                    | TextEndpoint::XaiRealtime
                    | TextEndpoint::AlphaSearch
            );
        self.billing.as_ref().filter(|_| billable).map(|prices| {
            let image_tier = by_image
                .then(|| target.provider.relay_image_price_tier(payload))
                .flatten();
            let tier = if by_image {
                image_tier.as_deref()
            } else if endpoint == TextEndpoint::Responses {
                payload["background_options"]["completion_window"]
                    .as_str()
                    .filter(|window| matches!(*window, "2h" | "8h"))
            } else {
                None
            };
            prices.select(
                &target.provider_name,
                &target.upstream_model,
                name,
                key.rate_multiplier(),
                by_image,
                tier,
            )
        })
    }
}

struct UsageRoute {
    endpoint: &'static str,
    image_metered: bool,
}

pub(crate) struct AttemptAdmission {
    pub(crate) input_characters: Option<i64>,
    pub(crate) lease: Option<ConcurrencyLease>,
    pub(crate) quota: Option<QuotaReservation>,
    pub(crate) budget: BudgetReservations,
    pub(crate) count: usize,
    pub(crate) charges: Option<ChargePlan>,
    pub(crate) operation: &'static str,
    pub(crate) resource_id: Option<String>,
    pub(crate) image_task_id: Option<String>,
    pub(crate) hide_chat_usage: bool,
}

pub(crate) enum UsageAdmission {
    Limited(u64),
    BudgetLimited(u64),
    AccountBudgetLimited(u64),
    Unavailable,
}

pub(crate) struct Call {
    logger: Arc<Logger>,
    provider: Arc<dyn TextProvider>,
    reported_cost_usd_ticks: Option<u64>,
    context: openrust::log::LogContext,
    attempt: Option<UsageAttempt>,
    outcome: &'static str,
    dispatch_started: bool,
    pub(crate) hide_chat_usage: bool,
    affinity: Option<(SessionAffinity, String)>,
    lease: Option<ConcurrencyLease>,
}

impl Call {
    pub(crate) fn observe_standalone_search(&mut self) {
        self.observe_resource_counter("search_requests", 1);
    }

    fn observe_resource_counter(&mut self, name: &str, count: u64) {
        let evidence = self
            .context
            .entry("resource_usage")
            .or_insert_with(|| json!({}));
        if let Some(fields) = evidence.as_object_mut() {
            fields.insert(name.into(), json!(count));
        }
    }

    pub(crate) fn observe_realtime_duration(&mut self, milliseconds: i64) {
        if let Ok(milliseconds) = u64::try_from(milliseconds) {
            self.observe_resource_counter("billable_audio_duration_ms", milliseconds);
        }
    }

    pub(crate) fn observe_realtime_text_inputs(&mut self, count: u64) {
        self.observe_resource_counter("forwarded_text_input_events", count);
    }

    pub(crate) fn observe_audio_duration(
        &mut self,
        milliseconds: i64,
        reported_model: Option<&str>,
    ) {
        self.context
            .insert("audio_duration_ms".into(), json!(milliseconds));
        if let Some(model) = reported_model {
            self.observe_field("reported_model", json!(model));
        }
    }
    pub(crate) fn attempt_id(&self) -> Option<&str> {
        self.attempt.as_ref().map(|attempt| attempt.id.as_str())
    }

    pub(crate) async fn park_background(&mut self, resource: &str, target: &str) -> bool {
        let Some(attempt) = self.attempt.take() else {
            return false;
        };
        self.outcome("background_pending");
        attempt.park_background(resource, target).await.is_ok()
    }

    pub(crate) fn defer_settlement(&mut self) {
        self.attempt = None;
    }
    pub(crate) fn observe_cache_resource(&mut self, payload: &Value, created: bool) {
        let mut evidence = serde_json::Map::new();
        for (wire, name) in [
            ("createTime", "created_at"),
            ("updateTime", "updated_at"),
            ("expireTime", "expires_at"),
        ] {
            if let Some(timestamp) = payload[wire].as_str().and_then(|value| value.parse().ok()) {
                let canonical = Date::from_utc(timestamp, DateTimezone::UTC);
                evidence.insert(
                    name.into(),
                    json!(canonical.as_date_time().timestamp().as_second()),
                );
            }
        }
        if let Some(tokens) = payload["usageMetadata"]["totalTokenCount"].as_i64()
            && tokens >= 0
        {
            evidence.insert("tokens".into(), json!(tokens));
            if created {
                self.context
                    .insert("cache_write_input_tokens".into(), json!(tokens));
            }
        }
        if !evidence.is_empty() {
            self.context
                .insert("resource_usage".into(), Value::Object(evidence));
        }
    }

    pub(crate) fn observe_buffered_images(&mut self, payload: &Value) {
        if self.context.get("image_metered").and_then(Value::as_bool) == Some(true)
            && let Some(images) = payload["data"].as_array()
        {
            self.context
                .insert("output_images".into(), json!(images.len()));
        }
    }

    pub(crate) async fn finish_batch(calls: &mut [Self], successful: bool) -> bool {
        let attempts = calls
            .iter()
            .filter_map(|call| {
                let attempt = call.attempt.clone()?;
                let mut settlement = call.settlement();
                if successful {
                    settlement.outcome = "completed";
                }
                Some((attempt, settlement))
            })
            .collect();
        if UsageAttempt::finish_many(attempts).await.is_err() {
            return false;
        }
        for call in calls {
            call.attempt = None;
            if successful {
                call.outcome("completed");
                if let Some((affinity, target)) = call.affinity.take() {
                    affinity.remember(target).await;
                }
            }
            call.release().await;
        }
        true
    }

    pub(crate) fn bind_affinity(&mut self, affinity: SessionAffinity, target: String) {
        self.affinity = Some((affinity, target));
    }

    pub(crate) async fn begin_dispatch(&mut self) -> bool {
        if let Some(attempt) = &self.attempt
            && attempt.begin_dispatch().await.is_err()
        {
            return false;
        }
        self.dispatch_started = true;
        true
    }

    pub(crate) async fn persist_observation(&mut self) -> bool {
        if let Some(attempt) = &self.attempt {
            attempt.observe(&self.settlement()).await.is_ok()
        } else {
            true
        }
    }

    fn settlement(&self) -> Settlement {
        let mut settlement =
            Settlement::from_context(self.outcome, &self.context, self.dispatch_started);
        settlement.reported_cost_usd = self.reported_cost_usd_ticks.map(Amount::from_usd_ticks);
        settlement
    }

    pub(crate) async fn complete(&mut self) -> bool {
        self.outcome("completed");
        if !self.settle().await {
            return false;
        }
        if let Some((affinity, target)) = self.affinity.take() {
            affinity.remember(target).await;
        }
        true
    }

    pub(crate) async fn settle(&mut self) -> bool {
        if let Some(attempt) = &self.attempt {
            if attempt.finish(self.settlement()).await.is_err() {
                return false;
            }
            self.attempt = None;
        }
        true
    }

    pub(crate) async fn complete_image_task(
        &mut self,
        task_id: &str,
        status: i64,
        checkpoint: Value,
    ) -> bool {
        self.outcome("completed");
        let Some(attempt) = &self.attempt else {
            return false;
        };
        if attempt
            .finish_image_task(self.settlement(), task_id, status, checkpoint)
            .await
            .is_err()
        {
            return false;
        }
        self.attempt = None;
        true
    }

    pub(crate) async fn release(&mut self) {
        if let Some(lease) = self.lease.take()
            && lease.release().await.is_err()
        {
            eprintln!("AI 网关账号槽位释放失败");
        }
    }

    pub(crate) fn outcome(&mut self, outcome: &'static str) {
        self.outcome = outcome;
    }

    pub(crate) fn status(&mut self, status: http::StatusCode) {
        self.context.insert("status".into(), json!(status.as_u16()));
    }

    pub(crate) fn observe_headers(&mut self, headers: &http::HeaderMap) {
        for name in ["x-request-id", "request-id", "x-goog-request-id"] {
            let mut values = headers.get_all(name).iter();
            if let Some(id) = values.next().and_then(|header| header.to_str().ok())
                && values.next().is_none()
                && valid_reported_identifier(id)
            {
                self.context.insert("upstream_request_id".into(), json!(id));
                break;
            }
        }
    }

    pub(crate) fn observe_final_cost(&mut self, payload: &Value) {
        if self.dispatch_started && self.outcome != "completed" {
            let usage = &payload["usage"];
            self.reported_cost_usd_ticks = self
                .provider
                .normalize_reported_usage(usage)
                .and_then(|usage| usage.cost_in_usd_ticks)
                .or(self.reported_cost_usd_ticks);
            if self.provider.supports_standalone_search() {
                let detail = &usage["server_side_tool_usage_details"];
                for (name, value) in [
                    (
                        "num_server_side_tools_used",
                        &usage["num_server_side_tools_used"],
                    ),
                    ("x_posts_fetched", &detail["x_posts_fetched"]),
                    ("x_users_fetched", &detail["x_users_fetched"]),
                    ("x_search_calls", &detail["x_search_calls"]),
                    ("document_search_calls", &detail["document_search_calls"]),
                ] {
                    if let Some(count) = value.as_u64() {
                        self.observe_resource_counter(name, count);
                    }
                }
            }
        }
    }

    pub(crate) fn observe_bedrock_error_usage(&mut self, payload: &Value) {
        // Converse 的本地转换失败仍可能带有 AWS 已确认的最终用量。
        if matches!(
            self.context
                .get("upstream_endpoint")
                .and_then(Value::as_str),
            Some("model/{modelId}/converse" | "model/{modelId}/converse-stream")
        ) && payload["usage"]["prompt_tokens"].is_u64()
            && payload["usage"]["completion_tokens"].is_u64()
        {
            self.observe_usage(payload);
            self.context
                .insert("confirmed_error_usage".into(), Value::Bool(true));
        }
    }

    pub(crate) fn observe_usage(&mut self, payload: &Value) -> bool {
        if self.outcome == "completed" {
            return false;
        }
        let mut changed = false;
        for field in ["model", "modelVersion"] {
            if let Some(model) = payload[field]
                .as_str()
                .filter(|model| valid_reported_identifier(model))
            {
                changed |= self.observe_field("reported_model", json!(model));
                break;
            }
        }
        let usage = &payload["usage"];
        let google = &payload["usageMetadata"];
        let normalized_output = self
            .provider
            .normalize_reported_usage(usage)
            .and_then(|usage| usage.completion_tokens)
            .map_or(Value::Null, |count| json!(count));
        for (metric, candidates) in [
            (
                "input_tokens",
                [
                    &usage["input_tokens"],
                    &usage["prompt_tokens"],
                    &google["promptTokenCount"],
                    &Value::Null,
                ],
            ),
            (
                "output_tokens",
                [
                    &normalized_output,
                    &usage["output_tokens"],
                    &usage["completion_tokens"],
                    &google["candidatesTokenCount"],
                ],
            ),
            (
                "cached_input_tokens",
                [
                    &usage["input_tokens_details"]["cached_tokens"],
                    &usage["prompt_tokens_details"]["cached_tokens"],
                    &usage["cache_read_input_tokens"],
                    &google["cachedContentTokenCount"],
                ],
            ),
            (
                "cache_write_input_tokens",
                [
                    &usage["input_tokens_details"]["cache_write_tokens"],
                    &usage["prompt_tokens_details"]["cache_write_tokens"],
                    &usage["cache_creation_input_tokens"],
                    &Value::Null,
                ],
            ),
            (
                "reasoning_tokens",
                [
                    &usage["output_tokens_details"]["reasoning_tokens"],
                    &usage["completion_tokens_details"]["reasoning_tokens"],
                    &usage["output_tokens_details"]["thinking_tokens"],
                    &google["thoughtsTokenCount"],
                ],
            ),
        ] {
            if let Some(count) = candidates.into_iter().find_map(Value::as_u64) {
                changed |= self.observe_field(metric, json!(count));
            }
        }
        changed
    }

    fn observe_field(&mut self, field: &str, value: Value) -> bool {
        if self.context.get(field) == Some(&value) {
            false
        } else {
            self.context.insert(field.into(), value);
            true
        }
    }
}

pub(crate) fn valid_reported_identifier(id: &str) -> bool {
    !id.is_empty() && id.len() <= 255 && id.bytes().all(|byte| byte.is_ascii_graphic())
}

impl Drop for Call {
    fn drop(&mut self) {
        if let Some(attempt) = self.attempt.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let settle = self.settlement();
            let logger = self.logger.clone();
            runtime.spawn(async move {
                if attempt.finish(settle).await.is_err() {
                    let context = [("attempt_id".into(), json!(attempt.id))]
                        .into_iter()
                        .collect();
                    let _ = logger.log(
                        openrust::log::Level::Warning,
                        "ai_gateway.usage_settlement_failed",
                        &context,
                    );
                }
            });
        }
        self.context.insert("outcome".into(), json!(self.outcome));
        if let Err(error) = self.logger.info("ai_gateway.call", &self.context) {
            eprintln!("AI 网关用量日志写入失败：{error}");
        }
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
