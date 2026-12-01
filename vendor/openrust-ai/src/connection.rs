use std::{collections::BTreeMap, sync::Arc, time::Duration};

use http::{HeaderMap, HeaderName, HeaderValue};

use openrust::{
    config::Environment,
    http::client::{Factory, PendingRequest, Response},
    support::Str,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    AiError, AiResult, ModelCatalog, TextEndpoint, TextModelTier,
    models::ListedModel,
    text::{OpenAiProtocol, send_with_retry_after, transport_error},
};

#[derive(Default, Deserialize)]
struct Models {
    #[serde(default)]
    text: TextModels,
    embeddings: Option<EmbeddingModels>,
    reranking: Option<DefaultModel>,
    images: Option<DefaultModel>,
    audio: Option<DefaultModel>,
    transcription: Option<DefaultModel>,
    classification: Option<ClassificationModels>,
}

#[derive(Default, Deserialize)]
struct TextModels {
    default: Option<String>,
    cheapest: Option<String>,
    smartest: Option<String>,
    #[serde(default)]
    ids: Vec<String>,
}

#[derive(Deserialize)]
struct EmbeddingModels {
    default: Option<String>,
    dimensions: Option<usize>,
}

#[derive(Deserialize)]
struct DefaultModel {
    default: Option<String>,
}

#[derive(Deserialize)]
struct ClassificationModels {
    default: Option<String>,
    protocol: Option<ClassificationProtocol>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum ClassificationProtocol {
    OpenrouterDecisions,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum FileConfiguration {
    Enabled(bool),
    Protocol(FileProtocol),
}

#[derive(Deserialize)]
enum FileProtocol {
    #[serde(rename = "openrouter")]
    OpenRouter,
}

#[derive(Deserialize)]
enum ImageApi {
    #[serde(rename = "openrouter")]
    OpenRouter,
}

#[derive(Deserialize)]
struct Configuration {
    name: String,
    url: String,
    #[serde(default)]
    key_env: Option<String>,
    oauth_client_credentials: Option<crate::oauth::ClientCredentialsConfig>,
    oauth_refresh_token: Option<crate::oauth::ClientCredentialsConfig>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    forward_usage_context: bool,
    chat_stream_usage: Option<bool>,
    transcription_diarization: Option<bool>,
    #[serde(default)]
    gemini_interactions: bool,
    live: Option<crate::LiveProtocol>,
    #[serde(default)]
    ark_video_tasks: bool,
    #[serde(default)]
    ark_tokenization: bool,
    #[serde(default)]
    kimi_token_estimation: bool,
    #[serde(default)]
    glm_tokenizer: bool,
    dashscope_tokenizer_url: Option<String>,
    #[serde(default)]
    alpha_search: AlphaSearchProtocol,
    #[serde(default)]
    models: Models,
    #[serde(default)]
    files: Option<FileConfiguration>,
    image_api: Option<ImageApi>,
    #[serde(default)]
    stores: bool,
    default_file_purpose: Option<String>,
    #[serde(default = "default_store")]
    store: bool,
    #[serde(default = "anthropic_version")]
    version: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum AlphaSearchProtocol {
    #[default]
    Native,
    Responses,
}

fn default_store() -> bool {
    true
}

fn anthropic_version() -> String {
    "2023-06-01".into()
}

#[derive(Clone, Copy)]
pub(crate) enum Authorization {
    Bearer,
    ApiKey,
    Anthropic,
    AnthropicBearer,
    Gemini,
    ElevenLabs,
}

pub(crate) struct Connection {
    config: Configuration,
    environment: Arc<Environment>,
    http: Arc<Factory>,
    authorization: Authorization,
    headers: HeaderMap,
    resource_scope: Arc<()>,
    oauth: Option<Arc<crate::oauth::ClientCredentials>>,
}

impl Connection {
    pub(crate) fn chat_stream_usage(&self) -> bool {
        self.config.chat_stream_usage.unwrap_or(true)
    }

    pub(crate) async fn revoke_oauth_refresh_token(&self) -> AiResult<()> {
        self.oauth
            .as_ref()
            .ok_or(AiError::EndpointNotSupported)?
            .revoke()
            .await
    }

    pub(crate) fn ark_video_tasks(&self) -> bool {
        self.config.ark_video_tasks
    }

    pub(crate) fn ark_tokenization(&self) -> bool {
        self.config.ark_tokenization
    }

    pub(crate) fn kimi_token_estimation(&self) -> bool {
        self.config.kimi_token_estimation
    }

