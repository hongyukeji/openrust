use std::sync::Arc;

use openrust::{
    config::Environment,
    http::{
        HttpFuture,
        client::{Factory, Response},
    },
};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    AgentResponse, AiError, AiResult, TextEndpoint, TextPrompt, TextProvider, VertexBatchJobs,
    VertexBatchObjects,
    connection::{Authorization, Connection},
};

#[derive(Deserialize)]
struct Configuration {
    project: String,
    location: String,
    url: Option<String>,
    storage_url: Option<String>,
    storage_prefix: String,
    key_env: String,
    credential_identity: Option<String>,
}

/// 通过 AI Manager 装配的 Vertex 批预测连接。
pub struct VertexBatchProvider {
    connection: Connection,
    jobs: VertexBatchJobs,
    objects: VertexBatchObjects,
    namespace: String,
    credential_identity: Option<String>,
}

impl VertexBatchProvider {
    pub(crate) fn new(
        mut config: Value,
        environment: Arc<Environment>,
        http: Arc<Factory>,
    ) -> AiResult<Self> {
        let settings: Configuration = Configuration::deserialize(&config)
            .map_err(|_| AiError::InvalidConfiguration("providers.<name>.vertex"))?;
        if settings.key_env.trim().is_empty() {
            return Err(AiError::InvalidConfiguration("providers.<name>.key_env"));
        }
        if settings
            .credential_identity
            .as_ref()
            .is_some_and(|identity| {
                identity.is_empty()
                    || identity.len() > 255
                    || !identity.bytes().all(|byte| byte.is_ascii_graphic())
            })
        {
            return Err(AiError::InvalidConfiguration(
                "providers.<name>.credential_identity",
            ));
        }
        let jobs = if let Some(url) = settings.url {
            VertexBatchJobs::with_endpoint(&settings.project, &settings.location, &url)?
        } else {
            VertexBatchJobs::new(&settings.project, &settings.location)?
        };
        let objects = if let Some(url) = settings.storage_url {
            VertexBatchObjects::with_endpoint(&settings.storage_prefix, &url)?
        } else {
            VertexBatchObjects::new(&settings.storage_prefix)?
        };
        config["url"] = jobs.endpoint().into();
        let namespace = format!(
            "vertex-batches/{}/{}/{}/{}",
            settings.project,
            settings.location,
            settings.storage_prefix,
            objects.endpoint()
        );
        let connection = Connection::new(config, environment, http, Authorization::Bearer)?;
        Ok(Self {
            connection,
            jobs,
            objects,
            namespace,
            credential_identity: settings.credential_identity,
        })
    }

    pub fn batch_scope(&self) -> AiResult<String> {
        match &self.credential_identity {
            Some(identity) => self
                .connection
                .request_namespace_for_principal(&self.namespace, identity),
            None => self.connection.request_namespace(&self.namespace),
        }
    }

    pub async fn upload_input(&self, batch_id: &str, input: Vec<u8>) -> AiResult<String> {
        if !openrust::support::Str::is_ulid(batch_id) {
            return Err(AiError::InvalidPrompt);
        }
        let source = self
            .objects
            .object_uri(&format!("{batch_id}/input.jsonl"))?;
        self.objects
            .upload(self.connection.request(None)?, &source, input)
            .await?;
        Ok(source)
    }

    pub async fn create_uploaded(
        &self,
        batch_id: &str,
        model: &str,
        display_name: &str,
        source: &str,
    ) -> AiResult<Value> {
        if !openrust::support::Str::is_ulid(batch_id)
            || self
                .objects
                .object_uri(&format!("{batch_id}/input.jsonl"))?
                != source
        {
            return Err(AiError::InvalidFile);
        }
        let destination = self.objects.object_uri(&format!("{batch_id}/output"))? + "/";
        self.jobs
            .create_job(
                self.connection.request(None)?,
                model,
                display_name,
                source,
                &destination,
                true,
            )
            .await
    }

