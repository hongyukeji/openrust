use std::{collections::HashSet, fmt, sync::Arc, time::Duration};

use async_openai::types::{
    chat::{
        ChatCompletionMessageToolCall, ChatCompletionMessageToolCalls,
        ChatCompletionRequestAssistantMessage, ChatCompletionRequestAssistantMessageContent,
        ChatCompletionRequestMessage, ChatCompletionRequestMessageContentPartFile,
        ChatCompletionRequestMessageContentPartImage, ChatCompletionRequestMessageContentPartText,
        ChatCompletionRequestSystemMessage, ChatCompletionRequestSystemMessageContent,
        ChatCompletionRequestToolMessage, ChatCompletionRequestToolMessageContent,
        ChatCompletionRequestUserMessage, ChatCompletionRequestUserMessageContent,
        ChatCompletionRequestUserMessageContentPart, ChatCompletionStreamOptions,
        CreateChatCompletionRequest, FileObject, FunctionCall, ImageUrl, ResponseFormat,
        ResponseFormatJsonSchema,
    },
    responses::{
        CreateResponse, EasyInputContent, EasyInputMessage, FunctionCallOutput,
        FunctionCallOutputItemParam, FunctionToolCall, InputContent, InputFileContent,
        InputImageContent, InputItem, InputParam, InputTextContent, Item, ResponseTextParam, Role,
        TextResponseFormatConfiguration,
    },
};
use openrust::{
    config::Environment,
    http::{
        HttpFuture,
        client::{self, Factory, Part, Response, WebSocket, WebSocketConfig},
    },
    support::Str,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AgentPrompt, AiError, AiResult, Attachment, EmbeddingProvider, FinishReason, MessageRole,
    ModelCatalog, ProviderOptions, ProviderTool, RerankingProvider, Step, StepEventStream,
    StepResponse, StepTextGateway, StreamableAgentResponse, StructuredOutput,
    TextGenerationOptions, ToolCall, ToolChoice, ToolDefinition, ToolResult, ToolStep, UrlCitation,
    Usage,
    audio::{AudioProvider, MistralAudioProvider, OpenAiAudioProvider},
    classification::{
        ClassificationProvider, DecisionsProtocol, HttpDecisionsProvider,
        OpenAiClassificationProvider,
    },
    connection::{Authorization, Connection},
    embeddings::OpenAiEmbeddingProvider,
    files::{FileProvider, OpenAiFileProvider, WorkspaceFileProtocol, WorkspaceFileProvider},
    image::{ImageProvider, OpenAiImageProvider},
    models::ListedModel,
    provider_options::apply_provider_options,
    reranking::{HttpRerankingProvider, RerankingProtocol},
    stores::StoreProvider,
    transcription::{HttpTranscriptionProvider, TranscriptionProtocol, TranscriptionProvider},
    usage::OpenAiUsage,
    xai::{self, XaiAudioProvider, XaiImageProvider},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentResponse {
    pub text: String,
    pub reasoning: String,
    pub usage: Usage,
    pub provider: String,
    pub model: String,
    pub citations: Vec<UrlCitation>,
    pub tool_calls: Vec<ToolCall>,
    pub tool_results: Vec<ToolResult>,
    pub steps: Vec<Step>,
}

impl fmt::Display for AgentResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.text)
    }
}

/// 模型响应的来源连接、模型以及引文。
#[derive(Debug, Serialize)]
pub struct Meta<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub citations: &'a [UrlCitation],
}

impl AgentResponse {
    pub fn new(
        text: impl Into<String>,
        usage: Usage,
        provider: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            reasoning: String::new(),
            usage,
            provider: provider.into(),
            model: model.into(),
            citations: Vec::new(),
            tool_calls: Vec::new(),
            tool_results: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// 构造可交给文本替身的响应，携带公开推理摘要和可选的回答文本。
    pub fn fake_with_reasoning(reasoning: impl Into<String>, text: impl Into<String>) -> Self {
        let mut response = Self::new(text, Usage::default(), "", "");
        response.reasoning = reasoning.into();
        response
    }

    pub fn meta(&self) -> Meta<'_> {
        Meta {
            provider: &self.provider,
            model: &self.model,
            citations: &self.citations,
        }
    }

    /// 立即对当前响应执行一次回调，并返回该响应。
    pub fn then(self, callback: impl FnOnce(&Self)) -> Self {
        callback(&self);
        self
    }

    pub(crate) fn with_step(mut self, finish_reason: FinishReason) -> Self {
        self.steps.push(self.public_step(finish_reason));
        self
    }

    pub(crate) fn into_completed_steps(mut self) -> Option<Self> {
        let (first, remaining) = self.steps.split_first()?;
        let last = remaining.last().unwrap_or(first);
        self.provider.clone_from(&last.provider);
        self.model.clone_from(&last.model);
        self.text.clone_from(&last.text);
        self.reasoning.clone_from(&last.reasoning);
        self.citations.clone_from(&last.citations);
        self.usage = remaining.iter().fold(first.usage.clone(), |usage, step| {
            step.usage.clone().combine(&usage)
        });
        self.tool_calls = self
            .steps
            .iter()
            .flat_map(|step| step.tool_calls.iter().cloned())
            .collect();
        self.tool_results = self
            .steps
            .iter()
            .flat_map(|step| step.tool_results.iter().cloned())
            .collect();
        Some(self)
    }

    pub(crate) fn into_completed_tool_steps(mut self) -> Option<Self> {
        let last_tool_step = self
            .steps
            .iter()
            .rposition(|step| !step.tool_results.is_empty())?;
        self.steps.truncate(last_tool_step + 1);
        self.into_completed_steps()
    }

    pub(crate) fn public_step(&self, finish_reason: FinishReason) -> Step {
        Step {
            text: self.text.clone(),
            tool_calls: self.tool_calls.clone(),
            tool_results: self.tool_results.clone(),
            provider_tool_results: Vec::new(),
            finish_reason,
            usage: self.usage.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            citations: self.citations.clone(),
            reasoning: self.reasoning.clone(),
            provider_replay: None,
        }
    }
}

#[derive(Clone)]
pub struct TextPrompt<'a> {
    pub instructions: &'a str,
    pub prompt: &'a str,
    pub model: &'a str,
    pub timeout: Option<Duration>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TextModelTier {
    #[default]
    Default,
    Cheapest,
    Smartest,
}

pub trait TextProvider: Send + Sync {
    /// 撤销当前具名连接的 OAuth 刷新授权。
    fn revoke_oauth_refresh_token(&self) -> HttpFuture<'_, AiResult<()>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn name(&self) -> &str;
    fn default_text_model(&self) -> AiResult<&str>;

    fn text_model(&self, _tier: TextModelTier) -> AiResult<&str> {
        self.default_text_model()
    }

    fn generate_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>>;