    pub(crate) fn glm_tokenizer(&self) -> bool {
        self.config.glm_tokenizer
    }

    pub(crate) fn dashscope_tokenizer_url(&self) -> Option<&str> {
        self.config.dashscope_tokenizer_url.as_deref()
    }

    pub(crate) fn new(
        config: Value,
        environment: Arc<Environment>,
        http: Arc<Factory>,
        authorization: Authorization,
    ) -> AiResult<Self> {
        let config: Configuration = serde_json::from_value(config)
            .map_err(|_| AiError::InvalidConfiguration("providers.<name>"))?;
        if config
            .models
            .embeddings
            .as_ref()
            .and_then(|models| models.dimensions)
            == Some(0)
        {
            return Err(AiError::InvalidConfiguration(
                "providers.<name>.models.embeddings.dimensions",
            ));
        }
        if let Some(purpose) = &config.default_file_purpose {
            crate::files::validate_id(purpose).map_err(|_| {
                AiError::InvalidConfiguration("providers.<name>.default_file_purpose")
            })?;
        }
        validate_base_url(&config.url, "providers.<name>.url")?;
        if let Some(url) = &config.dashscope_tokenizer_url {
            validate_base_url(url, "providers.<name>.dashscope_tokenizer_url")?;
        }
        let oauth = match (
            &config.oauth_client_credentials,
            &config.oauth_refresh_token,
        ) {
            (Some(_), Some(_)) => {
                return Err(AiError::InvalidConfiguration("providers.<name>.oauth"));
            }
            (None, None) => None,
            (Some(oauth), None) | (None, Some(oauth)) => {
                if !matches!(authorization, Authorization::Bearer) || config.key_env.is_some() {
                    return Err(AiError::InvalidConfiguration("providers.<name>.oauth"));
                }
                Some(Arc::new(oauth.build(
                    &config.name,
                    &config.url,
                    config.oauth_refresh_token.is_some(),
                    environment.clone(),
                    http.clone(),
                )?))
            }
        };
        let headers = configured_headers(&config.headers)?;
        Ok(Self {
            authorization,
            headers,
            resource_scope: Arc::new(()),
            config,
            environment,
            http,
            oauth,
        })
    }

    pub(crate) fn request(&self, timeout: Option<Duration>) -> AiResult<PendingRequest> {
        self.request_with_headers(timeout, self.headers.clone())
    }

    pub(crate) fn request_with_overrides(
        &self,
        timeout: Option<Duration>,
        overrides: &HeaderMap,
    ) -> AiResult<PendingRequest> {
        let mut headers = self.headers.clone();
        for (name, value) in overrides {
            if reserved_header(name) || overrides.get_all(name).iter().count() > 1 {
                return Err(AiError::InvalidConfiguration("embeddings.headers"));
            }
            let mut value = value.clone();
            value.set_sensitive(true);
            headers.insert(name.clone(), value);
        }
        self.request_with_headers(timeout, headers)
    }

    fn request_with_headers(
        &self,
        timeout: Option<Duration>,
        headers: HeaderMap,
    ) -> AiResult<PendingRequest> {
        let mut request = self
            .http
            .pending_request()
            .base_url(&self.config.url)
            .without_redirecting()
            .replace_headers(headers)
            .redact_payload()
            .timeout(timeout.unwrap_or(Duration::from_secs(60)));
        if self.config.forward_usage_context
            && let Some(headers) = crate::request_context::headers()
        {
            request = request.replace_headers(headers);
        }
        if matches!(
            self.authorization,
            Authorization::Anthropic | Authorization::AnthropicBearer
        ) {
            request = request.with_header(
                "anthropic-version".parse().expect("valid header name"),
                self.config
                    .version
                    .parse()
                    .map_err(|_| AiError::InvalidConfiguration("providers.<name>.version"))?,
            );
        }
        if let Some(oauth) = &self.oauth {
            request = oauth.authorize(request);
        } else if let Some(token) = self.credential()? {
            let api_key_header = match self.authorization {
                Authorization::Bearer | Authorization::AnthropicBearer => None,
                Authorization::ApiKey => Some("api-key"),
                Authorization::Anthropic => Some("x-api-key"),
                Authorization::Gemini => Some("x-goog-api-key"),
                Authorization::ElevenLabs => Some("xi-api-key"),
            };
            request = if let Some(name) = api_key_header {
                let mut value: http::HeaderValue = token
                    .parse()
                    .map_err(|_| AiError::InvalidConfiguration("providers.<name>.key_env"))?;
                value.set_sensitive(true);
                request.with_header(name.parse().expect("valid header name"), value)
            } else {
                request.with_token(token)
            };
        }
        Ok(request)
    }

