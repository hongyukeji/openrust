//! AI SDK。
#![forbid(unsafe_code)]
#![recursion_limit = "256"]

use std::sync::Arc;

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::query::embeddings::Embeddings as QueryEmbeddings,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

mod agent;
mod agent_broadcast;
mod agent_queue;
mod agent_tool;
mod anthropic;
mod approval_store;
mod approval_turn;
mod approvals;
mod ark_videos;
mod attachment_storage;
mod attachments;
mod audio;
extern crate self as openrust_ai;

/// 当前构建是否包含 AWS Bedrock 驱动。
pub const BEDROCK_ENABLED: bool = cfg!(feature = "bedrock");

#[cfg(feature = "bedrock")]
mod bedrock;
pub mod classification;
#[path = "../config/ai.rs"]
mod configuration;
mod connection;
mod console;
mod conversation_store;
mod conversation_stream;
mod conversation_title;
mod conversations;
mod database_embeddings;
mod eleven;
mod embedding_cache;
mod embeddings;
mod error;
pub mod events;
mod facade;
mod fake;
mod fake_embedding_gateway;
mod fake_media;
mod fake_reranking_gateway;
mod files;
mod gemini;
mod gemini_batches;
mod gemini_caches;
mod generation_options;
mod image;
mod live;
mod load_skill;
mod localization;
mod manager;
mod mcp_tool;
mod media_queue;
mod media_storage;
mod messages;
mod middleware;
mod models;
mod native_tool_stream;
mod oauth;
mod ollama;
mod on_demand;
mod provider_options;
mod provider_replay;
mod provider_tool;
mod request_context;
mod reranking;
mod similarity_search;
mod skill;
mod step;
mod stores;
mod streaming;
mod structured;
mod summarize;
mod text;
mod tool_choice;
mod tool_protocol;
mod tool_stream;
mod tool_stream_protocol;
mod tools;
mod transcription;
mod usage;
mod vertex_batch_jobs;
mod vertex_batch_provider;
mod xai;
mod xai_custom_voices;
mod xai_realtime;
mod xai_videos;

pub use agent::{Agent, AnonymousAgent, PromptOptions, ProviderTarget, agent};
pub use agent_queue::{AgentQueueCatch, AgentQueueThen, QueueableAgent, QueuedAgentResponse};
pub use agent_tool::{AgentTool, CanActAsTool};
pub use approval_turn::{ApprovalResponse, PendingToolApprovals};
pub use approvals::{Approval, Decision, Decisions, PendingApproval};
pub use attachments::{Attachment, DocumentAttachment, ProviderFileAttachment};
pub use audio::{
    Audio, AudioFormat, AudioPrompt, AudioProvider, AudioResponse, AudioVoice,
    PendingAudioGeneration, ToAudio,
};
pub use classification::{
    Classification, ClassificationPrompt, ClassificationProvider, ClassificationResponse,
    ClassificationUsage, DecideOptions, Decides, DecidesBetween, DecidesText,
    FakeClassificationGateway, FakeClassificationResult, PendingClassification,
    RecordedClassification,
};
pub use configuration::load as default_config;
pub use conversation_store::{
    ConversationMessageStatus, ConversationPage, ConversationParticipant, ConversationStore,
    DatabaseConversationStore, StoredMessage,
};
pub use conversation_title::ConversationTitleAgent;
pub use conversations::{ConversationResponse, PendingConversation, RemembersConversations};
pub use embeddings::{
    EmbeddingPart, EmbeddingProvider, Embeddings, EmbeddingsPrompt, EmbeddingsResponse,
    MultimodalEmbeddingsPrompt, PendingEmbeddingsGeneration, ToEmbeddings,
};
pub use error::{AiError, AiResult};
pub use facade::Ai;
pub use fake::{FakeTextGateway, FakeTextResult, RecordedPrompt, RecordedQueuedPrompt};
pub use fake_embedding_gateway::{FakeEmbeddingGateway, RecordedEmbeddings};
pub use fake_media::{
    FakeAudioGateway, FakeImageGateway, FakeTranscriptionGateway, FakeTranscriptionResult,
    RecordedAudio, RecordedImage, RecordedTranscription,
};
pub use fake_reranking_gateway::{FakeRerankingGateway, FakeRerankingResult, RecordedReranking};
pub use files::{
    FakeFileGateway, FileInfo, FilePage, FileProvider, FileResponse, FileUpload, Files,
    ProviderFilePage, RecordedFileDeletion, RecordedFileUpload,
};
pub use gemini_batches::{
    GeminiBatch, GeminiBatchGateway, GeminiBatchPage, GeminiBatchRequest, GeminiBatches,
};
pub use gemini_caches::{
    GeminiCacheExpiration, GeminiCacheGateway, GeminiCacheRequest, GeminiCachedContent,
    GeminiCachedContentPage, GeminiCaches,
};
pub use generation_options::TextGenerationOptions;
pub use image::{
    GeneratedImage, Image, ImageAttachment, ImageFormat, ImagePrompt, ImageProvider, ImageResponse,
    ImageUsage, PendingImageGeneration,
};
pub use live::{LiveCall, LiveGateway, LiveProtocol};
pub use load_skill::LoadSkill;
pub use manager::AiManager;
pub use mcp_tool::{McpServerTool, McpTool};
pub use media_queue::{
    MediaQueueCatch, MediaQueueThen, QueuedAudioResponse, QueuedAudioSource,
    QueuedEmbeddingsResponse, QueuedImageResponse, QueuedMediaResponse, QueuedMediaSource,
    QueuedTranscriptionResponse, RecordedQueuedEmbeddings, RecordedQueuedImage,
    RecordedQueuedTranscription,
};
pub use messages::{AgentPrompt, ComposedAgentPrompt, Message, MessageRole};
pub use middleware::{
    AgentMiddleware, NextStep, NextStreamStep, PendingStep, StepResult, Stop, StopCondition,
};
pub use models::{ModelCatalog, ModelInfo};
pub use provider_options::ProviderOptions;
pub use provider_tool::{ProviderTool, ProviderToolResult};
pub use request_context::{
    INVOCATION_HEADER, MODEL_TURN_HEADER, PARENT_INVOCATION_HEADER, PARENT_MODEL_TURN_HEADER,
    PARENT_TOOL_INVOCATION_HEADER,
};
pub use reranking::{
    PendingReranking, RankedDocument, Reranking, RerankingOptions, RerankingPrompt,
    RerankingProvider, RerankingResponse, Reranks,
};
pub use similarity_search::SimilaritySearch;
pub use skill::{Skill, SkillSource};
pub use step::{FinishReason, Step};
pub use stores::{
    FakeStoreGateway, ProviderStoreFilePage, ProviderStorePage, RecordedStoreCreation,
    RecordedStoreDeletion, Store, StoreFile, StoreFileCounts, StoreFileInfo, StoreFilePage,
    StoreInfo, StoreOptions, StorePage, StoreProvider, Stores,
};
pub use streaming::{
    AgentEventStream, AgentUserInteractionProtocol, ChildAgentActivity, ReasoningPart, StreamEvent,
    StreamEventData, StreamProtocol, StreamableAgentResponse, StreamedAgentResponse, UrlCitation,
    VercelDataProtocol,
};
pub use structured::{
    HasStructuredOutput, StructuredAgentResponse, StructuredAnonymousAgent, StructuredOutput,
};
pub use summarize::{SummarizeAgent, Summarizes, SummarizesText};
pub use text::{AgentResponse, Meta, TextEndpoint, TextModelTier, TextPrompt, TextProvider};
pub use vertex_batch_jobs::{VertexBatchJobs, VertexBatchObjects};
pub use vertex_batch_provider::VertexBatchProvider;

