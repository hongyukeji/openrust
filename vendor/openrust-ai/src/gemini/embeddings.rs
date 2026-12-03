use std::sync::Arc;

use http::HeaderMap;
use openrust::{http::HttpFuture, support::Str};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AiError, AiResult, EmbeddingPart, EmbeddingProvider, EmbeddingsPrompt, EmbeddingsResponse,
    MultimodalEmbeddingsPrompt, ProviderOptions, Usage,
    connection::Connection,
    embeddings::valid_vectors,
    provider_options::apply_provider_options,
    text::{transport_error, validate},
};

use super::validated_model_id;

pub(super) struct GeminiEmbeddingProvider(pub(super) Arc<Connection>);

impl EmbeddingProvider for GeminiEmbeddingProvider {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn default_embeddings_model(&self) -> AiResult<&str> {
        self.0.default_embeddings_model()
    }

    fn default_embeddings_dimensions(&self) -> Option<usize> {
        self.0.default_embeddings_dimensions()
    }

    fn normalize_embeddings_model<'a>(&self, model: &'a str) -> AiResult<&'a str> {
        validated_model_id(model)
    }

    fn embeddings_cache_namespace(&self) -> AiResult<Option<String>> {
        self.0
            .request_namespace("gemini-batch-embed-contents")
            .map(Some)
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
            self.batch(
                prompt
                    .inputs
                    .iter()
                    .map(|input| vec![json!({"text":input})]),
                prompt.model,
                prompt.dimensions,
                prompt.timeout,
                options,
                headers,
            )
            .await
        })
    }

    fn multimodal_embeddings<'a>(
        &'a self,
        prompt: MultimodalEmbeddingsPrompt<'a>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        self.multimodal_embeddings_with_options(prompt, None)
    }

    fn multimodal_embeddings_with_options<'a>(
        &'a self,
        prompt: MultimodalEmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        Box::pin(async move {
            self.multimodal_embeddings_with_headers(prompt, options, &HeaderMap::new())
                .await
        })
    }

    fn multimodal_embeddings_with_headers<'a>(
        &'a self,
        prompt: MultimodalEmbeddingsPrompt<'a>,
        options: Option<&'a ProviderOptions>,
        headers: &'a HeaderMap,
    ) -> HttpFuture<'a, AiResult<EmbeddingsResponse>> {
        Box::pin(async move {
            let mut media_bytes = 0usize;
            let inputs = prompt
                .inputs
                .iter()
                .map(|parts| {
                    if parts.is_empty() {
                        return Err(AiError::InvalidPrompt);
                    }
                    parts
                        .iter()
                        .map(|part| {
                            let video_content;
                            let (mime, bytes) = match part {
                                EmbeddingPart::Text(text) if !text.trim().is_empty() => {
                                    return Ok(json!({"text":text}));
                                }
                                EmbeddingPart::Image(image)
                                    if matches!(image.mime(), "image/png" | "image/jpeg") =>
                                {
                                    (image.mime(), image.content())
                                }
                                EmbeddingPart::Document(document)
                                    if document.mime() == "application/pdf" =>
                                {
                                    (document.mime(), document.content())
                                }
                                EmbeddingPart::Audio(audio)
                                    if matches!(audio.mime_type(), "audio/wav" | "audio/mpeg") =>
                                {
                                    (audio.mime_type(), audio.content())
                                }
                                EmbeddingPart::Video(video) => {
                                    let mime = match video.extension() {
                                        Some("mp4") => "video/mp4",
                                        Some("mov") => "video/quicktime",
                                        _ => return Err(AiError::InvalidPrompt),
                                    };
                                    video_content = video.get();
                                    (mime, video_content.as_ref())
                                }
                                _ => return Err(AiError::InvalidPrompt),
                            };
                            media_bytes = media_bytes.saturating_add(bytes.len());
                            if media_bytes >= crate::attachments::MAX_ATTACHMENT_BYTES {
                                return Err(AiError::MediaTooLarge);
                            }
                            Ok(json!({"inlineData":{"mimeType":mime,"data":Str::to_base64(bytes)}}))
                        })
                        .collect::<AiResult<Vec<Value>>>()
                })
                .collect::<AiResult<Vec<_>>>()?;
            self.batch(
                inputs.into_iter(),
                prompt.model,
                prompt.dimensions,
                prompt.timeout,
                options,
                headers,
            )
            .await
        })
    }
}

impl GeminiEmbeddingProvider {
    async fn batch(
        &self,
        inputs: impl ExactSizeIterator<Item = Vec<Value>>,
        model: &str,
        output_dimensions: Option<usize>,
        timeout: std::time::Duration,
        options: Option<&ProviderOptions>,
        headers: &HeaderMap,
    ) -> AiResult<EmbeddingsResponse> {
        let count = inputs.len();
        if count == 0 {
            return Err(AiError::InvalidPrompt);
        }
        let dimensions = output_dimensions
            .map(i32::try_from)
            .transpose()
            .map_err(|_| AiError::InvalidConfiguration("embeddings.dimensions"))?;
        if dimensions == Some(0) || timeout.is_zero() {
            return Err(AiError::InvalidConfiguration("embeddings.dimensions"));
        }
        let model = self.normalize_embeddings_model(model)?;
        if options.is_some_and(|options| {
            ["content", "outputDimensionality", "output_dimensionality"]
                .iter()
                .any(|field| options.contains_key(*field))
                || options.contains_key("embed_content_config")
                || options.get("embedContentConfig").is_some_and(|config| {
                    config.as_object().is_none_or(|config| {
                        config.contains_key("outputDimensionality")
                            || config.contains_key("output_dimensionality")
                    })
                })
        }) {
            return Err(AiError::InvalidProviderOptions);
        }
        let resource = format!("models/{model}");
        let requests = inputs
            .map(|parts| {
                let mut entry = json!({"model":resource, "content":{"parts":parts}});
                if let Some(dimensions) = dimensions {
                    entry["outputDimensionality"] = dimensions.into();
                }
                apply_provider_options(&mut entry, options, false)?;
                Ok(entry)
            })
            .collect::<AiResult<Vec<_>>>()?;
        let response = self
            .0
            .request_with_overrides(Some(timeout), headers)?
            .post(
                &format!("{resource}:batchEmbedContents"),
                &json!({"requests":requests}),
            )
            .await
            .map_err(transport_error)?;
        let payload: Payload = validate(Ok(response))?
            .json()
            .map_err(|_| AiError::InvalidResponse)?;
        let embeddings: Vec<_> = payload
            .embeddings
            .into_iter()
            .map(|embedding| embedding.values)
            .collect();
        if !valid_vectors(&embeddings, count, output_dimensions) {
            return Err(AiError::InvalidResponse);
        }
        Ok(EmbeddingsResponse {
            embeddings,
            usage: Usage {
                prompt_tokens: payload
                    .usage_metadata
                    .and_then(|usage| usage.prompt_token_count),
                completion_tokens: None,
                ..Usage::default()
            },
            provider: self.name().into(),
            model: model.into(),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    embeddings: Vec<Vector>,
    usage_metadata: Option<UsageMetadata>,
}

#[derive(Deserialize)]
struct Vector {
    values: Vec<f32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageMetadata {
    prompt_token_count: Option<u64>,
}