    pub(crate) async fn alpha_search(
        &self,
        body: &Value,
        query: Option<&str>,
        metadata: Option<HeaderValue>,
        session: Option<&str>,
    ) -> AiResult<Response> {
        let endpoint = self.alpha_search_endpoint();
        let mut headers = self.headers.clone();
        for name in [
            "openai-beta",
            "responses-lite",
            "x-codex-responses-lite",
            "session_id",
            "session-id",
            "conversation_id",
            "conversation-id",
            "x-codex-beta-features",
            "x-codex-turn-state",
        ] {
            headers.remove(name);
        }
        if let Some(metadata) = metadata {
            headers.entry("x-codex-turn-metadata").or_insert(metadata);
        }
        let (url, accept) = if endpoint == TextEndpoint::Responses {
            if let Some(session) = session {
                let session = HeaderValue::from_str(session).map_err(|_| AiError::InvalidPrompt)?;
                headers.insert("session_id", session.clone());
                headers.insert("conversation_id", session);
            }
            headers.insert(
                "openai-beta",
                HeaderValue::from_static("responses=experimental"),
            );
            (endpoint.path().to_owned(), "text/event-stream")
        } else {
            let path = endpoint.path();
            (
                query.map_or_else(|| path.to_owned(), |query| format!("{path}?{query}")),
                "application/json",
            )
        };
        self.request_with_headers(None, headers)?
            .accept(HeaderValue::from_static(accept))
            .stream()
            .post(&url, body)
            .await
            .map_err(transport_error)
    }

    pub(crate) fn alpha_search_endpoint(&self) -> TextEndpoint {
        match self.config.alpha_search {
            AlphaSearchProtocol::Native => TextEndpoint::AlphaSearch,
            AlphaSearchProtocol::Responses => TextEndpoint::Responses,
        }
    }

    fn credential(&self) -> AiResult<Option<&str>> {
        self.config
            .key_env
            .as_ref()
            .map(|key| {
                self.environment
                    .get_utf8(key)
                    .map_err(|_| AiError::InvalidConfiguration("providers.<name>.key_env"))?
                    .filter(|token| !token.trim().is_empty())
                    .ok_or(AiError::MissingCredential)
            })
            .transpose()
    }

    pub(crate) fn request_namespace(&self, protocol: &str) -> AiResult<String> {
        if let Some(oauth) = &self.oauth {
            return self.namespace(protocol, Some(oauth.namespace()?));
        }
        let credential = self
            .credential()?
            .map(|token| format!("{:x}", Sha256::digest(token)));
        self.namespace(protocol, credential)
    }

    pub(crate) fn request_namespace_for_principal(
        &self,
        protocol: &str,
        principal: &str,
    ) -> AiResult<String> {
        self.credential()?.ok_or(AiError::MissingCredential)?;
        let identity = serde_json::to_string(&(self.config.key_env.as_deref(), principal))
            .map_err(|_| AiError::InvalidConfiguration("providers.<name>.key_env"))?;
        self.namespace(protocol, Some(identity))
    }

    fn namespace(&self, protocol: &str, credential: Option<String>) -> AiResult<String> {
        let connection = (self.name(), &self.config.url, protocol, credential);
        let identity = if self.headers.is_empty() {
            serde_json::to_vec(&connection)
        } else {
            serde_json::to_vec(&(connection, &self.config.headers))
        }
        .map_err(|_| AiError::InvalidConfiguration("providers.<name>"))?;
        Ok(format!("{:x}", Sha256::digest(identity)))
    }

    pub(crate) fn base_url(&self) -> &str {
        &self.config.url
    }

    pub(crate) fn live_protocol(&self) -> Option<crate::LiveProtocol> {
        match self.authorization {
            Authorization::Bearer => self.config.live,
            _ => None,
        }
    }

    pub(crate) fn validate_live_connection(&self) -> AiResult<crate::LiveProtocol> {
        let protocol = self.live_protocol().ok_or(AiError::EndpointNotSupported)?;
        if self.config.key_env.is_none() {
            return Err(AiError::MissingCredential);
        }
        if protocol == crate::LiveProtocol::Codex
            && (!self
                .headers
                .get("x-oai-attestation")
                .is_some_and(|value| value.to_str().is_ok_and(|value| !value.trim().is_empty()))
                || self.headers.contains_key("openai-beta"))
        {
            return Err(AiError::InvalidConfiguration("providers.<name>.headers"));
        }
        Ok(protocol)
    }