    fn stream_text<'a>(
        &'a self,
        _prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        Box::pin(async { Err(AiError::StreamingNotSupported) })
    }

    fn generate<'a>(&'a self, prompt: AgentPrompt<'a>) -> HttpFuture<'a, AiResult<AgentResponse>> {
        if prompt.structured_output.is_some() {
            return Box::pin(async { Err(AiError::StructuredOutputNotSupported) });
        }
        if !prompt.attachments.is_empty() {
            return Box::pin(async { Err(AiError::AttachmentsNotSupported) });
        }
        if prompt.options != TextGenerationOptions::default() {
            return Box::pin(async { Err(AiError::GenerationOptionsNotSupported) });
        }
        if prompt
            .provider_options
            .is_some_and(|options| !options.is_empty())
        {
            return Box::pin(async { Err(AiError::ProviderOptionsNotSupported) });
        }
        if prompt.messages.is_empty() {
            self.generate_text(prompt.text)
        } else {
            Box::pin(async { Err(AiError::MessagesNotSupported) })
        }
    }

    fn stream<'a>(
        &'a self,
        prompt: AgentPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        if prompt.structured_output.is_some() {
            return Box::pin(async { Err(AiError::StructuredOutputNotSupported) });
        }
        if !prompt.attachments.is_empty() {
            return Box::pin(async { Err(AiError::AttachmentsNotSupported) });
        }
        if prompt.options != TextGenerationOptions::default() {
            return Box::pin(async { Err(AiError::GenerationOptionsNotSupported) });
        }
        if prompt
            .provider_options
            .is_some_and(|options| !options.is_empty())
        {
            return Box::pin(async { Err(AiError::ProviderOptionsNotSupported) });
        }
        if prompt.messages.is_empty() {
            self.stream_text(prompt.text)
        } else {
            Box::pin(async { Err(AiError::MessagesNotSupported) })
        }
    }

    /// 返回具名连接可转发的原生 Responses 服务端工具类型。
    fn supports_responses_server_tool(&self, kind: &str) -> bool {
        self.supports_endpoint(TextEndpoint::Responses)
            && matches!(kind, "web_search" | "web_search_preview")
    }

    /// 是否可以通过原生 Responses 承载独立搜索协议。
    fn supports_standalone_search(&self) -> bool {
        false
    }

    /// 执行独立的 Codex 搜索请求，使用具名连接的凭证。
    fn relay_alpha_search(
        &self,
        _body: Value,
        _query: Option<String>,
        _metadata: Option<http::HeaderValue>,
        _session: Option<String>,
    ) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn alpha_search_endpoint(&self) -> Option<TextEndpoint> {
        self.supports_endpoint(TextEndpoint::AlphaSearch)
            .then_some(TextEndpoint::AlphaSearch)
    }

    fn supports_response_state(&self) -> bool {
        false
    }

    fn supports_background_responses(&self) -> bool {
        self.supports_response_state()
    }

    fn supports_responses_websocket(&self) -> bool {
        self.supports_response_state()
    }

    /// 经当前具名连接建立原生 Responses WebSocket。
    fn connect_responses_websocket(&self) -> HttpFuture<'_, AiResult<WebSocket>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn response_resource<'a>(
        &'a self,
        _id: &'a str,
        _delete: bool,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn cancel_response<'a>(&'a self, _id: &'a str) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn stream_response_resource<'a>(
        &'a self,
        _id: &'a str,
        _starting_after: Option<u64>,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn response_input_items<'a>(
        &'a self,
        _id: &'a str,
        _query: &'a [(String, String)],
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    /// 按供应商语义读取原生响应的用量对象。默认使用端点的标准计数。
    fn normalize_reported_usage(&self, _usage: &Value) -> Option<Usage> {
        None
    }

    fn models(&self) -> HttpFuture<'_, ModelCatalog> {
        Box::pin(async {
            ModelCatalog::merge(Err(AiError::ModelsNotSupported), std::iter::empty())
        })
    }

    fn step_text_gateway(&self) -> Option<&dyn StepTextGateway> {
        None
    }

    fn embedding_provider(&self) -> Option<Arc<dyn EmbeddingProvider>> {
        None
    }

    fn audio_provider(&self) -> Option<Arc<dyn AudioProvider>> {
        None
    }

    fn transcription_provider(&self) -> Option<Arc<dyn TranscriptionProvider>> {
        None
    }

    fn image_provider(&self) -> Option<Arc<dyn ImageProvider>> {
        None
    }

    fn file_provider(&self) -> Option<Arc<dyn FileProvider>> {
        None
    }

    fn store_provider(&self) -> Option<Arc<dyn StoreProvider>> {
        None
    }

    fn classification_provider(&self) -> Option<Arc<dyn ClassificationProvider>> {
        None
    }

    fn reranking_provider(&self) -> Option<Arc<dyn RerankingProvider>> {
        None
    }

    fn gemini_cache_gateway(&self) -> Option<&dyn crate::GeminiCacheGateway> {
        None
    }

    fn gemini_batch_gateway(&self) -> Option<&dyn crate::GeminiBatchGateway> {
        None
    }

    fn vertex_batch_provider(&self) -> Option<&crate::VertexBatchProvider> {
        None
    }

    fn xai_custom_voice_gateway(&self) -> Option<&dyn crate::XaiCustomVoiceGateway> {
        None
    }

    fn xai_video_gateway(&self) -> Option<&dyn crate::XaiVideoGateway> {
        None
    }

    fn ark_video_gateway(&self) -> Option<&dyn crate::ArkVideoGateway> {
        None
    }

    fn live_gateway(&self) -> Option<&dyn crate::LiveGateway> {
        None
    }

    fn xai_realtime_gateway(&self) -> Option<&dyn crate::XaiRealtimeGateway> {
        None
    }

    fn supports_endpoint(&self, _endpoint: TextEndpoint) -> bool {
        false
    }

    fn relay_endpoint_name(&self, endpoint: TextEndpoint) -> &'static str {
        endpoint.path()
    }

    fn relay_operation(&self, endpoint: TextEndpoint, _body: &Value) -> &'static str {
        self.relay_endpoint_name(endpoint)
    }

    /// 供应商使用非标准 HTTP 状态报告容量不足。
    fn relay_capacity_exceeded(&self, _status: u16) -> bool {
        false
    }

    /// 识别供应商通过非标准状态报告的余额不足。
    fn relay_insufficient_credits(&self, _endpoint: TextEndpoint, _response: &Response) -> bool {
        false
    }

    /// 识别供应商通过非标准状态报告的凭证拒绝。
    fn relay_rejects_credential(&self, _response: &Response) -> bool {
        false
    }

    /// 计数操作经供应商确认免费时，允许网关跳过货币预算预占。
    fn relay_count_is_free(&self, _endpoint: TextEndpoint) -> bool {
        false
    }

    /// 此计数仅覆盖文本输入，具体支持范围由驱动校验。
    fn relay_count_is_text_only(&self, _endpoint: TextEndpoint) -> bool {
        false
    }

    fn relay_count_scope(&self, endpoint: TextEndpoint, _body: &Value) -> Option<&'static str> {
        self.relay_count_is_text_only(endpoint)
            .then_some("text-only")
    }

    /// 是否必须在协议转换前拒绝多条消息或多个内容块。
    fn relay_count_requires_single_text_block(&self, endpoint: TextEndpoint) -> bool {
        self.relay_count_is_text_only(endpoint)
    }

    /// 原生计数可接收已转换的内联媒体输入。
    fn supports_inline_media_count(&self, _endpoint: TextEndpoint) -> bool {
        false
    }

    /// 返回网关是否应隐藏驱动为内部计量生成的 Chat 用量帧。
    fn hide_chat_relay_usage(&self, _body: &Value) -> bool {
        false
    }

    fn supports_chat_reasoning_replay(&self) -> bool {
        false
    }

    /// 此普通 JSON 路径以已验证的 data 图片条目作为计量证据。
    fn relay_meters_images(&self, _endpoint: TextEndpoint) -> bool {
        false
    }

    fn relay_image_price_tier(&self, _body: &Value) -> Option<String> {
        None
    }

    /// 在预占和记录出站尝试前检查协议转换能否保留调用语义。
    fn relay_request_error(&self, _endpoint: TextEndpoint, _body: &Value) -> Option<&'static str> {
        None
    }

    /// 使用网关提供的已鉴权请求范围检查私有协议状态。
    fn scoped_relay_request_error(
        &self,
        endpoint: TextEndpoint,
        body: &Value,
        _scope: Option<&str>,
    ) -> Option<&'static str> {
        if endpoint == TextEndpoint::ChatCompletions
            && body["messages"].as_array().is_some_and(|messages| {
                messages
                    .iter()
                    .any(|message| message.get(crate::CHAT_REASONING_REPLAY).is_some())
            })
        {
            return Some("当前连接不支持该签名推理状态");
        }
        self.relay_request_error(endpoint, body)
    }

    fn validate_scoped_relay<'a>(
        &'a self,
        endpoint: TextEndpoint,
        body: &'a Value,
        scope: Option<&'a str>,
    ) -> HttpFuture<'a, Result<(), &'static str>> {
        Box::pin(async move {
            self.scoped_relay_request_error(endpoint, body, scope)
                .map_or(Ok(()), Err)
        })
    }

    /// 将一个向量请求拆成需要各自登记的一组原生调用。
    fn split_embedding_relay(&self, _body: &Value) -> Result<Option<Vec<Value>>, &'static str> {
        Ok(None)
    }

    /// 向已配置的协议连接发送 JSON。调用方负责入站鉴权和模型授权。
    fn relay(&self, _endpoint: TextEndpoint, _body: Value) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn scoped_relay(
        &self,
        endpoint: TextEndpoint,
        body: Value,
        _scope: Option<String>,
    ) -> HttpFuture<'_, AiResult<Response>> {
        self.relay(endpoint, body)
    }

    fn relay_multipart(
        &self,
        _endpoint: TextEndpoint,
        _body: Value,
        _parts: Vec<(String, Part)>,
    ) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEndpoint {
    ChatCompletions,
    Responses,
    CountResponseTokens,
    CompactResponses,
    Messages,
    CountMessageTokens,
    Embeddings,
    ImagesGenerations,
    ImagesEdits,
    XaiTextToSpeech,
    XaiSpeechToText,
    XaiRealtime,
    XaiWebSearch,
    XaiXSearch,
    SystemOne,
    AlphaSearch,
    Live,
    GeminiGenerateContent,
    GeminiStreamGenerateContent,
    GeminiCountTokens,
    GeminiEmbedContent,
    GeminiBatchEmbedContents,
    GeminiBatchGenerateContent,
    GeminiAsyncBatchEmbedContent,
}

