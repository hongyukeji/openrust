use std::{collections::BTreeMap, sync::Arc};

use http::HeaderMap;

use openrust::{
    cache::{Cache, Repository, Ttl, Value as CacheValue},
    contracts::cache::Repository as _,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    AiError, AiResult, EmbeddingProvider, EmbeddingsPrompt, EmbeddingsResponse, ProviderOptions,
    Usage,
    embeddings::{valid_vector, valid_vectors},
};

const DEFAULT_SECONDS: i64 = 60 * 60 * 24 * 30;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct CacheOverride {
    pub(crate) seconds: Option<i64>,
    pub(crate) individually: Option<bool>,
}

#[derive(Deserialize)]
#[serde(default)]
struct Configuration {
    cache: bool,
    store: Option<String>,
    seconds: i64,
    individually: bool,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            cache: false,
            store: None,
            seconds: DEFAULT_SECONDS,
            individually: true,
        }
    }
}

pub(crate) struct EmbeddingCache {
    repository: Arc<Repository>,
    ttl: Option<Ttl>,
    individually: bool,
    namespace: String,
}

impl EmbeddingCache {
    pub(crate) fn resolve(
        value: Option<Value>,
        options: Option<CacheOverride>,
        provider: &dyn EmbeddingProvider,
        headers: &HeaderMap,
    ) -> AiResult<Option<Self>> {
        if options
            .as_ref()
            .is_some_and(|options| options.seconds.is_some_and(|seconds| seconds <= 0))
        {
            return Ok(None);
        }
        let config = if let Some(value) = value {
            serde_json::from_value::<Configuration>(value)
                .map_err(|_| AiError::InvalidConfiguration("caching.embeddings"))?
        } else {
            Configuration::default()
        };
        if options.is_none() && !config.cache {
            return Ok(None);
        }
        let seconds = options
            .as_ref()
            .and_then(|options| options.seconds)
            .unwrap_or(config.seconds);
        if seconds <= 0
            || config
                .store
                .as_ref()
                .is_some_and(|store| store.trim().is_empty())
        {
            return Err(AiError::InvalidConfiguration("caching.embeddings"));
        }
        let Some(mut namespace) = provider.embeddings_cache_namespace()? else {
            return Ok(None);
        };
        if !headers.is_empty() {
            let normalized: BTreeMap<_, _> = headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_bytes()))
                .collect();
            let encoded = serde_json::to_vec(&normalized)
                .map_err(|_| AiError::InvalidConfiguration("embeddings.headers"))?;
            namespace.push_str(&format!(":headers:{:x}", Sha256::digest(encoded)));
        }
        let repository = Cache::store(config.store.as_deref())
            .map_err(|_| AiError::EmbeddingCacheUnavailable)?;
        Ok(Some(Self {
            repository,
            ttl: Some(Ttl::Seconds(seconds)),
            individually: options
                .and_then(|options| options.individually)
                .unwrap_or(config.individually),
            namespace,
        }))
    }

    pub(crate) async fn generate(
        &self,
        provider: &dyn EmbeddingProvider,
        prompt: EmbeddingsPrompt<'_>,
        options: Option<&ProviderOptions>,
        headers: &HeaderMap,
    ) -> AiResult<EmbeddingsResponse> {
        let mut fingerprint = options.map(|options| Value::Object(options.clone()));
        if let Some(value) = &mut fingerprint {
            value.sort_all_objects();
        }
        if self.individually {
            return self
                .generate_individual(provider, prompt, options, headers, fingerprint.as_ref())
                .await;
        }
        let key = self.key(prompt, "batch", prompt.inputs, fingerprint.as_ref())?;
        let stored = self
            .repository
            .get(&key)
            .await
            .map_err(|_| AiError::EmbeddingCacheUnavailable)?;
        if let Some(entry) = decode::<Batch>(stored)
            && valid_batch(&entry.embeddings, prompt)
        {
            return Ok(EmbeddingsResponse {
                embeddings: entry.embeddings,
                usage: Usage::default(),
                provider: entry.provider,
                model: entry.model,
            });
        }
        let response = provider
            .embeddings_with_headers(prompt, options, headers)
            .await?;
        if !valid_batch(&response.embeddings, prompt) {
            return Err(AiError::InvalidResponse);
        }
        let entry = BatchRef {
            embeddings: &response.embeddings,
            provider: &response.provider,
            model: &response.model,
        };
        let written = self.repository.put(&key, &encode(&entry)?, self.ttl).await;
        if !written.map_err(|_| AiError::EmbeddingCacheUnavailable)? {
            return Err(AiError::EmbeddingCacheUnavailable);
        }
        Ok(response)
    }

    async fn generate_individual(
        &self,
        provider: &dyn EmbeddingProvider,
        prompt: EmbeddingsPrompt<'_>,
        options: Option<&ProviderOptions>,
        headers: &HeaderMap,
        fingerprint: Option<&Value>,
    ) -> AiResult<EmbeddingsResponse> {
        let keys: Vec<_> = prompt
            .inputs
            .iter()
            .map(|input| self.key(prompt, "input", input, fingerprint))
            .collect::<AiResult<_>>()?;
        let addresses: Vec<_> = keys.iter().map(String::as_str).collect();
        let stored = self
            .repository
            .many(&addresses)
            .await
            .map_err(|_| AiError::EmbeddingCacheUnavailable)?;
        if stored.len() != addresses.len() {
            return Err(AiError::EmbeddingCacheUnavailable);
        }
        let mut embeddings: Vec<_> = stored
            .into_iter()
            .map(|entry| {
                decode::<Vec<f32>>(entry).filter(|vector| valid_vector(vector, prompt.dimensions))
            })
            .collect();
        let missing: Vec<_> = embeddings
            .iter()
            .enumerate()
            .filter_map(|(index, vector)| vector.is_none().then_some(index))
            .collect();
        if missing.is_empty() {
            let embeddings = collect(embeddings, prompt)?;
            return Ok(EmbeddingsResponse {
                embeddings,
                usage: Usage::default(),
                provider: provider.name().into(),
                model: prompt.model.into(),
            });
        }
        let inputs: Vec<_> = missing
            .iter()
            .map(|&index| prompt.inputs[index].clone())
            .collect();
        let miss_prompt = EmbeddingsPrompt {
            inputs: &inputs,
            ..prompt
        };
        let response = provider
            .embeddings_with_headers(miss_prompt, options, headers)
            .await?;
        if !valid_batch(&response.embeddings, miss_prompt) {
            return Err(AiError::InvalidResponse);
        }
        let mut writes = Vec::with_capacity(missing.len());
        for (index, vector) in missing.into_iter().zip(response.embeddings) {
            writes.push((keys[index].clone(), encode(&vector)?));
            embeddings[index] = Some(vector);
        }
        let embeddings = collect(embeddings, prompt)?;
        let written = self.repository.put_many(&writes, self.ttl).await;
        if !written.map_err(|_| AiError::EmbeddingCacheUnavailable)? {
            return Err(AiError::EmbeddingCacheUnavailable);
        }
        Ok(EmbeddingsResponse {
            embeddings,
            usage: response.usage,
            provider: response.provider,
            model: response.model,
        })
    }

    fn key<T: Serialize + ?Sized>(
        &self,
        prompt: EmbeddingsPrompt<'_>,
        kind: &str,
        inputs: &T,
        options: Option<&Value>,
    ) -> AiResult<String> {
        let payload = (
            &self.namespace,
            prompt.model,
            prompt.dimensions,
            kind,
            inputs,
        );
        let payload = match options {
            Some(options) => serde_json::to_vec(&(payload, options)),
            None => serde_json::to_vec(&payload),
        }
        .map_err(|_| AiError::InvalidPrompt)?;
        Ok(format!("ai:embeddings:v1:{:x}", Sha256::digest(payload)))
    }
}

