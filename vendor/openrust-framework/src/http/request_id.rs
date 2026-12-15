use std::{
    fmt,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use http::HeaderName;

use super::{FromRequestParts, HeaderMap, HttpError, RequestParts};

/// 请求与响应中用于关联日志的标头。
pub const HEADER: &str = "x-request-id";
pub const HEADER_NAME: HeaderName = HeaderName::from_static(HEADER);

/// 当前请求的标识，可作为路由处理器参数。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RequestId(Arc<str>);

impl RequestId {
    #[doc(hidden)]
    pub fn of(headers: &HeaderMap) -> Self {
        let supplied = headers
            .get(&HEADER_NAME)
            .and_then(|value| value.to_str().ok())
            .filter(|value| {
                (1..=128).contains(&value.len())
                    && value.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')
                    })
            });
        supplied.map_or_else(Self::generate, |value| Self(value.into()))
    }

    fn generate() -> Self {
        let mut bytes = [0; 16];
        if aws_lc_rs::rand::fill(&mut bytes).is_err() {
            bytes = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .to_be_bytes();
        }
        Self(uuid::Uuid::from_bytes(bytes).simple().to_string().into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromRequestParts for RequestId {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        Ok(Self::from_parts(parts))
    }
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for RequestId {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut RequestParts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_parts(parts))
    }
}

impl RequestId {
    fn from_parts(parts: &RequestParts) -> Self {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::of(&parts.headers))
    }
}