impl TextEndpoint {
    pub fn path(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat/completions",
            Self::Responses => "responses",
            Self::CountResponseTokens => "responses/input_tokens",
            Self::CompactResponses => "responses/compact",
            Self::Messages => "messages",
            Self::CountMessageTokens => "messages/count_tokens",
            Self::Embeddings => "embeddings",
            Self::ImagesGenerations => "images/generations",
            Self::ImagesEdits => "images/edits",
            Self::XaiTextToSpeech => "tts",
            Self::XaiSpeechToText => "stt",
            Self::XaiRealtime => "realtime",
            Self::XaiWebSearch => "web_search",
            Self::XaiXSearch => "x_search",
            Self::SystemOne => "systemone",
            Self::AlphaSearch => "alpha/search",
            Self::Live => "live",
            Self::GeminiGenerateContent => "generateContent",
            Self::GeminiStreamGenerateContent => "streamGenerateContent",
            Self::GeminiCountTokens => "countTokens",
            Self::GeminiEmbedContent => "embedContent",
            Self::GeminiBatchEmbedContents => "batchEmbedContents",
            Self::GeminiBatchGenerateContent => "batchGenerateContent",
            Self::GeminiAsyncBatchEmbedContent => "asyncBatchEmbedContent",
        }
    }

    pub const fn is_gemini_embedding(self) -> bool {
        matches!(
            self,
            Self::GeminiEmbedContent | Self::GeminiBatchEmbedContents
        )
    }

    pub const fn is_embedding(self) -> bool {
        matches!(self, Self::Embeddings | Self::GeminiAsyncBatchEmbedContent)
            || self.is_gemini_embedding()
    }

    pub const fn is_gemini_batch(self) -> bool {
        matches!(
            self,
            Self::GeminiBatchGenerateContent | Self::GeminiAsyncBatchEmbedContent
        )
    }

    pub const fn is_image(self) -> bool {
        matches!(self, Self::ImagesGenerations | Self::ImagesEdits)
    }

    pub const fn is_counting(self) -> bool {
        matches!(
            self,
            Self::CountResponseTokens | Self::CountMessageTokens | Self::GeminiCountTokens
        )
    }

    pub const fn is_xai_voice(self) -> bool {
        matches!(
            self,
            Self::XaiTextToSpeech | Self::XaiSpeechToText | Self::XaiRealtime
        )
    }

    pub const fn is_xai_search(self) -> bool {
        matches!(self, Self::XaiWebSearch | Self::XaiXSearch)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum OpenAiProtocol {
    ChatCompletions,
    Mistral,
    Groq,
    Responses,
    Xai,
}

impl OpenAiProtocol {
    pub(crate) fn rejects_credential(self, response: &Response) -> bool {
        matches!(self, Self::Xai)
            && response.status() == http::StatusCode::BAD_REQUEST
            && response.json::<Value>().is_ok_and(|body| {
                body["error"]
                    .as_str()
                    .is_some_and(|error| error.starts_with("Incorrect API key"))
            })
    }

    fn endpoint(self) -> TextEndpoint {
        match self {
            Self::ChatCompletions | Self::Mistral | Self::Groq => TextEndpoint::ChatCompletions,
            Self::Responses | Self::Xai => TextEndpoint::Responses,
        }
    }
}

pub(crate) struct OpenAiTextProvider {
    protocol: OpenAiProtocol,
    connection: Arc<Connection>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConversationTokenizer {
    Kimi,
    Glm,
    DashScope,
}

impl ConversationTokenizer {
    fn path(self) -> &'static str {
        match self {
            Self::Kimi => "tokenizers/estimate-token-count",
            Self::Glm | Self::DashScope => "tokenizer",
        }
    }
}

impl OpenAiTextProvider {
    fn conversation_tokenizer(&self, endpoint: TextEndpoint) -> Option<ConversationTokenizer> {
        if endpoint != TextEndpoint::CountResponseTokens
            || !matches!(self.protocol, OpenAiProtocol::ChatCompletions)
        {
            return None;
        }
        if self.connection.kimi_token_estimation() {
            Some(ConversationTokenizer::Kimi)
        } else if self.connection.glm_tokenizer() {
            Some(ConversationTokenizer::Glm)
        } else {
            self.connection
                .dashscope_tokenizer_url()
                .map(|_| ConversationTokenizer::DashScope)
        }
    }

    pub(crate) fn new(
        protocol: OpenAiProtocol,
        config: Value,
        environment: Arc<Environment>,
        http: Arc<Factory>,
    ) -> AiResult<Self> {
        let authorization = match config.get("auth") {
            None | Some(Value::Null) => Authorization::Bearer,
            Some(value) if value == "bearer" => Authorization::Bearer,
            Some(value) if value == "api-key" => Authorization::ApiKey,
            _ => return Err(AiError::InvalidConfiguration("providers.<name>.auth")),
        };
        Ok(Self {
            protocol,
            connection: Arc::new(Connection::new(config, environment, http, authorization)?),
        })
    }

    async fn list_models(&self) -> AiResult<Vec<ListedModel>> {
        #[derive(Deserialize)]
        struct ModelResponse {
            data: Vec<ListedModel>,
        }

        let response = validate(self.connection.request(None)?.get("models").await)?;
        let response: ModelResponse = response.json().map_err(|_| AiError::InvalidResponse)?;
        Ok(response.data)
    }

    fn chat_user_message(
        &self,
        text: &str,
        attachments: &[Attachment],
    ) -> AiResult<ChatCompletionRequestMessage> {
        let content = if attachments.is_empty() {
            ChatCompletionRequestUserMessageContent::Text(text.into())
        } else {
            use ChatCompletionRequestUserMessageContentPart::{File, ImageUrl as ImagePart, Text};
            let mut parts = Vec::new();
            if !text.trim().is_empty() {
                parts.push(Text(ChatCompletionRequestMessageContentPartText {
                    text: text.into(),
                    ..Default::default()
                }));
            }
            for attachment in attachments {
                parts.push(match attachment {
                    Attachment::Image(image) => {
                        ImagePart(ChatCompletionRequestMessageContentPartImage {
                            image_url: ImageUrl {
                                url: image.data_url(),
                                detail: None,
                            },
                            ..Default::default()
                        })
                    }
                    Attachment::Document(document)
                        if (document.is_pdf()
                            && !matches!(self.protocol, OpenAiProtocol::Groq))
                            || matches!(self.protocol, OpenAiProtocol::Mistral) =>
                    {
                        File(ChatCompletionRequestMessageContentPartFile {
                            file: FileObject {
                                filename: Some(document.filename().into()),
                                file_data: Some(document.data_url()),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                    }
                    Attachment::Document(_) | Attachment::ProviderFile(_) => {
                        return Err(AiError::AttachmentsNotSupported);
                    }
                });
            }
            ChatCompletionRequestUserMessageContent::Array(parts)
        };
        Ok(ChatCompletionRequestMessage::User(
            ChatCompletionRequestUserMessage {
                content,
                name: None,
            },
        ))
    }

    // OpenAI 兼容驱动沿用 Chat 兼容端点的 max_tokens 契约。
    #[allow(deprecated)]
    fn chat_body(
        &self,
        prompt: &AgentPrompt<'_>,
        stream: bool,
    ) -> AiResult<CreateChatCompletionRequest> {
        let mut messages = Vec::new();
        if !prompt.text.instructions.is_empty() {
            messages.push(ChatCompletionRequestMessage::System(
                ChatCompletionRequestSystemMessage {
                    content: ChatCompletionRequestSystemMessageContent::Text(
                        prompt.text.instructions.into(),
                    ),
                    name: None,
                },
            ));
        }
        for message in prompt.messages {
            match message.role {
                MessageRole::User => {
                    messages.push(self.chat_user_message(&message.content, &message.attachments)?);
                }
                MessageRole::Assistant => {
                    let tools: Vec<_> = message
                        .tool_calls
                        .iter()
                        .map(|call| {
                            ChatCompletionMessageToolCalls::Function(
                                ChatCompletionMessageToolCall {
                                    id: call.wire_id().to_owned(),
                                    function: FunctionCall {
                                        name: call.name.clone(),
                                        arguments: Value::Object(call.arguments.clone())
                                            .to_string(),
                                    },
                                },
                            )
                        })
                        .collect();
                    messages.push(ChatCompletionRequestMessage::Assistant(
                        ChatCompletionRequestAssistantMessage {
                            content: (tools.is_empty() || !message.content.is_empty()).then(|| {
                                ChatCompletionRequestAssistantMessageContent::Text(
                                    message.content.clone(),
                                )
                            }),
                            tool_calls: (!tools.is_empty()).then_some(tools),
                            ..Default::default()
                        },
                    ));
                }
                MessageRole::ToolResult => {
                    messages.extend(message.tool_results.iter().map(|result| {
                        ChatCompletionRequestMessage::Tool(ChatCompletionRequestToolMessage {
                            content: ChatCompletionRequestToolMessageContent::Text(
                                result.result.clone(),
                            ),
                            tool_call_id: result.wire_id().to_owned(),
                        })
                    }));
                }
            }
        }
        messages.push(self.chat_user_message(prompt.text.prompt, prompt.attachments)?);
        Ok(CreateChatCompletionRequest {
            model: prompt.text.model.into(),
            messages,
            max_tokens: prompt.options.max_tokens,
            temperature: prompt.options.temperature,
            top_p: prompt.options.top_p,
            response_format: prompt.structured_output.as_ref().map(|output| {
                ResponseFormat::JsonSchema {
                    json_schema: schema_format(output),
                }
            }),
            stream: stream.then_some(true),
            stream_options: (stream
                && self.connection.chat_stream_usage()
                && !matches!(
                    self.protocol,
                    OpenAiProtocol::Mistral | OpenAiProtocol::Groq
                ))
            .then_some(ChatCompletionStreamOptions {
                include_usage: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    fn responses_content(text: &str, attachments: &[Attachment]) -> EasyInputContent {
        if attachments.is_empty() {
            return EasyInputContent::Text(text.into());
        }
        let mut parts = Vec::new();
        if !text.trim().is_empty() {
            parts.push(InputContent::InputText(InputTextContent {
                text: text.into(),
                ..Default::default()
            }));
        }
        parts.extend(attachments.iter().map(|attachment| match attachment {
            Attachment::Image(image) => InputContent::InputImage(InputImageContent {
                image_url: Some(image.data_url()),
                ..Default::default()
            }),
            Attachment::Document(document) => InputContent::InputFile(InputFileContent {
                filename: Some(document.filename().into()),
                file_data: Some(document.data_url()),
                ..Default::default()
            }),
            Attachment::ProviderFile(file) => InputContent::InputFile(InputFileContent {
                file_id: Some(file.id.clone()),
                ..Default::default()
            }),
        }));
        EasyInputContent::ContentList(parts)
    }

    fn responses_body(&self, prompt: &AgentPrompt<'_>, stream: bool) -> CreateResponse {
        let input = if prompt.messages.is_empty() && prompt.attachments.is_empty() {
            InputParam::Text(prompt.text.prompt.into())
        } else {
            let message = |role, content| {
                InputItem::EasyMessage(EasyInputMessage {
                    r#type: Default::default(),
                    role,
                    content,
                    phase: None,
                })
            };
            let mut history = Vec::new();
            for entry in prompt.messages {
                match entry.role {
                    MessageRole::User => history.push(message(
                        Role::User,
                        Self::responses_content(&entry.content, &entry.attachments),
                    )),
                    MessageRole::Assistant => {
                        if entry.tool_calls.is_empty() || !entry.content.is_empty() {
                            history.push(message(
                                Role::Assistant,
                                EasyInputContent::Text(entry.content.clone()),
                            ));
                        }
                        history.extend(entry.tool_calls.iter().map(|call| {
                            InputItem::Item(Item::FunctionCall(FunctionToolCall {
                                arguments: Value::Object(call.arguments.clone()).to_string(),
                                call_id: call.wire_id().to_owned(),
                                name: call.name.clone(),
                                ..Default::default()
                            }))
                        }));
                    }
                    MessageRole::ToolResult => {
                        history.extend(entry.tool_results.iter().map(|result| {
                            InputItem::Item(Item::FunctionCallOutput(FunctionCallOutputItemParam {
                                call_id: Some(result.wire_id().to_owned()),
                                output: FunctionCallOutput::Text(result.result.clone()),
                                id: None,
                                status: None,
                                caller: None,
                                name: None,
                                namespace: None,
                            }))
                        }))
                    }
                }
            }
            history.push(message(
                Role::User,
                Self::responses_content(prompt.text.prompt, prompt.attachments),
            ));
            InputParam::Items(history)
        };
        CreateResponse {
            instructions: (!prompt.text.instructions.is_empty())
                .then(|| prompt.text.instructions.into()),
            input,
            text: prompt
                .structured_output
                .as_ref()
                .map(|output| ResponseTextParam {
                    format: TextResponseFormatConfiguration::JsonSchema(schema_format(output)),
                    verbosity: None,
                }),
            model: Some(prompt.text.model.into()),
            max_output_tokens: prompt.options.max_tokens,
            temperature: prompt.options.temperature,
            top_p: prompt.options.top_p,
            store: Some(self.connection.store()),
            stream: stream.then_some(true),
            ..Default::default()
        }
    }

    fn request_body(&self, prompt: &AgentPrompt<'_>, stream: bool) -> AiResult<Value> {
        let mut scope = None;
        for attachment in prompt.attachments.iter().chain(
            prompt
                .messages
                .iter()
                .flat_map(|message| &message.attachments),
        ) {
            if let Attachment::ProviderFile(file) = attachment {
                let namespace = match self.protocol {
                    OpenAiProtocol::Responses => crate::files::RESPONSES_FILE_SCOPE,
                    OpenAiProtocol::Xai => crate::files::XAI_FILE_SCOPE,
                    _ => return Err(AiError::AttachmentsNotSupported),
                };
                let connection_scope = match &scope {
                    Some(scope) => scope,
                    None => scope.insert(self.connection.request_namespace(namespace)?),
                };
                if &file.scope != connection_scope {
                    return Err(AiError::AttachmentsNotSupported);
                }
            }
        }
        let mut body = match self.protocol {
            OpenAiProtocol::ChatCompletions | OpenAiProtocol::Mistral | OpenAiProtocol::Groq => {
                serde_json::to_value(self.chat_body(prompt, stream)?)
            }
            OpenAiProtocol::Responses | OpenAiProtocol::Xai => {
                serde_json::to_value(self.responses_body(prompt, stream))
            }
        }
        .map_err(|_| AiError::InvalidSchema)?;
        if matches!(self.protocol, OpenAiProtocol::Mistral) {
            mistral_document_parts(&mut body);
        }
        if matches!(self.protocol, OpenAiProtocol::Groq) {
            if let Some(tokens) = body
                .as_object_mut()
                .and_then(|body| body.remove("max_tokens"))
            {
                body["max_completion_tokens"] = tokens;
            }
            if stream {
                inline_groq_schema(&mut body)?;
            }
        }
        if matches!(self.protocol, OpenAiProtocol::Xai) {
            xai::apply_options(&mut body, prompt.provider_options)?;
            if body.get("tools").is_some() {
                body["tool_choice"] = if prompt.tool_choice == Some(&ToolChoice::None) {
                    "none".into()
                } else {
                    "auto".into()
                };
            }
        } else if matches!(self.protocol, OpenAiProtocol::Groq) {
            apply_groq_options(&mut body, prompt.provider_options, prompt.text.model)?;
            if body.get("tools").is_some() && prompt.tool_choice == Some(&ToolChoice::None) {
                body["tool_choice"] = "none".into();
            }
        } else {
            apply_provider_options(&mut body, prompt.provider_options, false)?;
        }

        if self.protocol.endpoint() == TextEndpoint::Responses {
            include_encrypted_reasoning(
                &mut body,
                prompt.text.model,
                matches!(self.protocol, OpenAiProtocol::Xai),
            )?;
        }
        if prompt
            .messages
            .iter()
            .any(|message| message.provider_replay.is_some())
        {
            let scope = self
                .approval_replay_scope()?
                .ok_or(AiError::InvalidResponse)?;
            match self.protocol {
                OpenAiProtocol::ChatCompletions => {
                    restore_chat_reasoning(&mut body, prompt, &scope)
                }
                OpenAiProtocol::Mistral | OpenAiProtocol::Groq => {}
                OpenAiProtocol::Responses | OpenAiProtocol::Xai => {
                    restore_responses_items(&mut body, prompt, &scope)?;
                }
            }
        }
        Ok(body)
    }

    async fn send_text(&self, prompt: &AgentPrompt<'_>, stream: bool) -> AiResult<Response> {
        let body = self.request_body(prompt, stream)?;
        self.send_sdk_body(&body, stream, prompt.text.timeout).await
    }

    async fn send_sdk_body(
        &self,
        body: &Value,
        stream: bool,
        timeout: Option<Duration>,
    ) -> AiResult<Response> {
        self.connection
            .send_sdk_text(
                self.protocol.endpoint(),
                body,
                stream,
                timeout,
                Some(self.protocol),
            )
            .await
            .map_err(|error| self.protocol.classify_capacity(error))
    }
}

impl OpenAiProtocol {
    fn capacity_exceeded(self, status: u16) -> bool {
        matches!(self, Self::Groq) && status == 498
    }

    pub(crate) fn classify_capacity(self, error: AiError) -> AiError {
        match error {
            AiError::ProviderStatus(status) if self.capacity_exceeded(status) => {
                AiError::ProviderOverloaded(status)
            }
            error => error,
        }
    }
}

impl TextProvider for OpenAiTextProvider {
    fn relay_rejects_credential(&self, response: &Response) -> bool {
        self.protocol.rejects_credential(response)
    }

    fn relay_capacity_exceeded(&self, status: u16) -> bool {
        self.protocol.capacity_exceeded(status)
    }

    fn relay_meters_images(&self, endpoint: TextEndpoint) -> bool {
        endpoint.is_image() && self.supports_endpoint(endpoint)
    }

    fn revoke_oauth_refresh_token(&self) -> HttpFuture<'_, AiResult<()>> {
        Box::pin(self.connection.revoke_oauth_refresh_token())
    }

    fn name(&self) -> &str {
        self.connection.name()
    }

    fn default_text_model(&self) -> AiResult<&str> {
        self.connection.default_text_model()
    }

    fn text_model(&self, tier: TextModelTier) -> AiResult<&str> {
        self.connection.text_model(tier)
    }

    fn supports_responses_server_tool(&self, kind: &str) -> bool {
        match self.protocol {
            OpenAiProtocol::Xai => {
                matches!(kind, "web_search" | "code_interpreter" | "file_search")
            }
            OpenAiProtocol::Responses => {
                matches!(
                    kind,
                    "web_search" | "web_search_preview" | "file_search" | "mcp"
                )
            }
            _ => false,
        }
    }

    fn normalize_reported_usage(&self, usage: &Value) -> Option<Usage> {
        match self.protocol {
            OpenAiProtocol::Responses => Some(Usage::from_openai(usage)),
            OpenAiProtocol::Xai => Some(Usage::from_xai_responses(usage)),
            _ => None,
        }
    }

    fn supports_standalone_search(&self) -> bool {
        matches!(self.protocol, OpenAiProtocol::Xai)
    }

    fn relay_alpha_search(
        &self,
        body: Value,
        query: Option<String>,
        metadata: Option<http::HeaderValue>,
        session: Option<String>,
    ) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async move {
            if self.alpha_search_endpoint().is_none() {
                return Err(AiError::EndpointNotSupported);
            }
            self.connection
                .alpha_search(&body, query.as_deref(), metadata, session.as_deref())
                .await
        })
    }

    fn alpha_search_endpoint(&self) -> Option<TextEndpoint> {
        matches!(self.protocol, OpenAiProtocol::Responses)
            .then(|| self.connection.alpha_search_endpoint())
    }

    fn supports_response_state(&self) -> bool {
        matches!(
            self.protocol,
            OpenAiProtocol::Responses | OpenAiProtocol::Xai
        )
    }

    fn supports_background_responses(&self) -> bool {
        matches!(self.protocol, OpenAiProtocol::Responses)
    }

    fn supports_responses_websocket(&self) -> bool {
        matches!(self.protocol, OpenAiProtocol::Responses)
    }

    fn connect_responses_websocket(&self) -> HttpFuture<'_, AiResult<WebSocket>> {
        Box::pin(async move {
            if !self.supports_responses_websocket() {
                return Err(AiError::EndpointNotSupported);
            }
            let limit = 8 * 1024 * 1024;
            self.connection
                .request(None)?
                .max_response_bytes(limit)
                .connect_websocket(
                    "responses",
                    WebSocketConfig::default()
                        .max_frame_size(Some(limit))
                        .max_message_size(Some(limit))
                        .max_write_buffer_size(2 * limit),
                )
                .await
                .map_err(websocket_error)
        })
    }

    fn response_resource<'a>(
        &'a self,
        id: &'a str,
        delete: bool,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_response_state() {
                return Err(AiError::EndpointNotSupported);
            }
            let path = response_path(id)?;
            let client = self.connection.request(None)?;
            let response = if delete {
                client.send(http::Method::DELETE, &path).await
            } else {
                client.get(&path).await
            };
            response.map_err(transport_error)
        })
    }

    fn cancel_response<'a>(&'a self, id: &'a str) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_background_responses() {
                return Err(AiError::EndpointNotSupported);
            }
            let path = format!("{}/cancel", response_path(id)?);
            self.connection
                .request(None)?
                .send(http::Method::POST, &path)
                .await
                .map_err(transport_error)
        })
    }

    fn stream_response_resource<'a>(
        &'a self,
        id: &'a str,
        starting_after: Option<u64>,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_background_responses() {
                return Err(AiError::EndpointNotSupported);
            }
            let mut path = format!("{}?stream=true", response_path(id)?);
            if let Some(cursor) = starting_after {
                path.push_str(&format!("&starting_after={cursor}"));
            }
            self.connection
                .request(None)?
                .stream()
                .get(&path)
                .await
                .map_err(transport_error)
        })
    }

    fn response_input_items<'a>(
        &'a self,
        id: &'a str,
        query: &'a [(String, String)],
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            if !matches!(self.protocol, OpenAiProtocol::Responses) {
                return Err(AiError::EndpointNotSupported);
            }
            let mut path = format!("{}/input_items", response_path(id)?);
            if !query.is_empty() {
                let encoded = url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(query.iter().map(|(key, value)| (key, value)))
                    .finish();
                path.push('?');
                path.push_str(&encoded);
            }
            self.connection
                .request(None)?
                .get(&path)
                .await
                .map_err(transport_error)
        })
    }

    fn models(&self) -> HttpFuture<'_, ModelCatalog> {
        Box::pin(async { self.connection.catalog(self.list_models().await) })
    }

    fn step_text_gateway(&self) -> Option<&dyn StepTextGateway> {
        Some(self)
    }

    fn embedding_provider(&self) -> Option<Arc<dyn EmbeddingProvider>> {
        self.supports_endpoint(TextEndpoint::Embeddings).then(|| {
            Arc::new(OpenAiEmbeddingProvider::new(
                self.connection.clone(),
                matches!(self.protocol, OpenAiProtocol::Mistral),
            )) as Arc<dyn EmbeddingProvider>
        })
    }

    fn audio_provider(&self) -> Option<Arc<dyn AudioProvider>> {
        if matches!(self.protocol, OpenAiProtocol::Xai) {
            return Some(Arc::new(XaiAudioProvider(self.connection.clone())));
        }
        if matches!(self.protocol, OpenAiProtocol::Mistral) {
            return Some(Arc::new(MistralAudioProvider(self.connection.clone())));
        }
        (matches!(self.protocol, OpenAiProtocol::Responses) || self.connection.audio_configured())
            .then(|| {
                Arc::new(OpenAiAudioProvider(self.connection.clone())) as Arc<dyn AudioProvider>
            })
    }

    fn transcription_provider(&self) -> Option<Arc<dyn TranscriptionProvider>> {
        let protocol = match self.protocol {
            OpenAiProtocol::Mistral => TranscriptionProtocol::Mistral,
            OpenAiProtocol::Groq => TranscriptionProtocol::Groq,
            OpenAiProtocol::Xai => TranscriptionProtocol::Xai,
            OpenAiProtocol::Responses => TranscriptionProtocol::OpenAi,
            OpenAiProtocol::ChatCompletions if self.connection.transcription_configured() => {
                TranscriptionProtocol::OpenAi
            }
            _ => return None,
        };
        Some(Arc::new(HttpTranscriptionProvider {
            connection: self.connection.clone(),
            protocol,
        }))
    }

    fn image_provider(&self) -> Option<Arc<dyn ImageProvider>> {
        if matches!(self.protocol, OpenAiProtocol::Xai) {
            return Some(Arc::new(XaiImageProvider(self.connection.clone())));
        }
        (matches!(self.protocol, OpenAiProtocol::Responses) || self.connection.images_configured())
            .then(|| {
                Arc::new(OpenAiImageProvider(self.connection.clone())) as Arc<dyn ImageProvider>
            })
    }

    fn file_provider(&self) -> Option<Arc<dyn FileProvider>> {
        if self.connection.uses_openrouter_files() {
            return Some(Arc::new(WorkspaceFileProvider {
                connection: self.connection.clone(),
                protocol: WorkspaceFileProtocol::OpenRouter,
            }));
        }
        let xai = matches!(self.protocol, OpenAiProtocol::Xai);
        (xai || matches!(self.protocol, OpenAiProtocol::Responses)
            || self.connection.files_configured())
        .then(|| {
            Arc::new(OpenAiFileProvider {
                connection: self.connection.clone(),
                xai,
            }) as Arc<dyn FileProvider>
        })
    }

    fn store_provider(&self) -> Option<Arc<dyn StoreProvider>> {
        (matches!(self.protocol, OpenAiProtocol::Responses) || self.connection.stores_configured())
            .then(|| {
                Arc::new(OpenAiFileProvider {
                    connection: self.connection.clone(),
                    xai: false,
                }) as Arc<dyn StoreProvider>
            })
    }

    fn classification_provider(&self) -> Option<Arc<dyn ClassificationProvider>> {
        if self.connection.uses_openrouter_decisions() {
            return Some(Arc::new(HttpDecisionsProvider {
                connection: self.connection.clone(),
                protocol: DecisionsProtocol::OpenRouter,
            }));
        }

        (matches!(self.protocol, OpenAiProtocol::Responses)
            || self.connection.classification_configured())
        .then(|| {
            Arc::new(OpenAiClassificationProvider(self.connection.clone()))
                as Arc<dyn ClassificationProvider>
        })
    }

    fn reranking_provider(&self) -> Option<Arc<dyn RerankingProvider>> {
        self.connection.reranking_configured().then(|| {
            Arc::new(HttpRerankingProvider {
                connection: self.connection.clone(),
                protocol: RerankingProtocol::TopN,
                embeddings: None,
            }) as Arc<dyn RerankingProvider>
        })
    }

    fn xai_custom_voice_gateway(&self) -> Option<&dyn crate::XaiCustomVoiceGateway> {
        matches!(self.protocol, OpenAiProtocol::Xai)
            .then(|| self.connection.as_ref() as &dyn crate::XaiCustomVoiceGateway)
    }

    fn xai_video_gateway(&self) -> Option<&dyn crate::XaiVideoGateway> {
        matches!(self.protocol, OpenAiProtocol::Xai)
            .then_some(self.connection.as_ref() as &dyn crate::XaiVideoGateway)
    }

    fn ark_video_gateway(&self) -> Option<&dyn crate::ArkVideoGateway> {
        (matches!(self.protocol, OpenAiProtocol::ChatCompletions)
            && self.connection.ark_video_tasks())
        .then_some(self.connection.as_ref() as &dyn crate::ArkVideoGateway)
    }

    fn live_gateway(&self) -> Option<&dyn crate::LiveGateway> {
        let connection = self.connection.as_ref();
        (matches!(self.protocol, OpenAiProtocol::Responses) && connection.live_protocol().is_some())
            .then_some(connection as &dyn crate::LiveGateway)
    }

    fn xai_realtime_gateway(&self) -> Option<&dyn crate::XaiRealtimeGateway> {
        matches!(self.protocol, OpenAiProtocol::Xai)
            .then_some(self.connection.as_ref() as &dyn crate::XaiRealtimeGateway)
    }

    fn supports_endpoint(&self, endpoint: TextEndpoint) -> bool {
        if matches!(self.protocol, OpenAiProtocol::Xai) {
            return matches!(
                endpoint,
                TextEndpoint::Responses | TextEndpoint::CountResponseTokens
            ) || endpoint.is_xai_voice();
        }
        match endpoint {
            TextEndpoint::Embeddings => {
                matches!(
                    self.protocol,
                    OpenAiProtocol::Responses | OpenAiProtocol::Mistral
                ) || self.connection.embeddings_configured()
            }
            TextEndpoint::ImagesGenerations | TextEndpoint::ImagesEdits => {
                matches!(self.protocol, OpenAiProtocol::Responses)
                    || self.connection.images_configured()
            }
            TextEndpoint::CountResponseTokens => {
                self.relay_count_is_text_only(endpoint)
                    || matches!(
                        self.protocol,
                        OpenAiProtocol::Responses | OpenAiProtocol::Mistral
                    )
            }
            TextEndpoint::CompactResponses => matches!(self.protocol, OpenAiProtocol::Responses),
            TextEndpoint::AlphaSearch => self.alpha_search_endpoint() == Some(endpoint),
            TextEndpoint::ChatCompletions => true,
            _ => self.protocol.endpoint() == endpoint,
        }
    }

    fn relay_count_is_text_only(&self, endpoint: TextEndpoint) -> bool {
        endpoint == TextEndpoint::CountResponseTokens
            && (matches!(self.protocol, OpenAiProtocol::Xai)
                || (matches!(self.protocol, OpenAiProtocol::ChatCompletions)
                    && self.connection.ark_tokenization())
                || self.conversation_tokenizer(endpoint).is_some())
    }

    fn supports_inline_media_count(&self, endpoint: TextEndpoint) -> bool {
        endpoint == TextEndpoint::CountResponseTokens
            && (matches!(self.protocol, OpenAiProtocol::Responses)
                || matches!(
                    self.conversation_tokenizer(endpoint),
                    Some(ConversationTokenizer::Kimi | ConversationTokenizer::Glm)
                ))
    }

    fn relay_count_scope(&self, endpoint: TextEndpoint, body: &Value) -> Option<&'static str> {
        self.relay_count_is_text_only(endpoint).then(|| {
            if self.conversation_tokenizer(endpoint).is_some()
                && body["input"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["content"].as_array().is_some_and(|parts| {
                            parts.iter().any(|part| part["type"] == "input_image")
                        })
                    })
                })
            {
                "text-and-images"
            } else {
                "text-only"
            }
        })
    }

    fn relay_count_requires_single_text_block(&self, endpoint: TextEndpoint) -> bool {
        self.relay_count_is_text_only(endpoint) && self.conversation_tokenizer(endpoint).is_none()
    }

    fn relay_endpoint_name(&self, endpoint: TextEndpoint) -> &'static str {
        if let Some(tokenizer) = self.conversation_tokenizer(endpoint) {
            return tokenizer.path();
        }
        if self.relay_count_is_text_only(endpoint) {
            if matches!(self.protocol, OpenAiProtocol::Xai) {
                "tokenize-text"
            } else {
                "tokenization"
            }
        } else {
            endpoint.path()
        }
    }

    fn relay_request_error(&self, endpoint: TextEndpoint, body: &Value) -> Option<&'static str> {
        if let Some(tokenizer) = self.conversation_tokenizer(endpoint) {
            return tokenizer_payload(body, tokenizer)
                .is_none()
                .then_some("计数请求包含不支持的消息、附件或工具字段");
        }
        (self.relay_count_is_text_only(endpoint) && literal_count_text(body).is_none())
            .then_some("裸文本计数仅接收单条用户文本")
    }

    fn relay(&self, endpoint: TextEndpoint, mut body: Value) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_endpoint(endpoint) {
                return Err(AiError::EndpointNotSupported);
            }
            if endpoint == TextEndpoint::AlphaSearch {
                return self.relay_alpha_search(body, None, None, None).await;
            }
            if self.relay_count_is_text_only(endpoint) {
                let xai = matches!(self.protocol, OpenAiProtocol::Xai);
                let tokenizer = self.conversation_tokenizer(endpoint);
                let payload = if let Some(tokenizer) = tokenizer {
                    tokenizer_payload(&body, tokenizer).ok_or(AiError::InvalidPrompt)?
                } else {
                    let text = literal_count_text(&body).ok_or(AiError::InvalidPrompt)?;
                    if xai {
                        json!({"model":body["model"],"text":text})
                    } else {
                        json!({"model":body["model"],"text":[text]})
                    }
                };
                let mut request = self.connection.request(None)?;
                if tokenizer == Some(ConversationTokenizer::DashScope) {
                    let url = self
                        .connection
                        .dashscope_tokenizer_url()
                        .ok_or(AiError::InvalidPrompt)?;
                    request = request.base_url(url);
                }
                let response = request
                    .post(self.relay_endpoint_name(endpoint), &payload)
                    .await
                    .map_err(transport_error)?;
                if !response.status().is_success() {
                    return Ok(response);
                }
                let data = response
                    .json::<Value>()
                    .map_err(|_| AiError::InvalidResponse)?;
                if tokenizer == Some(ConversationTokenizer::Kimi) && !data["error"].is_null() {
                    return Err(AiError::InvalidResponse);
                }
                if tokenizer == Some(ConversationTokenizer::DashScope)
                    && !data["code"].is_null()
                    && data["code"] != ""
                {
                    return Err(AiError::InvalidResponse);
                }
                let count = if xai {
                    data["token_ids"]
                        .as_array()
                        .filter(|tokens| {
                            tokens
                                .iter()
                                .all(|token| token["token_id"].as_u64().is_some())
                        })
                        .map(Vec::len)
                } else if let Some(tokenizer) = tokenizer {
                    let count = match tokenizer {
                        ConversationTokenizer::Kimi => &data["data"]["total_tokens"],
                        ConversationTokenizer::Glm => &data["usage"]["total_tokens"],
                        ConversationTokenizer::DashScope => &data["usage"]["input_tokens"],
                    };
                    count.as_u64().and_then(|count| usize::try_from(count).ok())
                } else {
                    ark_token_count(&data)
                }
                .ok_or(AiError::InvalidResponse)?;
                return Ok(Response::new(
                    response.status(),
                    response.headers().clone(),
                    json!({"input_tokens":count}).to_string(),
                ));
            }
            if endpoint == TextEndpoint::XaiSpeechToText {
                return Err(AiError::InvalidPrompt);
            }
            if endpoint == TextEndpoint::XaiTextToSpeech {
                let fields = body.as_object_mut().ok_or(AiError::InvalidPrompt)?;
                fields.remove("model");
            }
            let stream = if endpoint == TextEndpoint::XaiTextToSpeech {
                body["with_timestamps"] != true
            } else {
                !endpoint.is_counting()
                    && endpoint != TextEndpoint::Embeddings
                    && body.get("stream").and_then(Value::as_bool) == Some(true)
            };
            self.connection.send(endpoint, &body, stream, None).await
        })
    }

    fn relay_multipart(
        &self,
        endpoint: TextEndpoint,
        body: Value,
        parts: Vec<(String, Part)>,
    ) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async move {
            if !matches!(
                endpoint,
                TextEndpoint::ImagesEdits | TextEndpoint::XaiSpeechToText
            ) || !self.supports_endpoint(endpoint)
            {
                return Err(AiError::EndpointNotSupported);
            }
            let mut request = self.connection.request(None)?.as_multipart();
            if body["stream"].as_str() == Some("true") {
                request = request.stream();
            }
            for (field, part) in parts {
                request = request.attach(field, part);
            }
            request
                .post(endpoint.path(), &body)
                .await
                .map_err(transport_error)
        })
    }

    fn generate_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>> {
        self.generate(prompt.into())
    }

    fn stream_text<'a>(
        &'a self,
        prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        self.stream(prompt.into())
    }

    fn generate<'a>(&'a self, prompt: AgentPrompt<'a>) -> HttpFuture<'a, AiResult<AgentResponse>> {
        Box::pin(async move {
            let response = self.send_text(&prompt, false).await?;
            let result = match self.protocol {
                OpenAiProtocol::ChatCompletions => parse_chat(response)?,
                OpenAiProtocol::Mistral => {
                    parse_native_chat(response, crate::tool_protocol::mistral_step)?
                }
                OpenAiProtocol::Groq => {
                    parse_native_chat(response, crate::tool_protocol::groq_step)?
                }
                OpenAiProtocol::Responses => parse_native_chat(response, |data| {
                    crate::tool_protocol::responses_step(data, false)
                })?,
                OpenAiProtocol::Xai => parse_native_chat(response, |data| {
                    crate::tool_protocol::responses_step(data, true)
                })?,
            };
            let mut response = AgentResponse {
                text: result.text,
                reasoning: result.reasoning,
                usage: result.usage,
                provider: self.name().into(),
                model: result.model.unwrap_or_else(|| prompt.text.model.into()),
                citations: result.citations,
                tool_calls: Vec::new(),
                tool_results: Vec::new(),
                steps: Vec::new(),
            }
            .with_step(result.finish_reason);
            response.steps[0].provider_tool_results = result.provider_tool_results;
            if matches!(self.protocol, OpenAiProtocol::Xai) {
                let scope = self.approval_replay_scope().ok().flatten();
                response.steps[0].provider_replay = crate::provider_replay::ProviderReplay::capture(
                    scope.as_deref(),
                    prompt.text.model,
                    result.provider_content.as_ref(),
                    false,
                );
            }
            Ok(response)
        })
    }
    fn stream<'a>(
        &'a self,
        prompt: AgentPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<StreamableAgentResponse>> {
        Box::pin(async move {
            if matches!(
                self.protocol,
                OpenAiProtocol::Mistral | OpenAiProtocol::Groq
            ) {
                let events = self.stream_text_step(&prompt, &[], &[]).await?;
                let events = crate::StepResult::Stream(events)
                    .probe()
                    .await?
                    .into_stream();
                return Ok(crate::tool_stream::single_step_response(
                    Arc::new(Self {
                        protocol: self.protocol,
                        connection: self.connection.clone(),
                    }),
                    prompt,
                    events,
                ));
            }
            let response = self.send_text(&prompt, true).await?;
            if !crate::streaming::is_event_stream(&response) {
                return Err(AiError::InvalidResponse);
            }
            Ok(StreamableAgentResponse::from_upstream(
                self.protocol.endpoint(),
                response.into_stream().map_err(transport_error)?,
                self.name().into(),
                prompt.text.model.to_owned(),
                matches!(self.protocol, OpenAiProtocol::Xai),
                (matches!(self.protocol, OpenAiProtocol::Xai))
                    .then(|| self.approval_replay_scope().ok().flatten())
                    .flatten(),
            ))
        })
    }
}

