use std::{collections::BTreeMap, sync::Arc, time::Duration};

use openrust::{broadcasting::BroadcastChannel, http::HttpFuture, json_schema::types::ObjectType};

use serde::{Deserialize, Serialize};

use crate::{
    AgentMiddleware, AgentResponse, Ai, AiError, AiResult, Attachment, FakeTextGateway,
    FakeTextResult, Message, ProviderOptions, QueueableAgent, QueuedAgentResponse, RecordedPrompt,
    RecordedQueuedPrompt, StreamableAgentResponse, StructuredAnonymousAgent, TextGenerationOptions,
    TextModelTier, Tool, ToolChoice, agent_broadcast::StreamBroadcast,
};

fn installed_fake<A: Agent>() -> AiResult<Arc<FakeTextGateway>> {
    Ai::manager()?
        .text_fake::<A>()
        .ok_or(AiError::FakeNotInstalled)
}

#[derive(Clone, Copy, Default)]
pub struct PromptOptions<'a> {
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
    pub timeout: Option<Duration>,
}

/// Agent 按声明顺序尝试的具名连接及可选模型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderTarget {
    pub provider: String,
    pub model: Option<String>,
}

impl ProviderTarget {
    pub fn new(provider: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            model: None,
        }
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }
}

/// 应用可实现此契约，或用 `agent` 构造匿名 Agent。
pub trait Agent: Send + Sync + 'static {
    fn instructions(&self) -> &str;

    fn provider(&self) -> Option<&str> {
        None
    }

    fn providers(&self) -> &[ProviderTarget] {
        &[]
    }

    fn model(&self) -> Option<&str> {
        None
    }

    fn model_tier(&self) -> TextModelTier {
        TextModelTier::Default
    }

    fn generation_options(&self) -> TextGenerationOptions {
        TextGenerationOptions::default()
    }

    fn provider_options(&self, _provider: &str) -> ProviderOptions {
        ProviderOptions::new()
    }

    fn messages(&self) -> &[Message] {
        &[]
    }

    fn attachments(&self) -> &[Attachment] {
        &[]
    }

    fn tool_choice(&self) -> Option<ToolChoice> {
        None
    }

    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        Vec::new()
    }

    /// 选择整次调用使用的工具，包含已装配的技能加载工具。
    fn resolve_tools(&self, declared: Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> {
        declared
    }

    fn skills(&self) -> Vec<crate::SkillSource> {
        Vec::new()
    }

    fn middleware(&self) -> Vec<Arc<dyn AgentMiddleware>> {
        Vec::new()
    }

    fn max_steps(&self) -> Option<usize> {
        None
    }

    fn fake(responses: impl IntoIterator<Item = String>) -> AiResult<Arc<FakeTextGateway>>
    where
        Self: Sized,
    {
        Ai::fake::<Self>(responses)
    }

    fn fake_with(
        resolve: impl Fn(&RecordedPrompt) -> AiResult<FakeTextResult> + Send + Sync + 'static,
    ) -> AiResult<Arc<FakeTextGateway>>
    where
        Self: Sized,
    {
        Ai::fake_with::<Self>(resolve)
    }

    fn fake_responses(
        responses: impl IntoIterator<Item = FakeTextResult>,
    ) -> AiResult<Arc<FakeTextGateway>>
    where
        Self: Sized,
    {
        Ai::fake_responses::<Self>(responses)
    }

    fn is_faked() -> AiResult<bool>
    where
        Self: Sized,
    {
        Ok(Ai::manager()?.text_fake::<Self>().is_some())
    }

    #[track_caller]
    fn assert_prompted(predicate: impl Fn(&RecordedPrompt) -> bool) -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_prompted(predicate);
        Ok(())
    }

    #[track_caller]
    fn assert_not_prompted(predicate: impl Fn(&RecordedPrompt) -> bool) -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_not_prompted(predicate);
        Ok(())
    }

    #[track_caller]
    fn assert_prompted_times(count: usize) -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_prompted_times(count);
        Ok(())
    }

    #[track_caller]
    fn assert_never_prompted() -> AiResult<()>
    where
        Self: Sized,
    {
        Self::assert_prompted_times(0)
    }

    #[track_caller]
    fn assert_queued(predicate: impl Fn(&RecordedQueuedPrompt) -> bool) -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_queued(predicate);
        Ok(())
    }

    #[track_caller]
    fn assert_not_queued(predicate: impl Fn(&RecordedQueuedPrompt) -> bool) -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_not_queued(predicate);
        Ok(())
    }

    #[track_caller]
    fn assert_never_queued() -> AiResult<()>
    where
        Self: Sized,
    {
        installed_fake::<Self>()?.assert_never_queued();
        Ok(())
    }

    fn prompt<'a>(&'a self, prompt: &'a str) -> HttpFuture<'a, AiResult<AgentResponse>>
    where
        Self: Sized,
    {
        self.prompt_with(prompt, PromptOptions::default())
    }

    fn prompt_with<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>>
    where
        Self: Sized,
    {
        Box::pin(async move { Ai::manager()?.prompt(self, prompt, options).await })
    }
    fn queue(&self, prompt: impl Into<String>) -> QueuedAgentResponse<'_, Self>
    where
        Self: QueueableAgent,
    {
        self.queue_with(prompt, PromptOptions::default())
    }

    fn queue_with(
        &self,
        prompt: impl Into<String>,
        options: PromptOptions<'_>,
    ) -> QueuedAgentResponse<'_, Self>
    where
        Self: QueueableAgent,
    {
        QueuedAgentResponse::new(self, prompt, options)
    }

    fn without_broadcasting(&self) -> &'static [&'static str] {
        &[]
    }

    fn broadcast<'a>(
        &'a self,
        prompt: &'a str,
        channels: impl IntoIterator<Item = BroadcastChannel>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        self.broadcast_with(prompt, channels, PromptOptions::default(), false)
    }

    fn broadcast_now<'a>(
        &'a self,
        prompt: &'a str,
        channels: impl IntoIterator<Item = BroadcastChannel>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        self.broadcast_with(prompt, channels, PromptOptions::default(), true)
    }

    fn broadcast_with<'a>(
        &'a self,
        prompt: &'a str,
        channels: impl IntoIterator<Item = BroadcastChannel>,
        options: PromptOptions<'a>,
        immediate: bool,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        let broadcast = StreamBroadcast {
            channels: channels.into_iter().collect(),
            excluded: self.without_broadcasting(),
            immediate,
        };
        Box::pin(async move {
            broadcast.validate()?;
            self.stream_with(prompt, options)
                .await?
                .broadcasting(broadcast)
        })
    }

    fn broadcast_on_queue(
        &self,
        prompt: impl Into<String>,
        channels: impl IntoIterator<Item = BroadcastChannel>,
    ) -> QueuedAgentResponse<'_, Self>
    where
        Self: QueueableAgent,
    {
        self.broadcast_on_queue_with(prompt, channels, PromptOptions::default())
    }

    fn broadcast_on_queue_with(
        &self,
        prompt: impl Into<String>,
        channels: impl IntoIterator<Item = BroadcastChannel>,
        options: PromptOptions<'_>,
    ) -> QueuedAgentResponse<'_, Self>
    where
        Self: QueueableAgent,
    {
        self.queue_with(prompt, options)
            .broadcasting(channels.into_iter().collect())
    }

    fn stream<'a>(&'a self, prompt: &'a str) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        self.stream_with(prompt, PromptOptions::default())
    }

    fn stream_with<'a>(
        &'a self,
        prompt: &'a str,
        options: PromptOptions<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>>
    where
        Self: Sized,
    {
        Box::pin(async move { Ai::manager()?.stream(self, prompt, options).await })
    }
}