    pub(crate) fn live_request(&self) -> AiResult<PendingRequest> {
        let protocol = self.validate_live_connection()?;
        let mut request = self
            .request(None)?
            .max_response_bytes(crate::live::MAX_SIGNAL_BYTES);
        if protocol != crate::LiveProtocol::Codex {
            return Ok(request);
        }
        let mut headers = HeaderMap::new();
        headers.insert("openai-alpha", HeaderValue::from_static("quicksilver=v2"));
        for name in ["session-id", "thread-id"] {
            if !self.headers.contains_key(name) {
                let value = Str::uuid().map_err(|_| AiError::Transport)?.to_string();
                let value = HeaderValue::from_str(&value).map_err(|_| AiError::Transport)?;
                headers.insert(HeaderName::from_static(name), value);
            }
        }
        request = request.replace_headers(headers);
        Ok(request)
    }

    pub(crate) fn name(&self) -> &str {
        &self.config.name
    }

    pub(crate) fn default_text_model(&self) -> AiResult<&str> {
        self.config
            .models
            .text
            .default
            .as_deref()
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn text_model(&self, tier: TextModelTier) -> AiResult<&str> {
        let models = &self.config.models.text;
        let selected = match tier {
            TextModelTier::Default => None,
            TextModelTier::Cheapest => models.cheapest.as_deref(),
            TextModelTier::Smartest => models.smartest.as_deref(),
        };
        match selected.filter(|model| !model.trim().is_empty()) {
            Some(model) => Ok(model),
            None => self.default_text_model(),
        }
    }

    pub(crate) fn embeddings_configured(&self) -> bool {
        self.config.models.embeddings.is_some()
    }

    pub(crate) fn reranking_configured(&self) -> bool {
        self.config.models.reranking.is_some()
    }

    pub(crate) fn images_configured(&self) -> bool {
        self.config.models.images.is_some()
    }

    pub(crate) fn uses_openrouter_images(&self) -> bool {
        matches!(self.config.image_api, Some(ImageApi::OpenRouter))
    }

    pub(crate) fn audio_configured(&self) -> bool {
        self.config.models.audio.is_some()
    }

    pub(crate) fn transcription_configured(&self) -> bool {
        self.config.models.transcription.is_some()
    }

    pub(crate) fn transcription_diarization(&self) -> bool {
        self.config.transcription_diarization.unwrap_or(true)
    }

    pub(crate) fn default_audio_model(&self) -> AiResult<&str> {
        self.config
            .models
            .audio
            .as_ref()
            .and_then(|model| model.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn default_transcription_model(&self) -> AiResult<&str> {
        self.config
            .models
            .transcription
            .as_ref()
            .and_then(|model| model.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn classification_configured(&self) -> bool {
        self.config.models.classification.is_some()
    }

    pub(crate) fn uses_openrouter_decisions(&self) -> bool {
        self.config
            .models
            .classification
            .as_ref()
            .and_then(|model| model.protocol.as_ref())
            == Some(&ClassificationProtocol::OpenrouterDecisions)
    }

    pub(crate) fn default_classification_model(&self) -> AiResult<&str> {
        self.config
            .models
            .classification
            .as_ref()
            .and_then(|model| model.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn default_image_model(&self) -> AiResult<&str> {
        self.config
            .models
            .images
            .as_ref()
            .and_then(|models| models.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn default_reranking_model(&self) -> AiResult<&str> {
        self.config
            .models
            .reranking
            .as_ref()
            .and_then(|models| models.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn default_embeddings_model(&self) -> AiResult<&str> {
        self.config
            .models
            .embeddings
            .as_ref()
            .and_then(|models| models.default.as_deref())
            .filter(|model| !model.trim().is_empty())
            .ok_or(AiError::MissingModel)
    }

    pub(crate) fn default_embeddings_dimensions(&self) -> Option<usize> {
        self.config
            .models
            .embeddings
            .as_ref()
            .and_then(|models| models.dimensions)
    }

    pub(crate) fn resource_scope(&self) -> &Arc<()> {
        &self.resource_scope
    }

    pub(crate) fn stores_configured(&self) -> bool {
        self.config.stores
    }

    pub(crate) fn default_file_purpose(&self) -> &str {
        self.config
            .default_file_purpose
            .as_deref()
            .unwrap_or("user_data")
    }

    pub(crate) fn files_configured(&self) -> bool {
        matches!(&self.config.files, Some(FileConfiguration::Enabled(true)))
    }

    pub(crate) fn uses_openrouter_files(&self) -> bool {
        matches!(
            &self.config.files,
            Some(FileConfiguration::Protocol(FileProtocol::OpenRouter))
        )
    }

    pub(crate) fn gemini_interactions(&self) -> bool {
        self.config.gemini_interactions
    }

    pub(crate) fn store(&self) -> bool {
        self.config.store
    }

    pub(crate) fn configured_text_models(&self) -> impl Iterator<Item = &str> {
        let configured = &self.config.models.text;
        configured
            .default
            .iter()
            .chain(&configured.cheapest)
            .chain(&configured.smartest)
            .chain(&configured.ids)
            .map(String::as_str)
    }

    pub(crate) fn catalog(&self, discovered: AiResult<Vec<ListedModel>>) -> ModelCatalog {
        ModelCatalog::merge(discovered, self.configured_text_models().map(str::to_owned))
    }

    pub(crate) async fn send_sdk_text(
        &self,
        endpoint: TextEndpoint,
        body: &impl Serialize,
        stream: bool,
        timeout: Option<Duration>,
        protocol: Option<OpenAiProtocol>,
    ) -> AiResult<Response> {
        send_with_retry_after(endpoint, protocol, || async {
            let request = self
                .request(timeout)?
                .distinguish_connection_setup_failure();
            let response = Self::post(request, endpoint, body, stream).await?;
            if protocol.is_some_and(|protocol| protocol.rejects_credential(&response)) {
                return Err(AiError::ProviderAuthenticationFailed);
            }
            Ok(response)
        })
        .await
    }

    pub(crate) async fn send(
        &self,
        endpoint: TextEndpoint,
        body: &impl Serialize,
        stream: bool,
        timeout: Option<Duration>,
    ) -> AiResult<Response> {
        Self::post(self.request(timeout)?, endpoint, body, stream).await
    }

    pub(crate) async fn send_embeddings(
        &self,
        body: &impl Serialize,
        timeout: Duration,
        headers: &HeaderMap,
    ) -> AiResult<Response> {
        let request = self.request_with_overrides(Some(timeout), headers)?;
        Self::post(request, TextEndpoint::Embeddings, body, false).await
    }

    async fn post(
        mut request: PendingRequest,
        endpoint: TextEndpoint,
        body: &impl Serialize,
        stream: bool,
    ) -> AiResult<Response> {
        if stream {
            request = request.stream();
        }
        request
            .post(endpoint.path(), body)
            .await
            .map_err(transport_error)
    }
}

pub(crate) fn validate_base_url(value: &str, field: &'static str) -> AiResult<()> {
    let url = url::Url::parse(value).map_err(|_| AiError::InvalidConfiguration(field))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AiError::InvalidConfiguration(field));
    }
    Ok(())
}

fn configured_headers(headers: &BTreeMap<String, String>) -> AiResult<HeaderMap> {
    parse_headers(headers, "providers.<name>.headers")
}

pub(crate) fn parse_headers(
    headers: &BTreeMap<String, String>,
    field: &'static str,
) -> AiResult<HeaderMap> {
    let error = || AiError::InvalidConfiguration(field);
    let mut parsed = HeaderMap::new();
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| error())?;
        if reserved_header(&name) || parsed.contains_key(&name) {
            return Err(error());
        }
        let mut value: HeaderValue = value.parse().map_err(|_| error())?;
        value.set_sensitive(true);
        parsed.insert(name, value);
    }
    Ok(parsed)
}

fn reserved_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
            crate::request_context::INVOCATION_HEADER
                | crate::request_context::MODEL_TURN_HEADER
                | crate::request_context::PARENT_INVOCATION_HEADER
                | crate::request_context::PARENT_MODEL_TURN_HEADER
                | crate::request_context::PARENT_TOOL_INVOCATION_HEADER
                | "authorization"
                | "proxy-authorization"
                | "api-key"
                | "x-api-key"
                | "x-goog-api-key"
                | "xi-api-key"
                | "anthropic-version"
                | "accept"
                | "accept-encoding"
                | "host"
                | "proxy-connection"
                | "connection"
                | "content-length"
                | "content-type"
                | "te"
                | "trailer"
                | "transfer-encoding"
                | "upgrade"
    )
}
