use std::{collections::BTreeMap, sync::Arc, time::Duration};

use async_openai::types::embeddings::{CreateEmbeddingRequest, EmbeddingInput, EncodingFormat};
use http::HeaderMap;
use openrust::{
    http::{HttpFuture, client::Response},
    queue::{QueueError, QueueResult},
};
use serde::{Deserialize, Serialize};

use crate::{
    Ai, AiError, AiResult, FakeEmbeddingGateway, MediaQueueCatch, MediaQueueThen, ProviderOptions,
    ProviderTarget, QueuedEmbeddingsResponse, RecordedEmbeddings, RecordedQueuedEmbeddings, Usage,
    connection::{Connection, parse_headers},
    embedding_cache::{CacheOverride, EmbeddingCache},
    provider_options::apply_provider_options,
    text::validate,
};

pub(crate) mod retrieval;

pub struct Embeddings;

impl Embeddings {
    pub fn register_queue_then(
        name: impl Into<String>,
        callback: MediaQueueThen<EmbeddingsResponse>,
    ) -> QueueResult<()> {
        Ai::manager()
            .map_err(QueueError::execution)?
            .embeddings_queue_callbacks()
            .register_then(name, callback)
    }

    pub fn register_queue_catch(
        name: impl Into<String>,
        callback: MediaQueueCatch,
    ) -> QueueResult<()> {
        Ai::manager()
            .map_err(QueueError::execution)?
            .embeddings_queue_callbacks()
            .register_catch(name, callback)
    }

    pub async fn generate_multimodal(
        provider: Option<&str>,
        prompt: MultimodalEmbeddingsPrompt<'_>,
    ) -> AiResult<EmbeddingsResponse> {
        Self::generate_multimodal_with_options(provider, prompt, None).await
    }

    /// 向选定的多模态向量连接传递供应商请求字段。
    pub async fn generate_multimodal_with_options(
        provider: Option<&str>,
        prompt: MultimodalEmbeddingsPrompt<'_>,
        options: Option<&ProviderOptions>,
    ) -> AiResult<EmbeddingsResponse> {
        Self::generate_multimodal_with_headers(provider, prompt, options, &BTreeMap::new()).await
    }

    /// 为选定的多模态向量连接设置本次调用的请求头。
    pub async fn generate_multimodal_with_headers(
        provider: Option<&str>,
        prompt: MultimodalEmbeddingsPrompt<'_>,
        options: Option<&ProviderOptions>,
        headers: &BTreeMap<String, String>,
    ) -> AiResult<EmbeddingsResponse> {
        let headers = parse_headers(headers, "embeddings.headers")?;
        let manager = Ai::manager()?;
        if manager.embeddings_fake().is_some() {
            return Err(AiError::EndpointNotSupported);
        }
        manager
            .embedding_provider(provider)?
            .multimodal_embeddings_with_headers(prompt, options, &headers)
            .await
    }

    pub fn r#for(
        inputs: impl IntoIterator<Item = impl Into<String>>,
    ) -> AiResult<PendingEmbeddingsGeneration> {
        let inputs = inputs.into_iter().map(Into::into).collect::<Vec<_>>();
        if inputs.is_empty() || inputs.iter().any(|input| input.trim().is_empty()) {
            return Err(AiError::InvalidPrompt);
        }
        Ok(PendingEmbeddingsGeneration {
            inputs,
            dimensions: None,
            timeout: Duration::from_secs(30),
            cache: None,
            providers: Vec::new(),
            provider_options: BTreeMap::new(),
            headers: BTreeMap::new(),
        })
    }
    pub fn fake(
        responses: impl IntoIterator<Item = Vec<Vec<f32>>>,
    ) -> AiResult<Arc<FakeEmbeddingGateway>> {
        Ai::fake_embeddings(responses)
    }

    pub fn fake_with(
        resolve: impl Fn(&RecordedEmbeddings) -> AiResult<Vec<Vec<f32>>> + Send + Sync + 'static,
    ) -> AiResult<Arc<FakeEmbeddingGateway>> {
        Ok(Ai::manager()?.fake_embeddings_with(resolve))
    }

    pub fn is_faked() -> AiResult<bool> {
        Ai::embeddings_are_faked()
    }

    #[track_caller]
    pub fn assert_generated(predicate: impl Fn(&RecordedEmbeddings) -> bool) {
        Self::installed_fake().assert_generated(predicate);
    }

    #[track_caller]
    pub fn assert_not_generated(predicate: impl Fn(&RecordedEmbeddings) -> bool) {
        Self::installed_fake().assert_not_generated(predicate);
    }

    #[track_caller]
    pub fn assert_nothing_generated() {
        Self::installed_fake().assert_nothing_generated();
    }

    #[track_caller]
    pub fn assert_queued(predicate: impl Fn(&RecordedQueuedEmbeddings) -> bool) {
        Self::installed_fake().assert_queued(predicate);
    }

    #[track_caller]
    pub fn assert_not_queued(predicate: impl Fn(&RecordedQueuedEmbeddings) -> bool) {
        Self::installed_fake().assert_not_queued(predicate);
    }

    #[track_caller]
    pub fn assert_nothing_queued() {
        Self::installed_fake().assert_nothing_queued();
    }

    pub fn fake_embedding(dimensions: usize) -> AiResult<Vec<f32>> {
        crate::fake_embedding_gateway::fake_embedding(dimensions)
    }

    #[track_caller]
    fn installed_fake() -> Arc<FakeEmbeddingGateway> {
        Ai::manager()
            .expect("当前应用未装配 AI SDK")
            .embeddings_fake()
            .expect("请先安装 Embeddings Fake")
    }
}

