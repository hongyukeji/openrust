use std::time::Duration;

use openrust::http::{Method, client::PendingRequest};
use serde_json::{Value, json};
use url::Url;

use crate::{AiError, AiResult, text::validate};

/// Vertex 批预测任务客户端。调用方提供具备相应权限的 HTTP 请求和 Cloud Storage 对象。
pub struct VertexBatchJobs {
    endpoint: Url,
    collection: String,
}

impl VertexBatchJobs {
    pub fn new(project: &str, location: &str) -> AiResult<Self> {
        if !resource_segment(location) {
            return Err(AiError::InvalidConfiguration("vertex.location"));
        }
        let origin = if location == "global" {
            "https://aiplatform.googleapis.com".to_owned()
        } else {
            format!("https://{location}-aiplatform.googleapis.com")
        };
        Self::with_endpoint(project, location, &origin)
    }

    pub fn with_endpoint(project: &str, location: &str, endpoint: &str) -> AiResult<Self> {
        if !resource_segment(project) || !resource_segment(location) {
            return Err(AiError::InvalidConfiguration("vertex.project_or_location"));
        }
        let endpoint =
            Url::parse(endpoint).map_err(|_| AiError::InvalidConfiguration("vertex.url"))?;
        let loopback = matches!(
            endpoint.host_str(),
            Some("127.0.0.1" | "[::1]" | "localhost")
        );
        if !(endpoint.scheme() == "https" || endpoint.scheme() == "http" && loopback)
            || endpoint.host().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(AiError::InvalidConfiguration("vertex.url"));
        }
        Ok(Self {
            endpoint,
            collection: format!("projects/{project}/locations/{location}/batchPredictionJobs"),
        })
    }

    pub async fn create(
        &self,
        request: PendingRequest,
        model: &str,
        display_name: &str,
        input: &str,
        output_prefix: &str,
    ) -> AiResult<Value> {
        let model = model
            .strip_prefix("publishers/google/models/")
            .unwrap_or(model);
        let model = crate::gemini::validated_model_id(model).map_err(|_| AiError::InvalidPrompt)?;
        if !gcs_path(input) || !gcs_path(output_prefix) {
            return Err(AiError::InvalidPrompt);
        }
        let url = self.url(&self.collection);
        let body = json!({
            "displayName": display_name,
            "model": format!("publishers/google/models/{model}"),
            "inputConfig": {"instancesFormat":"jsonl", "gcsSource":{"uris":[input]}},
            "outputConfig": {"predictionsFormat":"jsonl", "gcsDestination":{"outputUriPrefix":output_prefix}}
        });
        let response = validate(
            request
                .without_redirecting()
                .retry(1, Duration::ZERO)
                .post(&url, &body)
                .await,
        )?;
        self.decode(response, None)
    }

    pub async fn get(&self, request: PendingRequest, name: &str) -> AiResult<Value> {
        self.validate_name(name)?;
        let response = validate(request.without_redirecting().get(&self.url(name)).await)?;
        self.decode(response, Some(name))
    }

    pub async fn cancel(&self, request: PendingRequest, name: &str) -> AiResult<()> {
        self.validate_name(name)?;
        let url = self.url(&format!("{name}:cancel"));
        validate(
            request
                .without_redirecting()
                .retry(1, Duration::ZERO)
                .post(&url, &json!({}))
                .await,
        )?;
        Ok(())
    }

    pub async fn delete(&self, request: PendingRequest, name: &str) -> AiResult<()> {
        self.validate_name(name)?;
        validate(
            request
                .without_redirecting()
                .retry(1, Duration::ZERO)
                .send(Method::DELETE, &self.url(name))
                .await,
        )?;
        Ok(())
    }

    fn url(&self, path: &str) -> String {
        format!("{}/v1/{path}", self.endpoint.as_str().trim_end_matches('/'))
    }

    fn validate_name(&self, name: &str) -> AiResult<()> {
        name.strip_prefix(&self.collection)
            .and_then(|suffix| suffix.strip_prefix('/'))
            .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
            .map(|_| ())
            .ok_or(AiError::InvalidPrompt)
    }

    fn decode(
        &self,
        response: openrust::http::client::Response,
        expected: Option<&str>,
    ) -> AiResult<Value> {
        let job: Value = response.json().map_err(|_| AiError::InvalidResponse)?;
        let name = job["name"].as_str().ok_or(AiError::InvalidResponse)?;
        if expected.is_some_and(|expected| expected != name) || self.validate_name(name).is_err() {
            return Err(AiError::InvalidResponse);
        }
        Ok(job)
    }
}

fn resource_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn gcs_path(value: &str) -> bool {
    let Some((bucket, object)) = value
        .strip_prefix("gs://")
        .and_then(|path| path.split_once('/'))
    else {
        return false;
    };
    !bucket.is_empty()
        && !object.is_empty()
        && bucket.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
        && !object.bytes().any(|byte| byte.is_ascii_control())
}