impl OpenAiTextProvider {
    fn tool_payload(
        &self,
        prompt: &AgentPrompt<'_>,
        tools: &[ToolDefinition],
        history: &[ToolStep],
        stream: bool,
    ) -> AiResult<Value> {
        let body = self.request_body(prompt, stream)?;
        let mut body = match self.protocol {
            OpenAiProtocol::ChatCompletions | OpenAiProtocol::Mistral | OpenAiProtocol::Groq => {
                crate::tool_protocol::chat_request(body, tools, history)?
            }
            OpenAiProtocol::Responses | OpenAiProtocol::Xai => {
                crate::tool_protocol::responses_request(body, tools, history)?
            }
        };
        if body["tools"].as_array().is_some_and(Vec::is_empty)
            && (stream
                || matches!(
                    self.protocol,
                    OpenAiProtocol::Mistral | OpenAiProtocol::Groq | OpenAiProtocol::Xai
                ))
        {
            body.as_object_mut()
                .ok_or(AiError::InvalidResponse)?
                .remove("tools");
        }
        if !tools.is_empty() && matches!(self.protocol, OpenAiProtocol::Groq) {
            inline_groq_schema(&mut body)?;
        }
        if matches!(self.protocol, OpenAiProtocol::Xai) && !tools.is_empty() {
            let definitions = body["tools"].as_array_mut().ok_or(AiError::InvalidTools)?;
            for tool in definitions
                .iter_mut()
                .filter(|tool| tool["type"] == "function")
            {
                tool["parameters"]["additionalProperties"] = false.into();
            }
        }
        let choice = prompt.tool_choice.or(matches!(
            self.protocol,
            OpenAiProtocol::Mistral | OpenAiProtocol::Groq | OpenAiProtocol::Xai
        )
        .then_some(&ToolChoice::Auto));
        if let Some(choice) = choice.filter(|_| !tools.is_empty()) {
            body["tool_choice"] = match choice {
                ToolChoice::Auto => "auto".into(),
                ToolChoice::None => "none".into(),
                ToolChoice::Required => "required".into(),
                ToolChoice::Tool(name) => match self.protocol {
                    OpenAiProtocol::ChatCompletions
                    | OpenAiProtocol::Mistral
                    | OpenAiProtocol::Groq => {
                        json!({"type":"function","function":{"name":name}})
                    }
                    OpenAiProtocol::Responses | OpenAiProtocol::Xai => {
                        json!({"type":"function","name":name})
                    }
                },
            };
        }
        Ok(body)
    }
}