/// 从一个字符串生成向量，可用于 Stringable 和查询构建器。
pub trait ToEmbeddings {
    fn to_embeddings(&self) -> HttpFuture<'_, AiResult<Vec<f32>>>;
}

impl<T: AsRef<str> + ?Sized> ToEmbeddings for T {
    fn to_embeddings(&self) -> HttpFuture<'_, AiResult<Vec<f32>>> {
        let text = self.as_ref();
        Box::pin(async move {
            Embeddings::r#for([text])?
                .generate()
                .await?
                .embeddings
                .into_iter()
                .next()
                .ok_or(AiError::InvalidResponse)
        })
    }
}

pub struct PendingEmbeddingsGeneration {
    inputs: Vec<String>,
    dimensions: Option<usize>,
    timeout: Duration,
    cache: Option<CacheOverride>,
    providers: Vec<ProviderTarget>,
    provider_options: BTreeMap<String, ProviderOptions>,
    headers: BTreeMap<String, BTreeMap<String, String>>,
}

impl PendingEmbeddingsGeneration {
    /// 按声明顺序尝试具名向量连接。
    pub fn with_providers(mut self, providers: impl IntoIterator<Item = ProviderTarget>) -> Self {
        self.providers = providers.into_iter().collect();
        self
    }

    /// 仅向对应的具名连接发送附加字段。
    pub fn with_provider_options(
        mut self,
        provider: impl Into<String>,
        options: ProviderOptions,
    ) -> Self {
        self.provider_options.insert(provider.into(), options);
        self
    }

    /// 为某条具名连接设置本次调用的附加请求头。
    pub fn with_headers(
        mut self,
        provider: impl Into<String>,
        headers: BTreeMap<String, String>,
    ) -> AiResult<Self> {
        parse_headers(&headers, "embeddings.headers")?;
        self.headers.insert(provider.into(), headers);
        Ok(self)
    }

    pub fn cache(mut self, seconds: Option<i64>, individually: Option<bool>) -> Self {
        let individually = if seconds.is_some_and(|seconds| seconds <= 0) {
            None
        } else {
            individually.or_else(|| self.cache.as_ref().and_then(|cache| cache.individually))
        };
        self.cache = Some(CacheOverride {
            seconds,
            individually,
        });
        self
    }

