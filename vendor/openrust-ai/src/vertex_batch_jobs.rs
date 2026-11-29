use std::time::Duration;

use openrust::http::{
    Method, StatusCode,
    client::{PendingRequest, Response, ResponseStream},
};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::{AiError, AiResult, text::validate};

/// Vertex 批预测任务客户端。调用方提供具备相应权限的 HTTP 请求和 Cloud Storage 对象。
pub struct VertexBatchJobs {
    endpoint: Url,
    collection: String,
}

impl VertexBatchJobs {
    pub(crate) fn endpoint(&self) -> &str {
        self.endpoint.as_str()
    }

    pub(crate) async fn count_tokens(
        &self,
        request: PendingRequest,
        model: &str,
        body: Value,
    ) -> AiResult<Response> {
        let model = model
            .strip_prefix("publishers/google/models/")
            .unwrap_or(model);
        let model = crate::gemini::validated_model_id(model)?;
        let scope = self
            .collection
            .strip_suffix("/batchPredictionJobs")
            .expect("Vertex 批任务集合包含项目及地区");
        let url = self.url(&format!(
            "{scope}/publishers/google/models/{model}:countTokens"
        ));
        request
            .without_redirecting()
            .post(&url, &body)
            .await
            .map_err(crate::text::transport_error)
    }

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
        Ok(Self {
            endpoint: parse_endpoint(endpoint)?,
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
        self.create_job(request, model, display_name, input, output_prefix, false)
            .await
    }

    pub(crate) async fn create_job(
        &self,
        request: PendingRequest,
        model: &str,
        display_name: &str,
        input: &str,
        output_prefix: &str,
        keyed: bool,
    ) -> AiResult<Value> {
        let model = model
            .strip_prefix("publishers/google/models/")
            .unwrap_or(model);
        let model = crate::gemini::validated_model_id(model).map_err(|_| AiError::InvalidPrompt)?;
        if !gcs_path(input) || !gcs_path(output_prefix) {
            return Err(AiError::InvalidPrompt);
        }
        let url = self.url(&self.collection);
        let mut body = json!({
            "displayName": display_name,
            "model": format!("publishers/google/models/{model}"),
            "inputConfig": {"instancesFormat":"jsonl", "gcsSource":{"uris":[input]}},
            "outputConfig": {"predictionsFormat":"jsonl", "gcsDestination":{"outputUriPrefix":output_prefix}}
        });
        if keyed {
            body["instanceConfig"] = json!({"keyField":"key"});
        }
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

/// Vertex 图片批次使用的 Cloud Storage JSONL 对象，限定在配置的存储桶和前缀内。
pub struct VertexBatchObjects {
    endpoint: Url,
    bucket: String,
    prefix: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ObjectList {
    #[serde(default)]
    items: Vec<ObjectName>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct ObjectName {
    name: String,
}

impl VertexBatchObjects {
    pub(crate) fn endpoint(&self) -> &str {
        self.endpoint.as_str()
    }
    pub fn new(prefix_uri: &str) -> AiResult<Self> {
        Self::with_endpoint(prefix_uri, "https://storage.googleapis.com")
    }

    pub fn with_endpoint(prefix_uri: &str, endpoint: &str) -> AiResult<Self> {
        let (bucket, prefix) = gcs_parts(prefix_uri)
            .filter(|(_, prefix)| {
                prefix.ends_with('/') && valid_object(prefix.trim_end_matches('/'))
            })
            .ok_or(AiError::InvalidConfiguration("vertex.storage_prefix"))?;
        Ok(Self {
            endpoint: parse_endpoint(endpoint)?,
            bucket: bucket.to_owned(),
            prefix: prefix.to_owned(),
        })
    }

    pub fn object_uri(&self, relative: &str) -> AiResult<String> {
        if !valid_object(relative) {
            return Err(AiError::InvalidFile);
        }
        Ok(format!("gs://{}/{}{relative}", self.bucket, self.prefix))
    }

    pub async fn upload(&self, request: PendingRequest, uri: &str, jsonl: Vec<u8>) -> AiResult<()> {
        let object = self.object(uri)?;
        let mut url = self.object_url(true, None);
        url.query_pairs_mut()
            .append_pair("uploadType", "media")
            .append_pair("name", object)
            .append_pair("ifGenerationMatch", "0");
        validate(
            request
                .without_redirecting()
                .retry(1, Duration::ZERO)
                .with_body(jsonl, "application/jsonl".parse().expect("有效的媒体类型"))
                .send(Method::POST, url.as_str())
                .await,
        )?;
        Ok(())
    }

    pub async fn download(&self, request: PendingRequest, uri: &str) -> AiResult<ResponseStream> {
        let mut url = self.object_url(false, Some(self.object(uri)?));
        url.query_pairs_mut().append_pair("alt", "media");
        validate(
            request
                .without_redirecting()
                .stream()
                .get(url.as_str())
                .await,
        )?
        .into_stream()
        .map_err(crate::text::transport_error)
    }

    /// 列出指定任务目录中的对象。返回对象 URI 和上游分页标记。
    pub async fn list(
        &self,
        request: PendingRequest,
        directory: &str,
        cursor: Option<&str>,
    ) -> AiResult<(Vec<String>, Option<String>)> {
        let path = directory.strip_suffix('/').ok_or(AiError::InvalidFile)?;
        let prefix = format!("{}/", self.object(path)?);
        let mut url = self.object_url(false, None);
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("prefix", &prefix)
                .append_pair("fields", "items(name),nextPageToken")
                .append_pair("maxResults", "200");
            if let Some(cursor) = cursor {
                query.append_pair("pageToken", cursor);
            }
        }
        let page: ObjectList = validate(request.without_redirecting().get(url.as_str()).await)?
            .json()
            .map_err(|_| AiError::InvalidResponse)?;
        if page.items.len() > 200 {
            return Err(AiError::InvalidResponse);
        }
        let items = page
            .items
            .into_iter()
            .map(|item| {
                if !item.name.strip_prefix(&prefix).is_some_and(valid_object) {
                    return Err(AiError::InvalidResponse);
                }
                Ok(format!("gs://{}/{}", self.bucket, item.name))
            })
            .collect::<AiResult<_>>()?;
        Ok((
            items,
            page.next_page_token.filter(|token| !token.is_empty()),
        ))
    }

    pub async fn delete(&self, request: PendingRequest, uri: &str) -> AiResult<bool> {
        let url = self.object_url(false, Some(self.object(uri)?));
        let response = request
            .without_redirecting()
            .retry(1, Duration::ZERO)
            .send(Method::DELETE, url.as_str())
            .await
            .map_err(crate::text::transport_error)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(false);
        }
        validate(Ok(response)).map(|_| true)
    }

    fn object<'a>(&self, uri: &'a str) -> AiResult<&'a str> {
        gcs_parts(uri)
            .filter(|(bucket, object)| {
                *bucket == self.bucket
                    && object.strip_prefix(&self.prefix).is_some_and(valid_object)
            })
            .map(|(_, object)| object)
            .ok_or(AiError::InvalidFile)
    }

    fn object_url(&self, upload: bool, object: Option<&str>) -> Url {
        let mut url = self.endpoint.clone();
        let mut path = url.path_segments_mut().expect("已校验 HTTP 端点");
        path.pop_if_empty();
        if upload {
            path.push("upload");
        }
        path.extend(["storage", "v1", "b", &self.bucket, "o"]);
        if let Some(object) = object {
            path.push(object);
        }
        drop(path);
        url
    }
}

fn parse_endpoint(endpoint: &str) -> AiResult<Url> {
    let endpoint = Url::parse(endpoint).map_err(|_| AiError::InvalidConfiguration("vertex.url"))?;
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
    Ok(endpoint)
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
    gcs_parts(value).is_some()
}

fn gcs_parts(value: &str) -> Option<(&str, &str)> {
    let Some((bucket, object)) = value
        .strip_prefix("gs://")
        .and_then(|path| path.split_once('/'))
    else {
        return None;
    };
    (!bucket.is_empty()
        && !object.is_empty()
        && bucket.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.')
        })
        && !object.bytes().any(|byte| byte.is_ascii_control()))
    .then_some((bucket, object))
}

fn valid_object(value: &str) -> bool {
    !value.contains('\\')
        && !value.bytes().any(|byte| byte.is_ascii_control())
        && value
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}