type ToolResolver = dyn Fn(Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> + Send + Sync;

pub struct AnonymousAgent {
    state: AnonymousAgentState,
    attachments: Vec<Attachment>,
    tools: Vec<Arc<dyn Tool>>,
    tool_resolver: Option<Arc<ToolResolver>>,
    skills: Vec<crate::SkillSource>,
    middleware: Vec<Arc<dyn AgentMiddleware>>,
}

#[derive(Serialize, Deserialize)]
struct AnonymousAgentState {
    instructions: String,
    providers: Vec<ProviderTarget>,
    model_tier: TextModelTier,
    options: TextGenerationOptions,
    provider_options: BTreeMap<String, ProviderOptions>,
    messages: Vec<Message>,
    tool_choice: Option<ToolChoice>,
    max_steps: Option<usize>,
}

pub fn agent(instructions: impl Into<String>) -> AnonymousAgent {
    AnonymousAgent::from_state(AnonymousAgentState {
        instructions: instructions.into(),
        providers: Vec::new(),
        model_tier: TextModelTier::Default,
        options: TextGenerationOptions::default(),
        provider_options: BTreeMap::new(),
        messages: Vec::new(),
        tool_choice: None,
        max_steps: None,
    })
}

impl Serialize for AnonymousAgent {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !self.attachments.is_empty()
            || self
                .state
                .messages
                .iter()
                .any(|message| !message.attachments.is_empty())
        {
            return Err(serde::ser::Error::custom("匿名 Agent 的附件需要单独归档"));
        }
        self.serialize_queued_state(serializer)
    }
}