    pub fn dimensions(mut self, dimensions: usize) -> Self {
        self.dimensions = Some(dimensions);
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub async fn generate(self) -> AiResult<EmbeddingsResponse> {
        self.generate_with(None, None).await
    }

    pub fn queue(self) -> AiResult<QueuedEmbeddingsResponse> {
        self.queue_with(None, None)
    }

    pub fn queue_with(
        self,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> AiResult<QueuedEmbeddingsResponse> {
        self.validate(model)?;
        let providers = if provider.is_none() && model.is_none() {
            self.providers
        } else {
            Vec::new()
        };
        Ok(QueuedEmbeddingsResponse::embeddings(
            RecordedQueuedEmbeddings {
                inputs: self.inputs,
                dimensions: self.dimensions,
                timeout: self.timeout,
                provider: provider.map(str::to_owned),
                model: model.map(str::to_owned),
                cache: self.cache,
                providers,
                provider_options: self.provider_options,
                headers: self.headers,
            },
        ))
    }

    pub(crate) fn from_queued(prompt: RecordedQueuedEmbeddings) -> AiResult<Self> {
        let mut pending = Embeddings::r#for(prompt.inputs)?;
        pending.dimensions = prompt.dimensions;
        pending.timeout = prompt.timeout;
        pending.cache = prompt.cache;
        pending.providers = prompt.providers;
        pending.provider_options = prompt.provider_options;
        pending.headers = prompt.headers;
        Ok(pending)
    }

    fn validate(&self, model: Option<&str>) -> AiResult<()> {
        if self.dimensions == Some(0) || self.timeout.is_zero() {
            return Err(AiError::InvalidConfiguration(
                "embeddings 维度与超时必须大于零",
            ));
        }
        if model.is_some_and(|model| model.trim().is_empty()) {
            return Err(AiError::MissingModel);
        }
        Ok(())
    }

    pub async fn generate_with(
        self,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> AiResult<EmbeddingsResponse> {
        if provider.is_some() || model.is_some() || self.providers.is_empty() {
            return self.generate_attempt(provider, model, None).await;
        }
        let mut targets = self.providers.iter().peekable();
        while let Some(target) = targets.next() {
            let mut attempted_model = None;
            let result = self
                .generate_attempt(
                    Some(&target.provider),
                    target.model.as_deref(),
                    Some(&mut attempted_model),
                )
                .await;
            match result {
                Err(error) if targets.peek().is_some() && error.allows_provider_failover() => {
                    crate::events::dispatch_embeddings_failover(
                        crate::events::EmbeddingsFailedOver {
                            provider: target.provider.clone(),
                            model: attempted_model,
                            error,
                        },
                    )
                    .await;
                }
                result => return result,
            }
        }
        unreachable!("非空向量连接列表应返回最后一次尝试结果")
    }

    async fn generate_attempt(
        &self,
        provider: Option<&str>,
        model: Option<&str>,
        attempted_model: Option<&mut Option<String>>,
    ) -> AiResult<EmbeddingsResponse> {
        self.validate(model)?;
        let manager = Ai::manager()?;
        if let Some(fake) = manager.embeddings_fake() {
            let selected = manager.embedding_provider(provider).ok();
            let dimensions = self.dimensions.or_else(|| {
                selected
                    .as_ref()
                    .and_then(|provider| provider.default_embeddings_dimensions())
            });
            let model = model.map(str::to_owned).or_else(|| {
                selected
                    .as_ref()
                    .and_then(|provider| provider.default_embeddings_model().ok())
                    .map(str::to_owned)
            });
            if let Some(attempted_model) = attempted_model {
                attempted_model.clone_from(&model);
            }
            let provider = manager.embedding_provider_name(provider).ok();
            let provider_options = provider
                .as_ref()
                .and_then(|name| self.provider_options.get(name))
                .cloned()
                .unwrap_or_default();
            return fake.respond(RecordedEmbeddings {
                inputs: self.inputs.clone(),
                dimensions,
                timeout: self.timeout,
                provider,
                model,
                provider_options,
            });
        }
        let name = manager.embedding_provider_name(provider)?;
        let options = self
            .provider_options
            .get(&name)
            .filter(|options| !options.is_empty());
        let headers = self
            .headers
            .get(&name)
            .map(|headers| parse_headers(headers, "embeddings.headers"))
            .transpose()?
            .unwrap_or_default();
        let provider = manager.embedding_provider(provider)?;
        let model = match model {
            Some(model) => model,
            None => provider.default_embeddings_model()?,
        };
        let model = provider.normalize_embeddings_model(model)?;
        if let Some(attempted_model) = attempted_model {
            *attempted_model = Some(model.to_owned());
        }
        let prompt = EmbeddingsPrompt {
            inputs: &self.inputs,
            model,
            dimensions: provider.normalize_embeddings_dimensions(
                model,
                self.dimensions
                    .or_else(|| provider.default_embeddings_dimensions()),
            ),
            timeout: self.timeout,
        };
        if let Some(cache) = EmbeddingCache::resolve(
            manager.embedding_cache_config(),
            self.cache.clone(),
            provider.as_ref(),
            &headers,
        )? {
            return cache
                .generate(provider.as_ref(), prompt, options, &headers)
                .await;
        }
        provider
            .embeddings_with_headers(prompt, options, &headers)
            .await
    }
}

#[derive(Clone, Copy)]
pub struct EmbeddingsPrompt<'a> {
    pub inputs: &'a [String],
    pub model: &'a str,
    pub dimensions: Option<usize>,
    pub timeout: Duration,
}

/// 同一个输入的多个部分共同生成一个向量。
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum EmbeddingPart<'a> {
    Text(&'a str),
    Image(&'a crate::ImageAttachment),
    Document(&'a crate::DocumentAttachment),
    Audio(&'a crate::TranscriptionAudio),
    Video(&'a openrust::http::UploadedFile),
}

#[derive(Clone, Copy)]
pub struct MultimodalEmbeddingsPrompt<'a> {
    pub inputs: &'a [&'a [EmbeddingPart<'a>]],
    pub model: &'a str,
    pub dimensions: Option<usize>,
    pub timeout: Duration,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EmbeddingsResponse {
    pub embeddings: Vec<Vec<f32>>,
    pub usage: Usage,
    pub provider: String,
    pub model: String,
}

impl EmbeddingsResponse {
    pub fn len(&self) -> usize {
        self.embeddings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.embeddings.is_empty()
    }

    pub fn first(&self) -> Option<&[f32]> {
        self.embeddings.first().map(Vec::as_slice)
    }
}

impl<'a> IntoIterator for &'a EmbeddingsResponse {
    type Item = &'a Vec<f32>;
    type IntoIter = std::slice::Iter<'a, Vec<f32>>;

    fn into_iter(self) -> Self::IntoIter {
        self.embeddings.iter()
    }
}

impl IntoIterator for EmbeddingsResponse {
    type Item = Vec<f32>;
    type IntoIter = std::vec::IntoIter<Vec<f32>>;

    fn into_iter(self) -> Self::IntoIter {
        self.embeddings.into_iter()
    }
}

pub trait EmbeddingProvider: Send + Sync {
    fn multimodal_embeddings<'a>(
        &'a self,
        _prompt: MultimodalEmbeddingsPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn multimodal_embeddings_with_options<'a>(
        &'a self,
        prompt: MultimodalEmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        if options.is_some_and(|options| !options.is_empty()) {
            return Box::pin(async { Err(AiError::InvalidProviderOptions) });
        }
        self.multimodal_embeddings(prompt)
    }

    fn multimodal_embeddings_with_headers<'a>(
        &'a self,
        prompt: MultimodalEmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
        headers: &'a HeaderMap,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        if !headers.is_empty() {
            return Box::pin(async { Err(AiError::InvalidConfiguration("embeddings.headers")) });
        }
        self.multimodal_embeddings_with_options(prompt, options)
    }

    fn name(&self) -> &str;
    fn default_embeddings_model(&self) -> AiResult<&str>;
    fn default_embeddings_dimensions(&self) -> Option<usize>;

    fn normalize_embeddings_model<'a>(&self, model: &'a str) -> AiResult<&'a str> {
        Ok(model)
    }

    fn normalize_embeddings_dimensions(
        &self,
        _model: &str,
        dimensions: Option<usize>,
    ) -> Option<usize> {
        dimensions
    }

    /// 由驱动提供连接隔离标识。返回 None 时仅调用上游。
    fn embeddings_cache_namespace(&self) -> AiResult<Option<String>> {
        Ok(None)
    }

    fn embeddings<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>>;

    /// 支持附加请求字段的驱动可覆写此入口。
    fn embeddings_with_options<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        if options.is_some_and(|options| !options.is_empty()) {
            return Box::pin(async { Err(AiError::InvalidProviderOptions) });
        }
        self.embeddings(prompt)
    }

    /// 支持调用级 HTTP 请求头的驱动可覆写此入口。
    fn embeddings_with_headers<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
        headers: &'a HeaderMap,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        if !headers.is_empty() {
            return Box::pin(async { Err(AiError::InvalidConfiguration("embeddings.headers")) });
        }
        self.embeddings_with_options(prompt, options)
    }
}