fn response_path(id: &str) -> AiResult<String> {
    let prefixed = id.starts_with("resp_")
        && (6..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
    if !prefixed && !openrust::support::Str::is_uuid(id, None) {
        return Err(AiError::InvalidPrompt);
    }
    Ok(format!("responses/{id}"))
}

impl StepTextGateway for OpenAiTextProvider {
    fn approval_replay_scope(&self) -> AiResult<Option<String>> {
        let protocol = match self.protocol {
            OpenAiProtocol::ChatCompletions => "chat-tool-replay",
            OpenAiProtocol::Mistral => "mistral-chat-tool-replay",
            OpenAiProtocol::Groq => "groq-chat-tool-replay",
            OpenAiProtocol::Responses => "responses-tool-replay",
            OpenAiProtocol::Xai => "xai-responses-tool-replay",
        };
        self.connection.request_namespace(protocol).map(Some)
    }

    fn generate_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepResponse>> {
        Box::pin(async move {
            let payload = self.tool_payload(prompt, tools, history, false)?;
            let response = self
                .send_sdk_body(&payload, false, prompt.text.timeout)
                .await?;
            let response = response
                .json::<Value>()
                .map_err(|_| AiError::InvalidResponse)?;
            match self.protocol {
                OpenAiProtocol::ChatCompletions => crate::tool_protocol::chat_step(response),
                OpenAiProtocol::Mistral => crate::tool_protocol::mistral_step(response),
                OpenAiProtocol::Groq => crate::tool_protocol::groq_step(response),
                OpenAiProtocol::Responses | OpenAiProtocol::Xai => {
                    crate::tool_protocol::responses_step(
                        response,
                        matches!(self.protocol, OpenAiProtocol::Xai),
                    )
                }
            }
        })
    }
    fn stream_text_step<'a>(
        &'a self,
        prompt: &'a AgentPrompt<'a>,
        tools: &'a [ToolDefinition],
        history: &'a [ToolStep],
    ) -> HttpFuture<'a, AiResult<StepEventStream>> {
        Box::pin(async move {
            let payload = self.tool_payload(prompt, tools, history, true)?;
            let response = self
                .send_sdk_body(&payload, true, prompt.text.timeout)
                .await?;
            if !crate::streaming::is_event_stream(&response) {
                return Err(AiError::InvalidResponse);
            }
            let stream = response.into_stream().map_err(transport_error)?;
            Ok(crate::tool_stream_protocol::openai(
                self.protocol,
                stream,
                prompt.structured_output.is_some(),
            ))
        })
    }
}