    /// 上传网关生成的 JSONL，并创建引用该文件的批预测任务。
    pub async fn submit(
        &self,
        batch_id: &str,
        model: &str,
        display_name: &str,
        input: Vec<u8>,
    ) -> AiResult<Value> {
        let source = self.upload_input(batch_id, input).await?;
        self.create_uploaded(batch_id, model, display_name, &source)
            .await
    }

    pub async fn get(&self, name: &str) -> AiResult<Value> {
        self.jobs.get(self.connection.request(None)?, name).await
    }

    pub async fn result_files(&self, batch_id: &str) -> AiResult<Vec<String>> {
        if !openrust::support::Str::is_ulid(batch_id) {
            return Err(AiError::InvalidFile);
        }
        let directory = self.objects.object_uri(&format!("{batch_id}/output"))? + "/";
        let mut cursor = None;
        let mut files = std::collections::BTreeSet::new();
        for _ in 0..8 {
            let (items, next) = self
                .objects
                .list(
                    self.connection.request(None)?,
                    &directory,
                    cursor.as_deref(),
                )
                .await?;
            files.extend(items.into_iter().filter(|uri| uri.ends_with(".jsonl")));
            if next.is_none() {
                return Ok(files.into_iter().collect());
            }
            if next == cursor {
                break;
            }
            cursor = next;
        }
        Err(AiError::InvalidResponse)
    }

    pub async fn download_result(
        &self,
        uri: &str,
    ) -> AiResult<openrust::http::client::ResponseStream> {
        self.objects
            .download(self.connection.request(None)?, uri)
            .await
    }

    pub async fn delete_result(&self, uri: &str) -> AiResult<bool> {
        self.objects
            .delete(self.connection.request(None)?, uri)
            .await
    }

    pub async fn cancel(&self, name: &str) -> AiResult<()> {
        self.jobs.cancel(self.connection.request(None)?, name).await
    }

    pub async fn delete(&self, name: &str) -> AiResult<()> {
        self.jobs.delete(self.connection.request(None)?, name).await
    }
}

impl TextProvider for VertexBatchProvider {
    fn name(&self) -> &str {
        self.connection.name()
    }

    fn default_text_model(&self) -> AiResult<&str> {
        Err(AiError::EndpointNotSupported)
    }

    fn supports_endpoint(&self, endpoint: TextEndpoint) -> bool {
        endpoint == TextEndpoint::GeminiCountTokens
    }

    fn relay(&self, endpoint: TextEndpoint, body: Value) -> HttpFuture<'_, AiResult<Response>> {
        Box::pin(async move {
            if !self.supports_endpoint(endpoint) {
                return Err(AiError::EndpointNotSupported);
            }
            let Value::Object(mut request) = body else {
                return Err(AiError::InvalidPrompt);
            };
            let model = request.remove("model").ok_or(AiError::MissingModel)?;
            let model = model.as_str().ok_or(AiError::MissingModel)?;
            let camel = request
                .remove("generateContentRequest")
                .filter(|value| !value.is_null());
            let snake = request
                .remove("generate_content_request")
                .filter(|value| !value.is_null());
            if camel.is_some() && snake.is_some() {
                return Err(AiError::InvalidPrompt);
            }
            if let Some(config) = camel.or(snake) {
                let Value::Object(config) = config else {
                    return Err(AiError::InvalidPrompt);
                };
                if request.values().any(|value| !value.is_null()) || config.contains_key("model") {
                    return Err(AiError::InvalidPrompt);
                }
                request = config;
            }
            self.jobs
                .count_tokens(
                    self.connection.request(None)?,
                    model,
                    Value::Object(request),
                )
                .await
        })
    }

    fn generate_text<'a>(
        &'a self,
        _prompt: TextPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<AgentResponse>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn vertex_batch_provider(&self) -> Option<&VertexBatchProvider> {
        Some(self)
    }
}