pub(crate) struct OpenAiEmbeddingProvider {
    connection: Arc<Connection>,
    mistral: bool,
}

impl OpenAiEmbeddingProvider {
    pub(crate) fn new(connection: Arc<Connection>, mistral: bool) -> Self {
        Self {
            connection,
            mistral,
        }
    }
}

impl EmbeddingProvider for OpenAiEmbeddingProvider {
    fn name(&self) -> &str {
        self.connection.name()
    }

    fn default_embeddings_model(&self) -> AiResult<&str> {
        self.connection.default_embeddings_model()
    }

    fn default_embeddings_dimensions(&self) -> Option<usize> {
        self.connection.default_embeddings_dimensions()
    }

    fn embeddings_cache_namespace(&self) -> AiResult<Option<String>> {
        let namespace = if self.mistral {
            "mistral-embeddings"
        } else {
            "openai-embeddings"
        };
        self.connection.request_namespace(namespace).map(Some)
    }

    fn embeddings<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        self.embeddings_with_options(prompt, None)
    }

    fn embeddings_with_options<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        Box::pin(async move {
            self.embeddings_with_headers(prompt, options, &HeaderMap::new())
                .await
        })
    }

    fn embeddings_with_headers<'a>(
        &'a self,
        prompt: EmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
        headers: &'a HeaderMap,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        Box::pin(async move {
            if prompt.inputs.is_empty() || prompt.inputs.iter().any(|input| input.trim().is_empty())
            {
                return Err(AiError::InvalidPrompt);
            }
            let mut body = if self.mistral {
                serde_json::json!({"model": prompt.model, "input": prompt.inputs})
            } else {
                let dimensions = prompt
                    .dimensions
                    .map(u32::try_from)
                    .transpose()
                    .map_err(|_| AiError::InvalidConfiguration("embeddings.dimensions"))?;
                serde_json::to_value(CreateEmbeddingRequest {
                    model: prompt.model.into(),
                    input: EmbeddingInput::StringArray(prompt.inputs.to_vec()),
                    encoding_format: Some(EncodingFormat::Float),
                    dimensions,
                    ..Default::default()
                })
                .map_err(|_| AiError::InvalidPrompt)?
            };
            if options.is_some_and(|options| {
                options.contains_key("dimensions") || options.contains_key("encoding_format")
            }) {
                return Err(AiError::InvalidProviderOptions);
            }
            apply_provider_options(&mut body, options, false)?;
            let response = self
                .connection
                .send_embeddings(&body, prompt.timeout, headers)
                .await?;
            parse_embeddings(validate(Ok(response))?, self.name(), prompt)
        })
    }
}

