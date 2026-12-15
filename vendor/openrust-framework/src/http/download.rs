use std::{convert::Infallible, fmt};

use axum::body::Bytes;
use futures_util::{Stream, StreamExt as _};
use http::{
    HeaderMap, HeaderName, HeaderValue,
    header::{CONTENT_DISPOSITION, CONTENT_TYPE},
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use super::{
    Body, HttpError, Response, ResponseKind, ResponseOutput, StatusCode, parse_response_header,
    streamed_response::{ByteStream, StreamError, report_stream_errors},
};

// 原生响应沿用固定 Laravel Rust Framework v0.1.3 的文件名编码，见 LICENSE-UPSTREAM.md。
pub(crate) fn content_disposition(kind: &str, name: &str) -> HeaderValue {
    use std::fmt::Write as _;

    let fallback: String = deunicode::deunicode(name)
        .chars()
        .filter(|&c| c != '%')
        .map(|c| {
            if c.is_ascii_control() || matches!(c, '"' | '\\' | '/') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut value = format!("{kind}; filename=\"{fallback}\"");
    if fallback != name {
        value.push_str("; filename*=UTF-8''");
        for byte in name.bytes() {
            if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
                value.push(byte as char);
            } else {
                let _ = write!(value, "%{byte:02X}");
            }
        }
    }
    HeaderValue::try_from(value).expect("文件名响应头仅包含可见 ASCII 字符")
}

pub(crate) fn filename_header(disposition: &str, name: &str) -> Result<HeaderValue, HttpError> {
    if !matches!(disposition, "attachment" | "inline")
        || name.is_empty()
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(HttpError::InvalidRequest);
    }
    let mut fallback = deunicode::deunicode_with_tofu(name, "");
    fallback.retain(|character| !matches!(character, '%' | '/' | '\\') && !character.is_control());
    if fallback.is_empty() {
        fallback = "_".repeat(name.chars().count());
    }
    let extended = fallback != name;
    if !fallback
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&'*+-.^_`|~".contains(&byte))
    {
        fallback = format!("\"{}\"", fallback.replace('"', "\\\""));
    }
    let mut value = format!("{disposition}; filename={fallback}");
    if extended {
        use std::fmt::Write as _;
        const ENCODE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'_')
            .remove(b'.')
            .remove(b'~');
        write!(
            value,
            "; filename*=utf-8''{}",
            utf8_percent_encode(name, ENCODE)
        )
        .expect("writing to String");
    }
    HeaderValue::from_str(&value).map_err(|_| HttpError::InvalidRequest)
}

/// 将已生成的内容作为附件下载。
#[must_use]
pub struct Download {
    name: String,
    body: DownloadBody,
    headers: Result<HeaderMap, HttpError>,
}

enum DownloadBody {
    Ready(Body),
    Stream(ByteStream),
}

impl Download {
    /// 用内存内容或已有 HTTP 正文构造下载。
    pub fn new(name: impl Into<String>, contents: impl Into<Body>) -> Self {
        Self {
            name: name.into(),
            body: DownloadBody::Ready(contents.into()),
            headers: Ok(HeaderMap::new()),
        }
    }

    /// 发送一个不会失败的分块下载。
    pub fn stream<S>(name: impl Into<String>, chunks: S) -> Self
    where
        S: Stream + Send + 'static,
        S::Item: Into<Bytes>,
    {
        Self::try_stream(name, chunks.map(Ok::<_, Infallible>))
    }

    /// 分块发送内容。报告首个源错误并中断响应。
    pub fn try_stream<S, T, E>(name: impl Into<String>, chunks: S) -> Self
    where
        S: Stream<Item = Result<T, E>> + Send + 'static,
        T: Into<Bytes>,
        E: Into<StreamError>,
    {
        Self {
            name: name.into(),
            body: DownloadBody::Stream(Box::pin(
                chunks.map(|chunk| chunk.map(Into::into).map_err(Into::into)),
            )),
            headers: Ok(HeaderMap::new()),
        }
    }

    /// 覆盖由附件名称推断的内容类型。
    pub fn content_type(self, content_type: impl Into<String>) -> Self {
        self.with_header(CONTENT_TYPE, content_type.into())
    }

    /// 设置附件的响应头。同名头由后写入的值替换。
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        self.headers = self.headers.and_then(|mut headers| {
            let (name, value) = parse_response_header(name, value)?;
            headers.insert(name, value);
            Ok(headers)
        });
        self
    }

    /// 批量设置附件的响应头。
    pub fn with_headers<K, V>(mut self, headers: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        for (name, value) in headers {
            self = self.with_header(name, value);
        }
        self
    }
}

impl ResponseOutput for Download {
    fn into_response(self) -> Result<Response, HttpError> {
        let mut headers = self.headers?;
        if !headers.contains_key(CONTENT_TYPE) {
            let media = mime_guess::from_path(&self.name).first_or_octet_stream();
            let (_, value) = parse_response_header(CONTENT_TYPE, media.essence_str())?;
            headers.insert(CONTENT_TYPE, value);
        }
        headers
            .entry(CONTENT_DISPOSITION)
            .or_insert_with(|| content_disposition("attachment", &self.name));

        let response = match self.body {
            DownloadBody::Ready(body) => Response::new((StatusCode::OK, body)),
            DownloadBody::Stream(source) => {
                Response::new((StatusCode::OK, report_stream_errors(source)))
                    .with_kind(ResponseKind::Stream)
            }
        };
        Ok(response.with_headers(headers))
    }
}

impl fmt::Debug for Download {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Download")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
