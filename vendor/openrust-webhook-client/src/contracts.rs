use crate::{Error, Result, WebhookConfig};
use http::{HeaderMap, Method, Uri};
use openrust::http::{Response, StatusCode};

/// 未重新编码的请求快照。创建快照前由 HTTP 入口执行流读取预算。
#[derive(Clone)]
pub struct WebhookRequest {
    uri: Uri,
    method: Method,
    headers: HeaderMap,
    body: Vec<u8>,
}
impl WebhookRequest {
    pub(crate) const MAX_URL_BYTES: usize = 8192;

    pub fn new(method: Method, headers: HeaderMap, body: Vec<u8>) -> Result<Self> {
        if body.len() > 16 * 1024 * 1024 {
            return Err(Error::PayloadTooLarge);
        }
        Self::validate_headers(&headers)?;
        Ok(Self {
            uri: Uri::from_static("/"),
            method,
            headers,
            body,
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