fn parse_embeddings(
    response: Response,
    provider: &str,
    prompt: EmbeddingsPrompt<'_>,
) -> AiResult<EmbeddingsResponse> {
    #[derive(Deserialize)]
    struct Payload {
        data: Vec<IndexedVector>,
        model: Option<String>,
        usage: Option<TokenUsage>,
    }

    #[derive(Deserialize)]
    struct TokenUsage {
        prompt_tokens: Option<u64>,
    }

    let payload: Payload = response.json().map_err(|_| AiError::InvalidResponse)?;
    let embeddings = indexed_vectors(payload.data, prompt.inputs.len())?;
    if !valid_vectors(&embeddings, prompt.inputs.len(), prompt.dimensions) {
        return Err(AiError::InvalidResponse);
    }
    Ok(EmbeddingsResponse {
        embeddings,
        usage: Usage {
            prompt_tokens: payload.usage.and_then(|usage| usage.prompt_tokens),
            completion_tokens: None,
            ..Usage::default()
        },
        provider: provider.into(),
        model: payload.model.unwrap_or_else(|| prompt.model.into()),
    })
}

#[derive(Deserialize)]
struct IndexedVector {
    index: usize,
    embedding: Vec<f32>,
}

fn indexed_vectors(data: Vec<IndexedVector>, count: usize) -> AiResult<Vec<Vec<f32>>> {
    if data.len() != count {
        return Err(AiError::InvalidResponse);
    }
    let mut vectors = vec![None; count];
    for vector in data {
        let slot = vectors
            .get_mut(vector.index)
            .ok_or(AiError::InvalidResponse)?;
        if slot.is_some() {
            return Err(AiError::InvalidResponse);
        }
        *slot = Some(vector.embedding);
    }
    vectors
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(AiError::InvalidResponse)
}

pub(crate) fn valid_vectors(
    embeddings: &[Vec<f32>],
    count: usize,
    dimensions: Option<usize>,
) -> bool {
    embeddings.len() == count
        && embeddings.first().is_some_and(|first| {
            let dimensions = dimensions.or(Some(first.len()));
            embeddings
                .iter()
                .all(|vector| valid_vector(vector, dimensions))
        })
}

pub(crate) fn valid_vector(vector: &[f32], dimensions: Option<usize>) -> bool {
    !vector.is_empty()
        && dimensions.is_none_or(|dimensions| dimensions == vector.len())
        && vector.iter().all(|value| value.is_finite())
}