fn restore_chat_reasoning(body: &mut Value, prompt: &AgentPrompt<'_>, scope: &str) {
    let mut index = usize::from(!prompt.text.instructions.is_empty());
    for message in prompt.messages {
        if message.role == MessageRole::Assistant
            && let Some(replay) = &message.provider_replay
        {
            if let Some(reasoning) = replay.chat_reasoning(scope, prompt.text.model) {
                body["messages"][index]["reasoning_content"] = reasoning.into();
            }
            if let Some(token) = replay.chat_signed_turn(scope, prompt.text.model) {
                body["messages"][index][crate::CHAT_REASONING_REPLAY] = token.into();
            }
        }
        index += if message.role == MessageRole::ToolResult {
            message.tool_results.len()
        } else {
            1
        };
    }
}

fn restore_responses_items(
    body: &mut Value,
    prompt: &AgentPrompt<'_>,
    scope: &str,
) -> AiResult<()> {
    let input = body["input"]
        .as_array_mut()
        .ok_or(AiError::InvalidResponse)?;
    let mut index = 0;
    for message in prompt.messages {
        let count = match message.role {
            MessageRole::User => 1,
            MessageRole::Assistant => {
                message.tool_calls.len()
                    + usize::from(message.tool_calls.is_empty() || !message.content.is_empty())
            }
            MessageRole::ToolResult => message.tool_results.len(),
        };
        if message.role == MessageRole::Assistant
            && let Some(items) = message
                .provider_replay
                .as_ref()
                .and_then(|replay| replay.responses_items(scope, prompt.text.model))
        {
            let range = index..index + count;
            if input.get(range.clone()).is_none() {
                return Err(AiError::InvalidResponse);
            }
            input.splice(range, items.iter().cloned());
            index += items.len();
        } else {
            index += count;
        }
    }
    Ok(())
}

fn include_encrypted_reasoning(body: &mut Value, model: &str, xai: bool) -> AiResult<()> {
    const ENCRYPTED: &str = "reasoning.encrypted_content";
    let known_model = (model.starts_with("gpt-5") && !model.starts_with("gpt-5-chat"))
        || ["gpt-6", "o4-mini", "o3", "o1"]
            .iter()
            .any(|prefix| model.starts_with(prefix));
    if !xai && !known_model && !body.get("reasoning").is_some_and(Value::is_object) {
        return Ok(());
    }
    let fields = body
        .as_object_mut()
        .ok_or(AiError::InvalidProviderOptions)?
        .entry("include")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(AiError::InvalidProviderOptions)?;
    if !fields.iter().any(|field| field == ENCRYPTED) {
        fields.push(ENCRYPTED.into());
    }
    Ok(())
}

fn schema_format(output: &StructuredOutput<'_>) -> ResponseFormatJsonSchema {
    ResponseFormatJsonSchema {
        name: "response".into(),
        schema: output.object_schema(),
        strict: Some(output.strict),
        description: None,
    }
}

/// 按上游给出的短等待时间重试一次当前文本请求。
pub(crate) async fn send_with_retry_after<F>(
    endpoint: TextEndpoint,
    protocol: Option<OpenAiProtocol>,
    send: impl Fn() -> F,
) -> AiResult<Response>
where
    F: std::future::Future<Output = AiResult<Response>>,
{
    let response = send().await?;
    let Some(delay) = retry_after_delay(endpoint, protocol, &response) else {
        return validate_text_response(endpoint, protocol, response);
    };
    drop(response);
    tokio::time::sleep(delay).await;
    validate_text_response(endpoint, protocol, send().await?)
}

fn retry_after_delay(
    endpoint: TextEndpoint,
    protocol: Option<OpenAiProtocol>,
    response: &Response,
) -> Option<Duration> {
    if response
        .headers()
        .get("x-should-retry")
        .is_some_and(|value| value == "false")
    {
        return None;
    }
    let status = response.status().as_u16();
    if status != 429
        && !crate::error::provider_overloaded(status)
        && !protocol.is_some_and(|protocol| protocol.capacity_exceeded(status))
        && !(endpoint == TextEndpoint::Messages && status == 529)
    {
        return None;
    }
    if status == 429 && insufficient_credits(response, endpoint == TextEndpoint::Messages) {
        return None;
    }
    let delay = if status == 429
        && let Some(milliseconds) = retry_after_value(response, "retry-after-ms")
    {
        Duration::from_millis(milliseconds)
    } else {
        Duration::from_secs(retry_after_value(response, "retry-after")?)
    };
    (delay <= Duration::from_secs(10)).then_some(delay)
}

fn retry_after_value(response: &Response, name: &str) -> Option<u64> {
    let value = response.headers().get(name)?.to_str().ok()?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(value.parse().unwrap_or(u64::MAX))
}

fn validate_text_response(
    endpoint: TextEndpoint,
    protocol: Option<OpenAiProtocol>,
    response: Response,
) -> AiResult<Response> {
    let status = response.status().as_u16();
    if status == 429
        && matches!(protocol, Some(OpenAiProtocol::Mistral))
        && let Ok(body) = response.json::<Value>()
        && matches!(body["code"].as_str(), Some("3505" | "3801"))
    {
        return Err(AiError::ProviderOverloaded(status));
    }
    if endpoint == TextEndpoint::Messages && status == 529 {
        return Err(AiError::ProviderOverloaded(status));
    }
    if endpoint == TextEndpoint::Messages && status == 429 && insufficient_credits(&response, true)
    {
        return Err(AiError::ProviderInsufficientCredits(status));
    }
    if endpoint == TextEndpoint::Messages && (response.client_error() || response.server_error()) {
        if !matches!(status, 401 | 402 | 429)
            && !crate::error::provider_overloaded(status)
            && let Ok(body) = response.json::<Value>()
            && let Some(message) = body["error"]["message"].as_str()
        {
            let message = message.to_ascii_lowercase();
            if [
                "credit balance",
                "insufficient",
                "quota exceeded",
                "exceeded your current quota",
                "billing",
                "usage limit",
            ]
            .into_iter()
            .any(|pattern| message.contains(pattern))
            {
                return Err(AiError::ProviderInsufficientCredits(status));
            }
        }
    }
    validate(Ok(response))
}

fn insufficient_credits(response: &Response, messages: bool) -> bool {
    let Ok(body) = response.json::<Value>() else {
        return false;
    };
    (messages && body["error"]["details"]["error_code"] == "enforced_spend_limit_reached")
        || openai_credit_error(&body["error"])
}

