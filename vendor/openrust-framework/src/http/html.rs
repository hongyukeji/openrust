use std::fmt;

use bytes::Bytes;
use http::{HeaderValue, StatusCode, header::CONTENT_TYPE};
use serde::Serialize;

use super::Response;

/// 可直接发送的 HTML 正文。仅包装应用信任的标记。
#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Html(String);

impl Html {
    /// 保留原样，直接作为 HTML 发送。
    pub fn raw(markup: impl Into<String>) -> Self {
        Self(markup.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for Html {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<Html> for String {
    fn from(html: Html) -> Self {
        html.into_string()
    }
}

impl From<Html> for Response {
    fn from(html: Html) -> Self {
        Self::buffered(StatusCode::OK, Bytes::from(html.into_string())).header(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        )
    }
}