impl AnonymousAgent {
    pub(crate) fn serialize_queued_state<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if !self.tools.is_empty()
            || self.tool_resolver.is_some()
            || !self.skills.is_empty()
            || !self.middleware.is_empty()
            || self
                .state
                .messages
                .iter()
                .any(|message| message.provider_replay.is_some())
        {
            return Err(serde::ser::Error::custom(
                "匿名 Agent 含有无法写入队列的运行时状态",
            ));
        }
        self.state
            .options
            .validate()
            .map_err(serde::ser::Error::custom)?;
        self.state.serialize(serializer)
    }

    pub(crate) async fn restore_queued_attachments(
        &mut self,
        record: &str,
        archive: &crate::messages::PromptAttachmentArchive,
    ) -> AiResult<()> {
        archive
            .restore_parts(record, &mut self.attachments, &mut self.state.messages)
            .await
    }
}

impl<'de> Deserialize<'de> for AnonymousAgent {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        AnonymousAgentState::deserialize(deserializer).map(Self::from_state)
    }
}

impl AnonymousAgent {
    fn from_state(state: AnonymousAgentState) -> Self {
        Self {
            state,
            attachments: Vec::new(),
            tools: Vec::new(),
            tool_resolver: None,
            skills: Vec::new(),
            middleware: Vec::new(),
        }
    }

    pub fn with_providers(mut self, providers: impl IntoIterator<Item = ProviderTarget>) -> Self {
        self.state.providers = providers.into_iter().collect();
        self
    }

    pub fn with_model_tier(mut self, tier: TextModelTier) -> Self {
        self.state.model_tier = tier;
        self
    }

    pub fn with_generation_options(mut self, options: TextGenerationOptions) -> Self {
        self.state.options = options;
        self
    }

    pub fn with_tool_choice(mut self, choice: ToolChoice) -> Self {
        self.state.tool_choice = Some(choice);
        self
    }

    pub fn with_provider_options(
        mut self,
        provider: impl Into<String>,
        options: ProviderOptions,
    ) -> Self {
        self.state.provider_options.insert(provider.into(), options);
        self
    }

    pub fn with_tools(mut self, tools: Vec<Arc<dyn Tool>>) -> Self {
        self.tools = tools;
        self.tool_resolver = None;
        self
    }

    pub fn with_tool_resolver(
        mut self,
        resolve: impl Fn(Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> + Send + Sync + 'static,
    ) -> Self {
        self.tool_resolver = Some(Arc::new(resolve));
        self
    }

    pub fn with_skills(
        mut self,
        skills: impl IntoIterator<Item = impl Into<crate::SkillSource>>,
    ) -> Self {
        self.skills = skills.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_middleware(mut self, middleware: Vec<Arc<dyn AgentMiddleware>>) -> Self {
        self.middleware = middleware;
        self
    }

    pub fn with_max_steps(mut self, steps: usize) -> Self {
        self.state.max_steps = Some(steps);
        self
    }

    pub fn with_schema(self, schema: ObjectType) -> StructuredAnonymousAgent {
        StructuredAnonymousAgent::new(self, schema)
    }

    pub fn with_attachments(
        mut self,
        attachments: impl IntoIterator<Item = impl Into<Attachment>>,
    ) -> Self {
        self.attachments = attachments.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_messages(mut self, messages: impl IntoIterator<Item = Message>) -> Self {
        self.state.messages = messages.into_iter().collect();
        self
    }
}

impl Agent for AnonymousAgent {
    fn instructions(&self) -> &str {
        &self.state.instructions
    }

    fn providers(&self) -> &[ProviderTarget] {
        &self.state.providers
    }

    fn model_tier(&self) -> TextModelTier {
        self.state.model_tier
    }

    fn generation_options(&self) -> TextGenerationOptions {
        self.state.options
    }

    fn provider_options(&self, provider: &str) -> ProviderOptions {
        self.state
            .provider_options
            .get(provider)
            .cloned()
            .unwrap_or_default()
    }

    fn messages(&self) -> &[Message] {
        &self.state.messages
    }
    fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }

    fn tool_choice(&self) -> Option<ToolChoice> {
        self.state.tool_choice.clone()
    }

    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        self.tools.clone()
    }

    fn resolve_tools(&self, declared: Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> {
        match &self.tool_resolver {
            Some(resolve) => resolve(declared),
            None => declared,
        }
    }

    fn skills(&self) -> Vec<crate::SkillSource> {
        self.skills.clone()
    }

    fn middleware(&self) -> Vec<Arc<dyn AgentMiddleware>> {
        self.middleware.clone()
    }

    fn max_steps(&self) -> Option<usize> {
        self.state.max_steps
    }
}