fn openai_credit_error(error: &Value) -> bool {
    ["code", "type"].into_iter().any(|field| {
        matches!(
            error[field].as_str(),
            Some(
                "insufficient_quota"
                    | "credit_balance_exhausted"
                    | "organization_spend_limit_exceeded"
                    | "project_spend_limit_exceeded"
                    | "organization_usage_limit_exceeded"
            )
        )
    })
}

pub(crate) fn responses_stream_error(event: &Value) -> AiError {
    let error = match event["type"].as_str() {
        Some("response.failed") => &event["response"]["error"],
        _ if event["error"].is_object() => &event["error"],
        _ => event,
    };
    if openai_credit_error(error) {
        return AiError::ProviderInsufficientCredits(429);
    }
    let numeric = chat_error(error);
    if numeric != AiError::InvalidResponse {
        return numeric;
    }
    ["code", "type"]
        .into_iter()
        .find_map(|field| match error[field].as_str()? {
            "rate_limit_exceeded" | "too_many_requests" => Some(AiError::ProviderRateLimited),
            "invalid_api_key" => Some(AiError::ProviderAuthenticationFailed),
            "invalid_request" | "invalid_request_error" => Some(AiError::ProviderStatus(400)),
            "not_found" => Some(AiError::ProviderStatus(404)),
            "server_error" | "model_error" => Some(AiError::ProviderStatus(500)),
            _ => None,
        })
        .unwrap_or(AiError::InvalidResponse)
}

pub(crate) fn chat_error(error: &Value) -> AiError {
    let Some(status) = error["code"]
        .as_u64()
        .and_then(|code| u16::try_from(code).ok())
        .filter(|status| (400..600).contains(status))
    else {
        return AiError::InvalidResponse;
    };
    if status == 429 && openai_credit_error(error) {
        return AiError::ProviderInsufficientCredits(status);
    }
    provider_status_error(status)
}

pub(crate) fn chat_completion_error(response: &Value) -> Option<AiError> {
    let choice = &response["choices"][0];
    [&response["error"], &choice["error"]]
        .into_iter()
        .find(|error| !error.is_null())
        .map(chat_error)
        .or_else(|| (choice["finish_reason"] == "error").then_some(AiError::InvalidResponse))
}

pub(crate) fn validate(response: client::Result<Response>) -> AiResult<Response> {
    match response {
        Ok(response) if response.successful() => Ok(response),
        Ok(response) => Err(provider_response_error(&response)),
        Err(error) => Err(transport_error(error)),
    }
}

pub(crate) fn provider_response_error(response: &Response) -> AiError {
    let status = response.status().as_u16();
    if status == 429 && insufficient_credits(response, false) {
        return AiError::ProviderInsufficientCredits(status);
    }
    provider_status_error(status)
}

fn provider_status_error(status: u16) -> AiError {
    match status {
        401 => AiError::ProviderAuthenticationFailed,
        402 => AiError::ProviderInsufficientCredits(status),
        429 => AiError::ProviderRateLimited,
        status if crate::error::provider_overloaded(status) => AiError::ProviderOverloaded(status),
        _ => AiError::ProviderStatus(status),
    }
}

fn ark_token_count(data: &Value) -> Option<usize> {
    let [row] = data["data"].as_array()?.as_slice() else {
        return None;
    };
    let tokens = row["token_ids"].as_array()?;
    (row["index"].as_u64() == Some(0)
        && row["total_tokens"].as_u64() == u64::try_from(tokens.len()).ok()
        && tokens.iter().all(|token| token.as_u64().is_some()))
    .then_some(tokens.len())
}

fn tokenizer_payload(body: &Value, tokenizer: ConversationTokenizer) -> Option<Value> {
    let accepts_tools = tokenizer == ConversationTokenizer::Glm;
    if body.as_object()?.iter().any(|(key, value)| {
        !value.is_null()
            && !(matches!(key.as_str(), "model" | "input" | "instructions")
                || (accepts_tools && key == "tools"))
    }) {
        return None;
    }
    let messages = tokenizer_messages(body, tokenizer == ConversationTokenizer::Kimi)?;
    if tokenizer == ConversationTokenizer::DashScope {
        return messages
            .iter()
            .all(|message| message["content"].is_string())
            .then(|| json!({"model":body["model"],"input":{"messages":messages},"parameters":{}}));
    }
    let mut payload = json!({"model":body["model"],"messages":messages});
    if let Some(tools) = body.get("tools").filter(|tools| !tools.is_null()) {
        let tools = tools
            .as_array()?
            .iter()
            .map(tokenizer_function)
            .collect::<Option<Vec<_>>>()?;
        if tools.len() > 128 {
            return None;
        }
        payload["tools"] = tools.into();
    }
    Some(payload)
}

fn tokenizer_function(tool: &Value) -> Option<Value> {
    if tool["type"] != "function"
        || tool.as_object()?.keys().any(|key| {
            !matches!(
                key.as_str(),
                "type" | "name" | "parameters" | "description" | "strict"
            )
        })
        || !(tool["strict"].is_null() || tool["strict"] == false)
    {
        return None;
    }
    let name = tool["name"].as_str().filter(|name| !name.is_empty())?;
    if tool["parameters"]["type"] != "object" {
        return None;
    }
    let mut function = json!({"name":name,"parameters":tool["parameters"]});
    if let Some(description) = tool.get("description").filter(|value| !value.is_null()) {
        function["description"] = description.as_str()?.into();
    }
    Some(json!({"type":"function","function":function}))
}

fn tokenizer_messages(body: &Value, accepts_tool_history: bool) -> Option<Vec<Value>> {
    let mut messages = Vec::new();
    if !body["instructions"].is_null() {
        messages.push(json!({"role":"system","content":body["instructions"].as_str()?}));
    }
    if let Some(text) = body["input"].as_str() {
        messages.push(json!({"role":"user","content":text}));
        return Some(messages);
    }
    let input = body["input"].as_array().filter(|input| !input.is_empty())?;
    let mut seen_calls = HashSet::new();
    let mut pending_calls = HashSet::new();
    let mut consecutive_calls = false;
    for message in input {
        if accepts_tool_history && message["type"] == "function_call" {
            let (id, call) = tokenizer_history_call(message)?;
            if (!consecutive_calls && !pending_calls.is_empty()) || !seen_calls.insert(id) {
                return None;
            }
            pending_calls.insert(id);
            if consecutive_calls {
                messages.last_mut()?["tool_calls"]
                    .as_array_mut()?
                    .push(call);
            } else if let Some(assistant) = messages
                .last_mut()
                .filter(|last| last["role"] == "assistant" && last["tool_calls"].is_null())
            {
                assistant["tool_calls"] = json!([call]);
            } else {
                messages.push(json!({"role":"assistant","content":null,"tool_calls":[call]}));
            }
            consecutive_calls = true;
            continue;
        }
        consecutive_calls = false;
        if accepts_tool_history && message["type"] == "function_call_output" {
            if message
                .as_object()?
                .keys()
                .any(|key| !matches!(key.as_str(), "type" | "call_id" | "output"))
            {
                return None;
            }
            let id = message["call_id"].as_str()?;
            if !pending_calls.remove(id) {
                return None;
            }
            messages.push(
                json!({"role":"tool","tool_call_id":id,"content":message["output"].as_str()?}),
            );
            continue;
        }
        if !pending_calls.is_empty() {
            return None;
        }
        let role = message["role"].as_str()?;
        if !matches!(role, "system" | "user" | "assistant")
            || message.get("type").is_some_and(|kind| kind != "message")
            || message
                .as_object()?
                .keys()
                .any(|key| !matches!(key.as_str(), "type" | "role" | "content"))
        {
            return None;
        }
        let content = &message["content"];
        let content = if content.is_string() {
            content.clone()
        } else {
            tokenizer_content(role, content.as_array().filter(|parts| !parts.is_empty())?)?
        };
        messages.push(json!({"role":role,"content":content}));
    }
    pending_calls.is_empty().then_some(messages)
}

fn tokenizer_history_call(item: &Value) -> Option<(&str, Value)> {
    if item
        .as_object()?
        .keys()
        .any(|key| !matches!(key.as_str(), "type" | "call_id" | "name" | "arguments"))
    {
        return None;
    }
    let id = item["call_id"].as_str().filter(|id| !id.is_empty())?;
    let name = item["name"].as_str().filter(|name| !name.is_empty())?;
    let arguments = item["arguments"].as_str()?;
    serde_json::from_str::<serde_json::Map<String, Value>>(arguments).ok()?;
    Some((
        id,
        json!({"id":id,"type":"function","function":{"name":name,"arguments":arguments}}),
    ))
}

fn tokenizer_content(role: &str, parts: &[Value]) -> Option<Value> {
    let mut content = Vec::with_capacity(parts.len());
    let mut text = String::new();
    let mut has_images = false;
    for part in parts {
        match part["type"].as_str()? {
            "input_image" if role == "user" => {
                let url = tokenizer_image_url(part)?;
                content.push(json!({"type":"image_url","image_url":{"url":url}}));
                has_images = true;
            }
            kind @ ("input_text" | "output_text")
                if kind == "input_text" || role == "assistant" =>
            {
                if part
                    .as_object()?
                    .keys()
                    .any(|key| !matches!(key.as_str(), "type" | "text"))
                {
                    return None;
                }
                let value = part["text"].as_str()?;
                text.push_str(value);
                content.push(json!({"type":"text","text":value}));
            }
            _ => return None,
        }
    }
    Some(if has_images {
        Value::Array(content)
    } else {
        Value::String(text)
    })
}

fn tokenizer_image_url(part: &Value) -> Option<&str> {
    if part
        .as_object()?
        .keys()
        .any(|key| !matches!(key.as_str(), "type" | "image_url" | "detail" | "file_id"))
        || !part["file_id"].is_null()
        || !(part["detail"].is_null() || part["detail"] == "auto")
    {
        return None;
    }
    let url = part["image_url"].as_str()?;
    let (mime, encoded) = url.strip_prefix("data:")?.split_once(";base64,")?;
    if !matches!(mime, "image/png" | "image/jpeg")
        || encoded.len() > crate::attachments::MAX_ATTACHMENT_BYTES.div_ceil(3) * 4
    {
        return None;
    }
    let image = crate::ImageAttachment::from_bytes(Str::from_base64(encoded).ok()?).ok()?;
    (image.mime() == mime).then_some(url)
}

pub(crate) fn literal_count_text(body: &Value) -> Option<&str> {
    let fields = body.as_object()?;
    if fields
        .iter()
        .any(|(key, value)| !value.is_null() && !matches!(key.as_str(), "model" | "input"))
    {
        return None;
    }
    let input = &body["input"];
    if let Some(text) = input.as_str() {
        return Some(text);
    }
    let [message] = input.as_array()?.as_slice() else {
        return None;
    };
    if message["role"] != "user"
        || message.get("type").is_some_and(|kind| kind != "message")
        || message
            .as_object()?
            .keys()
            .any(|key| !matches!(key.as_str(), "type" | "role" | "content"))
    {
        return None;
    }
    let content = &message["content"];
    if let Some(text) = content.as_str() {
        return Some(text);
    }
    let [part] = content.as_array()?.as_slice() else {
        return None;
    };
    if part["type"] != "input_text"
        || part
            .as_object()?
            .keys()
            .any(|key| !matches!(key.as_str(), "type" | "text"))
    {
        return None;
    }
    part["text"].as_str()
}