#[derive(Deserialize)]
struct Batch {
    embeddings: Vec<Vec<f32>>,
    provider: String,
    model: String,
}

#[derive(Serialize)]
struct BatchRef<'a> {
    embeddings: &'a [Vec<f32>],
    provider: &'a str,
    model: &'a str,
}

fn encode<T: Serialize>(value: &T) -> AiResult<CacheValue> {
    serde_json::to_value(value)
        .map(CacheValue::from)
        .map_err(|_| AiError::InvalidResponse)
}

fn decode<T: DeserializeOwned>(value: Option<CacheValue>) -> Option<T> {
    match value {
        Some(CacheValue::Json(value)) => serde_json::from_value(value).ok(),
        _ => None,
    }
}

fn collect(
    embeddings: Vec<Option<Vec<f32>>>,
    prompt: EmbeddingsPrompt<'_>,
) -> AiResult<Vec<Vec<f32>>> {
    let embeddings = embeddings
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(AiError::InvalidResponse)?;
    if !valid_batch(&embeddings, prompt) {
        return Err(AiError::InvalidResponse);
    }
    Ok(embeddings)
}

fn valid_batch(embeddings: &[Vec<f32>], prompt: EmbeddingsPrompt<'_>) -> bool {
    valid_vectors(embeddings, prompt.inputs.len(), prompt.dimensions)
}
