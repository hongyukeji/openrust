use crate::{Error, Result, WebhookConfig};
use bytes::Bytes;
use http::{HeaderMap, Method, Uri};
use openrust::http::{HttpError, Request, Response, StatusCode};

/// 未重新编码的请求快照。
#[derive(Clone)]
pub struct WebhookRequest {
    uri: Uri,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
}
impl WebhookRequest {
    pub(crate) const MAX_URL_BYTES: usize = 8192;
    pub(crate) const MAX_METHOD_BYTES: usize = 32;

    pub(crate) fn validate_target(method: &Method, url: &str) -> Result<()> {
        let (status, message) = if url.len() > Self::MAX_URL_BYTES {
            (StatusCode::URI_TOO_LONG, "Webhook 请求地址超过限制")
        } else if method.as_str().len() > Self::MAX_METHOD_BYTES {
            (StatusCode::BAD_REQUEST, "Webhook 请求方法超过限制")
        } else {
            return Ok(());
        };
        Err(openrust::http::abort(status, message.to_owned(), Default::default()).into())
    }

    /// 按接收配置读取原始 HTTP 请求，不执行验签、保存或派发。
    pub async fn from_request(request: &mut Request, config: &WebhookConfig) -> Result<Self> {
        Self::validate_headers(request.headers())?;
        let method = request.get_real_method().clone();
        let url = request.full_url();
        Self::validate_target(&method, &url)?;
        let uri = url.parse().map_err(|_| HttpError::InvalidRequest)?;
        let bytes = request
            .body_bytes_with_limit(config.max_body_bytes())
            .await?;
        Ok(Self {
            uri,
            method,
            headers: request.headers().clone(),
            body: bytes,
        })
    }

    pub fn new(method: Method, headers: HeaderMap, body: Vec<u8>) -> Result<Self> {
        if body.len() > 16 * 1024 * 1024 {
            return Err(Error::PayloadTooLarge);
        }
        Self::validate_headers(&headers)?;
        Ok(Self {
            uri: Uri::from_static("/"),
            method,
            headers,
            body: body.into(),
        })
    }
    pub(crate) fn validate_headers(headers: &HeaderMap) -> Result<()> {
        if headers.len() > 128 {
            return Err(Error::HeadersTooLarge);
        }
        let mut remaining = 64usize * 1024;
        for (name, value) in headers {
            remaining = remaining
                .checked_sub(name.as_str().len())
                .and_then(|bytes| bytes.checked_sub(value.len()))
                .ok_or(Error::HeadersTooLarge)?;
        }
        Ok(())
    }

    /// 保留原请求的目标与查询串，供供应商自定义签名使用。
    pub fn with_uri(mut self, uri: Uri) -> Self {
        self.uri = uri;
        self
    }
    pub fn uri(&self) -> &Uri {
        &self.uri
    }
    pub fn method(&self) -> &Method {
        &self.method
    }
    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// 共享已验签的原始字节，解析时不重新编码或复制正文。
    pub(crate) fn shared_body(&self) -> Bytes {
        self.body.clone()
    }
}
/// 接收签名验证。错误与验证失败分开，不能将错误降级为未签名提示。
pub trait SignatureValidator: Send + Sync {
    fn is_valid(&self, request: &WebhookRequest, config: &WebhookConfig) -> Result<bool>;

    /// 无签名提示只适用于协议签名字段完全缺失的请求。
    fn has_signature(&self, request: &WebhookRequest, config: &WebhookConfig) -> bool {
        request
            .headers()
            .contains_key(config.signature_header_name())
    }

    /// 仅在同一请求验签通过后调用，返回签名已覆盖的稳定业务事件 ID。
    fn verified_event_id<'a>(
        &self,
        _request: &'a WebhookRequest,
        _config: &WebhookConfig,
    ) -> Result<Option<std::borrow::Cow<'a, str>>> {
        Ok(None)
    }
}
pub trait WebhookProfile: Send + Sync {
    fn should_process(&self, request: &WebhookRequest, config: &WebhookConfig) -> Result<bool>;
}
pub struct ProcessEverythingWebhookProfile;
impl WebhookProfile for ProcessEverythingWebhookProfile {
    fn should_process(&self, _: &WebhookRequest, _: &WebhookConfig) -> Result<bool> {
        Ok(true)
    }
}
pub trait RespondsToWebhook: Send + Sync {
    fn respond_to_valid_webhook(
        &self,
        request: &WebhookRequest,
        config: &WebhookConfig,
    ) -> Result<Response>;
}
pub struct DefaultRespondsTo;
impl RespondsToWebhook for DefaultRespondsTo {
    fn respond_to_valid_webhook(&self, _: &WebhookRequest, _: &WebhookConfig) -> Result<Response> {
        Response::json(StatusCode::OK, serde_json::json!({"message":"ok"})).map_err(|source| {
            Error::Runtime {
                source: Box::new(source),
            }
        })
    }
}