pub(crate) fn websocket_error(error: client::Error) -> AiError {
    match error {
        client::Error::RequestFailed(response) => provider_response_error(&response),
        other => transport_error(other),
    }
}

pub(crate) fn transport_error(error: client::Error) -> AiError {
    match error {
        client::Error::ConnectionNotEstablished => AiError::ProviderConnectionFailed,
        client::Error::Timeout => AiError::Timeout,
        client::Error::RequestFailed(response) => {
            AiError::ProviderStatus(response.status().as_u16())
        }
        _ => AiError::Transport,
    }
}

struct ParsedText {
    text: String,
    reasoning: String,
    usage: Usage,
    model: Option<String>,
    citations: Vec<UrlCitation>,
    finish_reason: FinishReason,
    provider_tool_results: Vec<crate::ProviderToolResult>,
    provider_content: Option<Value>,
}

#[derive(Deserialize)]
struct ChatResponse {
    model: Option<String>,
    choices: Vec<ChatChoice>,
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
    refusal: Option<String>,
}

fn mistral_document_parts(body: &mut Value) {
    let Some(messages) = body["messages"].as_array_mut() else {
        return;
    };
    for message in messages {
        if let Some(parts) = message["content"].as_array_mut() {
            for part in parts.iter_mut().filter(|part| part["type"] == "file") {
                *part = json!({
                    "type": "document_url",
                    "document_url": part["file"]["file_data"].take(),
                    "document_name": part["file"]["filename"].take(),
                });
            }
        }
    }
}

fn apply_groq_options(
    body: &mut Value,
    options: Option<&ProviderOptions>,
    model: &str,
) -> AiResult<()> {
    let Some(options) = options.filter(|options| options.contains_key("tools")) else {
        return apply_provider_options(body, options, false);
    };
    let mut options = options.clone();
    let definitions = options
        .remove("tools")
        .ok_or(AiError::InvalidProviderOptions)?;
    let definitions: Vec<ProviderTool> =
        serde_json::from_value(definitions).map_err(|_| AiError::InvalidProviderOptions)?;
    let mut tools = Vec::new();
    for definition in definitions {
        let kind = match definition {
            ProviderTool::WebSearch { allowed_domains } if allowed_domains.is_empty() => {
                "browser_search"
            }
            ProviderTool::CodeExecution => "code_interpreter",
            _ => return Err(AiError::InvalidProviderOptions),
        };
        if !tools.contains(&kind) {
            tools.push(kind);
        }
    }
    if !tools.is_empty() && !matches!(model, "openai/gpt-oss-120b" | "openai/gpt-oss-20b") {
        return Err(AiError::EndpointNotSupported);
    }
    apply_provider_options(body, Some(&options), false)?;
    if !tools.is_empty() {
        body["tools"] = tools
            .into_iter()
            .map(|kind| json!({"type":kind}))
            .collect::<Vec<_>>()
            .into();
    }
    Ok(())
}

fn inline_groq_schema(body: &mut Value) -> AiResult<()> {
    let Some(format) = body
        .get("response_format")
        .filter(|format| format["type"] == "json_schema")
    else {
        return Ok(());
    };
    let schema = &format["json_schema"]["schema"];
    let instruction =
        format!("Return only a JSON object matching this schema when answering:\n{schema}");
    body.as_object_mut()
        .ok_or(AiError::InvalidSchema)?
        .remove("response_format");
    let messages = body["messages"]
        .as_array_mut()
        .ok_or(AiError::InvalidSchema)?;
    if let Some(system) = messages
        .first_mut()
        .filter(|message| message["role"] == "system")
    {
        let previous = system["content"].as_str().unwrap_or_default();
        system["content"] = format!("{previous}\n\n{instruction}").into();
    } else {
        messages.insert(0, json!({"role":"system","content":instruction}));
    }
    Ok(())
}

fn parse_native_chat(
    response: Response,
    parse_step: fn(Value) -> AiResult<StepResponse>,
) -> AiResult<ParsedText> {
    let result = parse_step(response.json().map_err(|_| AiError::InvalidResponse)?)?;
    Ok(ParsedText {
        text: result.text.ok_or(AiError::InvalidResponse)?,
        reasoning: result.reasoning,
        usage: result.usage,
        model: result.model,
        citations: result.citations,
        finish_reason: result.finish_reason,
        provider_tool_results: crate::provider_tool::provider_tool_results(
            result.provider_content.as_ref(),
        ),
        provider_content: result.provider_content,
    })
}

fn parse_chat(response: Response) -> AiResult<ParsedText> {
    let body = response.json().map_err(|_| AiError::InvalidResponse)?;
    if let Some(error) = chat_completion_error(&body) {
        return Err(error);
    }
    let response: ChatResponse =
        serde_json::from_value(body).map_err(|_| AiError::InvalidResponse)?;
    let choice = response
        .choices
        .into_iter()
        .next()
        .ok_or(AiError::InvalidResponse)?;
    let message = choice.message;
    if message.refusal.is_some_and(|refusal| !refusal.is_empty()) {
        return Err(AiError::Refused);
    }
    Ok(ParsedText {
        text: message.content.ok_or(AiError::InvalidResponse)?,
        reasoning: String::new(),
        usage: response.usage.map(Usage::from).unwrap_or_default(),
        model: response.model,
        citations: Vec::new(),
        finish_reason: FinishReason::from_wire(choice.finish_reason.as_deref()),
        provider_tool_results: Vec::new(),
        provider_content: None,
    })
}

pub(crate) fn public_summary_text(summary: &Value) -> Option<String> {
    let text: String = summary
        .as_array()?
        .iter()
        .filter(|part| part["type"] == "summary_text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    (!text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
mod retry_tests {
    use super::*;
    use http::{HeaderMap, HeaderValue, StatusCode};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn flex_capacity_honors_short_retry_only_for_groq() {
        for (protocol, retry_after, disposition, expected_calls) in [
            (OpenAiProtocol::Groq, "0", None, 2),
            (OpenAiProtocol::Groq, "0", Some("false"), 1),
            (OpenAiProtocol::Groq, "11", None, 1),
            (OpenAiProtocol::ChatCompletions, "0", None, 1),
        ] {
            let calls = AtomicUsize::new(0);
            let error =
                send_with_retry_after(TextEndpoint::ChatCompletions, Some(protocol), || async {
                    calls.fetch_add(1, Ordering::Relaxed);
                    let mut headers = HeaderMap::new();
                    headers.insert(
                        http::header::RETRY_AFTER,
                        HeaderValue::from_static(retry_after),
                    );
                    if let Some(disposition) = disposition {
                        headers.insert("x-should-retry", HeaderValue::from_static(disposition));
                    }
                    Ok(Response::new(
                        StatusCode::from_u16(498).unwrap(),
                        headers,
                        "{}",
                    ))
                })
                .await
                .err()
                .expect("夹具始终返回容量错误");
            assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
            assert_eq!(
                protocol.classify_capacity(error).allows_provider_failover(),
                matches!(protocol, OpenAiProtocol::Groq)
            );
        }
    }

    #[tokio::test]
    async fn mistral_capacity_codes_distinguish_overload_from_rate_limit() {
        for (protocol, code, expected) in [
            (
                OpenAiProtocol::Mistral,
                "3505",
                AiError::ProviderOverloaded(429),
            ),
            (
                OpenAiProtocol::Mistral,
                "3801",
                AiError::ProviderOverloaded(429),
            ),
            (
                OpenAiProtocol::Mistral,
                "1300",
                AiError::ProviderRateLimited,
            ),
            (
                OpenAiProtocol::ChatCompletions,
                "3505",
                AiError::ProviderRateLimited,
            ),
        ] {
            let calls = AtomicUsize::new(0);
            let error =
                send_with_retry_after(TextEndpoint::ChatCompletions, Some(protocol), || async {
                    calls.fetch_add(1, Ordering::Relaxed);
                    let mut headers = HeaderMap::new();
                    headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
                    Ok(Response::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        headers,
                        serde_json::json!({"code":code,"message":"private detail"}).to_string(),
                    ))
                })
                .await
                .err()
                .expect("夹具始终返回 HTTP 429");
            assert_eq!(calls.load(Ordering::Relaxed), 2);
            assert_eq!(error, expected);
            assert!(error.allows_provider_failover());
            assert!(!error.to_string().contains("private detail"));
        }
    }

    #[test]
    fn rate_limit_retry_prefers_milliseconds_within_existing_bound() {
        for (status, millis, seconds, body, expected) in [
            (429, "120", "9", "{}", Some(Duration::from_millis(120))),
            (429, "10000", "0", "{}", Some(Duration::from_secs(10))),
            (429, "10001", "0", "{}", None),
            (429, "18446744073709551616", "0", "{}", None),
            (429, "invalid", "2", "{}", Some(Duration::from_secs(2))),
            (
                429,
                "0",
                "0",
                r#"{"error":{"code":"insufficient_quota"}}"#,
                None,
            ),
            (503, "120", "2", "{}", Some(Duration::from_secs(2))),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert("retry-after-ms", HeaderValue::from_static(millis));
            headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static(seconds));
            let response = Response::new(StatusCode::from_u16(status).unwrap(), headers, body);
            assert_eq!(
                retry_after_delay(TextEndpoint::Responses, None, &response),
                expected
            );
        }
    }

    #[tokio::test]
    async fn explicit_no_retry_overrides_retry_after() {
        for (disposition, expected_calls) in [(Some("false"), 1), (None, 2)] {
            let calls = AtomicUsize::new(0);
            let result = send_with_retry_after(TextEndpoint::ChatCompletions, None, || async {
                let index = calls.fetch_add(1, Ordering::Relaxed);
                let mut headers = HeaderMap::new();
                headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
                if let Some(disposition) = disposition {
                    headers.insert("x-should-retry", HeaderValue::from_static(disposition));
                }
                let status = if index == 0 {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                };
                Ok(Response::new(status, headers, "{}"))
            })
            .await;
            assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
            assert_eq!(result.is_ok(), expected_calls == 2);
            if expected_calls == 1 {
                assert_eq!(result.err(), Some(AiError::ProviderOverloaded(503)));
            }
        }
    }

    #[tokio::test]
    async fn hard_quota_skips_retry_after_but_allows_failover() {
        for (body, expected_calls) in [
            (json!({"error":{"code":"credit_balance_exhausted"}}), 1),
            (json!({"error":{"type":"insufficient_quota"}}), 1),
            (json!({"error":{"code":"slow_down"}}), 2),
        ] {
            let calls = AtomicUsize::new(0);
            let error = send_with_retry_after(TextEndpoint::Responses, None, || async {
                calls.fetch_add(1, Ordering::Relaxed);
                let mut headers = HeaderMap::new();
                headers.insert(http::header::RETRY_AFTER, HeaderValue::from_static("0"));
                Ok(Response::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    headers,
                    body.to_string(),
                ))
            })
            .await
            .err()
            .expect("fixture returns an error");
            let expected = if expected_calls == 1 {
                AiError::ProviderInsufficientCredits(429)
            } else {
                AiError::ProviderRateLimited
            };
            assert_eq!(error, expected);
            assert!(error.allows_provider_failover());
            assert_eq!(calls.load(Ordering::Relaxed), expected_calls);
        }
    }
}