/// Chat Completions 中供支持签名推理的连接续轮使用的字段。
pub const CHAT_REASONING_REPLAY: &str = "reasoning_replay";
pub use ark_videos::ArkVideoGateway;
pub use tool_choice::ToolChoice;
pub use tools::{
    StepEvent, StepEventStream, StepResponse, StepTextGateway, Tool, ToolCall, ToolDefinition,
    ToolRequest, ToolResult, ToolStep,
};
pub use usage::{Usage, XaiSearchUsage};
pub use xai_custom_voices::{XaiCustomVoiceGateway, XaiCustomVoiceRequest};
pub use xai_realtime::XaiRealtimeGateway;
pub use xai_videos::{XaiVideoGateway, XaiVideoOperation};

pub use transcription::{
    PendingTranscriptionGeneration, Transcription, TranscriptionAudio, TranscriptionPrompt,
    TranscriptionProvider, TranscriptionResponse, TranscriptionSegment, TranscriptionUsage,
};

pub struct AiServiceProvider;

impl ServiceProvider for AiServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        if config.get("ai").is_none() {
            self.merge_startup_config(config, default_config(env)?, "ai")?;
        }
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let owner = Arc::new(());
            let scope_owner = owner.clone();
            app.container().scoped(move |_| {
                Ok(Arc::new(on_demand::OnDemandProviders::new(
                    scope_owner.clone(),
                )))
            })?;
            app.container().singleton(move |container| {
                Ok(Arc::new(
                    AiManager::with_http(
                        container.get("config")?,
                        container.make()?,
                        container.make()?,
                    )
                    .with_scope_owner(owner.clone()),
                ))
            })?;
            app.container().singleton_if::<QueryEmbeddings, _>(|_| {
                Ok(Arc::new(
                    QueryEmbeddings::new(database_embeddings::DatabaseEmbeddingProvider)
                        .without_cache(),
                ))
            })?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_bundled_translations_from(app, localization::RESOURCES, "ai")
                .await?;
            self.commands(app, console::register);
            let queue = app.container().make::<openrust::queue::QueueManager>()?;
            AnonymousAgent::register_queue(&queue)?;
            media_queue::register(&queue)?;
            let config = &[("config/ai.rs", include_bytes!("../config/ai.rs").as_slice())];
            self.publishes(app, config, "ai")?;
            self.publishes(app, config, "ai-config")?;
            self.publishes_migrations(
                app,
                &[(
                    "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
                    include_bytes!("../database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs"),
                )],
                "ai-migrations",
            )?;
            self.publishes(app, console::STUBS, "ai-stubs")
        })
    }
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AiServiceProvider)]
}
