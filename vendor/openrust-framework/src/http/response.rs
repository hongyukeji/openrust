use std::{
    error::Error,
    io,
    sync::{Arc, Mutex, PoisonError},
};

use axum::body::Bytes;
use http::{
    HeaderName, HeaderValue,
    header::{CONTENT_LENGTH, CONTENT_TYPE},
};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    cookie::Cookie,
    support::{Collection, Fluent, Stringable, facades},
};

use super::{
    Body, HeaderMap, HttpError, HttpFuture, IntoStatusCode, Method, Request, ResponseParts,
    StatusCode, abort_response,
};

#[derive(Clone)]
struct ResponseException(Arc<dyn Error + Send + Sync>);

#[derive(Clone, Default)]
pub(crate) struct ResponseFlash(pub(crate) Vec<(String, Value)>);

#[derive(Clone)]
struct ResponseBuildError(Arc<Mutex<Option<HttpError>>>);

// 部件转换失败会用另一个响应替换原响应，同时释放这个占位正文。
struct TupleBodyProbe {
    _alive: Arc<()>,
}

impl http_body::Body for TupleBodyProbe {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        std::task::Poll::Ready(None)
    }
}

/// 保留统一响应类型中原始正文的类别，供生命周期消费者检查。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResponseKind {
    Stream,
    File,
}

/// An outgoing HTTP response with owned metadata and body.
pub struct Response {
    parts: ResponseParts,
    pub(super) body: Body,
    pub(super) content: Option<Box<Bytes>>,
    pub(super) binary_file: Option<super::binary_file_response::BinaryFile>,
}

/// 将会失败的底层构造接入同步响应转换。
pub(crate) trait ResponseOutput {
    fn into_response(self) -> Result<Response, HttpError>;
}

impl<T: Into<Response>> ResponseOutput for T {
    fn into_response(self) -> Result<Response, HttpError> {
        Ok(self.into())
    }
}

fn html(body: Bytes) -> Response {
    Response::buffered(StatusCode::OK, body).header(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    )
}

impl From<&'static str> for Response {
    fn from(text: &'static str) -> Self {
        html(Bytes::from(text))
    }
}

impl From<String> for Response {
    fn from(text: String) -> Self {
        html(Bytes::from(text))
    }
}

impl From<Stringable> for Response {
    fn from(text: Stringable) -> Self {
        Self::from(text.into_string())
    }
}

fn structured_json(data: impl Serialize) -> Result<Response, HttpError> {
    Response::json_with(StatusCode::OK, || {
        let mut bytes = Vec::new();
        super::json_formatter::JsonFormatter::DEFAULT.write(&mut bytes, &data)?;
        Ok(bytes)
    })
}

impl ResponseOutput for Value {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self)
    }
}

impl ResponseOutput for Map<String, Value> {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self)
    }
}

impl<T: Serialize> ResponseOutput for Vec<T> {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self)
    }
}

impl<T: Serialize, const N: usize> ResponseOutput for [T; N] {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self.as_slice())
    }
}

impl<T: Serialize> ResponseOutput for Collection<T> {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self)
    }
}

impl ResponseOutput for Fluent {
    fn into_response(self) -> Result<Response, HttpError> {
        structured_json(self)
    }
}

impl<B> From<http::Response<B>> for Response
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<axum::BoxError>,
{
    fn from(response: http::Response<B>) -> Self {
        let (parts, body) = response.into_parts();
        Self::from_parts(parts, Body::new(body))
    }
}

impl From<Response> for http::Response<Body> {
    fn from(response: Response) -> Self {
        let (parts, body) = response.into_parts();
        Self::from_parts(parts, body)
    }
}

impl Response {
    /// 请求当前会话将数据保留到下一次请求。
    pub fn with(mut self, key: impl Into<String>, value: impl Serialize) -> Self {
        match serde_json::to_value(value) {
            Ok(value) => self
                .parts
                .extensions
                .get_or_insert_default::<ResponseFlash>()
                .0
                .push((key.into(), value)),
            Err(error) => {
                let _ = crate::log::Log::log_exception(
                    crate::log::Level::Error,
                    "无法序列化响应闪存",
                    &error,
                    &Default::default(),
                );
            }
        }
        self
    }

    /// Attaches an exception for application code that inspects this response.
    pub fn with_exception(mut self, error: impl Error + Send + Sync + 'static) -> Self {
        self.parts
            .extensions
            .insert(ResponseException(Arc::new(error)));
        self
    }

    pub fn exception(&self) -> Option<&(dyn Error + Send + Sync + 'static)> {
        self.parts
            .extensions
            .get::<ResponseException>()
            .map(|error| error.0.as_ref())
    }

    /// Returns an error that exits the handler with this response.
    pub fn throw_response(self) -> HttpError {
        abort_response(self)
    }

    /// 包装在 HTTP 服务和中间件间传递的原生响应。
    pub fn from_http(response: http::Response<Body>) -> Self {
        response.into()
    }

    /// 将响应传回 HTTP 服务，保留状态、扩展、响应头和正文。
    pub fn into_http(self) -> http::Response<Body> {
        self.into()
    }

    pub(super) fn apply_response_tuple(
        self,
        apply: impl FnOnce(http::Response<Body>) -> http::Response<Body>,
    ) -> Self {
        if self.parts.extensions.get::<ResponseBuildError>().is_some() {
            return self;
        }
        let Self {
            parts,
            body,
            content,
            binary_file,
        } = self;
        if content.is_none() && binary_file.is_none() {
            return Self::from_http(apply(http::Response::from_parts(parts, body)));
        }
        // 保留原正文和框架的缓冲或文件状态。部件可以清空扩展，所以通过正文识别替换。
        let alive = Arc::new(());
        let probe = Body::new(TupleBodyProbe {
            _alive: Arc::clone(&alive),
        });
        let result = apply(http::Response::from_parts(parts, probe));
        if Arc::strong_count(&alive) == 1 {
            return Self::from_http(result);
        }
        let (parts, _) = result.into_parts();
        Self {
            parts,
            body,
            content,
            binary_file,
        }
    }

    /// 设置响应状态码。整数越界时触发 panic。
    #[track_caller]
    pub fn with_status(mut self, status: impl IntoStatusCode) -> Self {
        if self.parts.extensions.get::<ResponseBuildError>().is_none() {
            self.parts.status = status.into_status_code();
        }
        self
    }

    /// 从任意实现同步响应转换的返回值创建响应。
    pub fn new(response: impl super::IntoResponse) -> Self {
        response.into_response()
    }

    fn buffered(status: StatusCode, content: Bytes) -> Self {
        let mut response = Self::new((status, Body::from(content.clone())));
        response.content = Some(Box::new(content));
        response
    }

    /// Replaces the body with known bytes, preserving a shared diagnostic snapshot.
    pub fn set_content(&mut self, content: impl Into<Bytes>) -> &mut Self {
        let content = content.into();
        self.body = Body::from(content.clone());
        self.content = Some(Box::new(content));
        self.binary_file = None;
        self.parts.extensions.remove::<ResponseKind>();
        self.parts.extensions.remove::<super::file::PendingFile>();
        self.parts.extensions.remove::<crate::view::PendingView>();
        self.parts
            .extensions
            .remove::<Arc<crate::view::RenderedView>>();
        self
    }

    /// Returns an already-buffered body without polling a stream.
    pub fn get_content(&self) -> Option<&Bytes> {
        if self.binary_file.is_some() {
            None
        } else {
            self.content.as_deref()
        }
    }

    pub fn empty(status: StatusCode) -> Self {
        Self::buffered(status, Bytes::new())
    }

    /// Creates an empty 204 response. Use `empty` to select another status.
    pub fn no_content() -> Self {
        Self::empty(StatusCode::NO_CONTENT)
    }

    /// Returns Markdown source for the client to render.
    pub fn markdown(status: StatusCode, content: impl Into<String>) -> Self {
        if !Self::allows_body(status) {
            return Self::empty(status);
        }
        Self::buffered(status, Bytes::from(content.into())).header(
            CONTENT_TYPE,
            HeaderValue::from_static("text/markdown; charset=utf-8"),
        )
    }

    /// Renders a view in the current request with the supplied status and headers.
    pub fn view(
        status: StatusCode,
        view: crate::view::View,
        headers: HeaderMap,
        request: &mut Request,
    ) -> HttpFuture<'_, Result<Self, HttpError>> {
        Box::pin(async move {
            let mut response = view.render_response(request).await?.with_headers(headers);
            response.parts.status = status;
            if !Self::allows_body(status) {
                response.body = Body::empty();
                response.content = Some(Box::new(Bytes::new()));
                response = response.without_headers([CONTENT_TYPE, CONTENT_LENGTH]);
            }
            Ok(response)
        })
    }

    pub fn json(status: StatusCode, data: impl Serialize) -> Result<Self, HttpError> {
        Self::json_with(status, || {
            let mut bytes = Vec::new();
            super::json_formatter::JsonFormatter::DEFAULT.write(&mut bytes, &data)?;
            Ok(bytes)
        })
    }

    pub(crate) fn json_with(
        status: StatusCode,
        encode: impl FnOnce() -> Result<Vec<u8>, HttpError>,
    ) -> Result<Self, HttpError> {
        if !Self::allows_body(status) {
            return Ok(Self::empty(status));
        }
        let bytes = encode()?;
        Ok(Self::buffered(status, Bytes::from(bytes))
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json")))
    }

    pub(crate) fn allows_body(status: StatusCode) -> bool {
        !status.is_informational()
            && !matches!(status, StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED)
    }

    pub fn stream<T, E>(
        status: StatusCode,
        stream: impl futures_util::Stream<Item = Result<T, E>> + Send + 'static,
    ) -> Self
    where
        T: Into<Bytes> + 'static,
        E: Into<Box<dyn std::error::Error + Send + Sync>> + 'static,
    {
        Self::new((status, Body::from_stream(stream)))
            .with_kind(ResponseKind::Stream)
            .header(
                HeaderName::from_static("x-accel-buffering"),
                HeaderValue::from_static("no"),
            )
    }

    pub(super) fn with_kind(mut self, kind: ResponseKind) -> Self {
        self.parts.extensions.insert(kind);
        self
    }

    pub fn header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.parts.headers.insert(name, value);
        self
    }

    /// 设置响应头并替换同名值。非法名称或值进入应用异常处理。
    pub fn with_header<K, V>(self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        if self.parts.extensions.get::<ResponseBuildError>().is_some() {
            return self;
        }
        match parse_response_header(name, value) {
            Ok((name, value)) => self.header(name, value),
            Err(error) => Self::failed_build(error),
        }
    }

    /// 批量设置响应头。HeaderMap 中同名的多个值一起替换，键值对按顺序设置。
    pub fn with_headers<H, Kind>(self, headers: H) -> Self
    where
        H: ResponseHeaders<Kind>,
    {
        headers.apply(self)
    }

    pub(crate) fn failed_build(error: HttpError) -> Self {
        let mut response = Self::empty(error.status());
        response
            .parts
            .extensions
            .insert(ResponseBuildError(Arc::new(Mutex::new(Some(error)))));
        response
    }

    pub(crate) fn take_build_error(&mut self) -> Option<HttpError> {
        self.parts
            .extensions
            .remove::<ResponseBuildError>()?
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    pub fn without_header(mut self, name: HeaderName) -> Self {
        if name == ::http::header::SET_COOKIE {
            self.parts
                .extensions
                .remove::<crate::cookie::ResponseCookies>();
        }
        self.parts.headers.remove(name);
        self
    }

    pub fn without_headers(mut self, names: impl IntoIterator<Item = HeaderName>) -> Self {
        for name in names {
            self = self.without_header(name);
        }
        self
    }

    /// 按应用配置附加 Cookie。相同名称、路径和域的值由本次覆盖。
    pub fn with_cookie(mut self, cookie: impl Into<Cookie>) -> Self {
        if self.parts.extensions.get::<ResponseBuildError>().is_some() {
            return self;
        }
        let mut cookie = cookie.into();
        let result =
            Self::cookie_defaults(&mut cookie).and_then(|secure| self.set_cookie(&cookie, secure));
        match result {
            Ok(()) => self,
            Err(error) => Self::failed_build(error),
        }
    }

    /// 发送过期 Cookie，用于删除匹配的浏览器值。
    pub fn without_cookie(self, cookie: impl Into<crate::cookie::Removal>) -> Self {
        self.with_cookie(Cookie::from(cookie.into()))
    }

    pub(crate) fn with_response_cookies(mut self, cookies: Vec<Cookie>) -> Self {
        for cookie in cookies {
            self = self.with_cookie(cookie);
        }
        self
    }

    fn cookie_defaults(cookie: &mut Cookie) -> Result<bool, HttpError> {
        if facades::current_container().is_none() {
            cookie.apply_defaults(&crate::cookie::CookieJar::default());
            return Ok(false);
        }
        let factory = facades::Cookie::factory()?;
        cookie.apply_defaults(&factory);
        if let Some(secure) = cookie.get_secure() {
            return Ok(secure);
        }
        let url = facades::Config::get("app.url")?;
        Ok(url
            .as_ref()
            .and_then(Value::as_str)
            .is_some_and(|url| url.starts_with("https://")))
    }

    /// 使用当前请求的安全连接属性附加已构造的 Cookie。
    pub fn cookie(mut self, cookie: &Cookie, request: &Request) -> Result<Self, HttpError> {
        self.set_cookie(cookie, request.is_secure())?;
        Ok(self)
    }

    /// Attaches cookies in order, replacing cookies with the same name, path and domain.
    pub fn with_cookies<'a>(
        mut self,
        cookies: impl IntoIterator<Item = &'a Cookie>,
        request: &Request,
    ) -> Result<Self, HttpError> {
        for cookie in cookies {
            self.set_cookie(cookie, request.is_secure())?;
        }
        Ok(self)
    }

    /// Expires cookies using the given path and domain or the application defaults.
    pub fn without_cookies<'a>(
        mut self,
        names: impl IntoIterator<Item = &'a str>,
        path: Option<&str>,
        domain: Option<&str>,
        request: &Request,
    ) -> Result<Self, HttpError> {
        for name in names {
            self.set_cookie(
                &facades::Cookie::forget(name, path, domain)?,
                request.is_secure(),
            )?;
        }
        Ok(self)
    }

    /// Sets a cookie, replacing an existing cookie with the same name, path and domain.
    pub fn set_cookie(&mut self, cookie: &Cookie, secure_default: bool) -> Result<(), HttpError> {
        use ::http::header::SET_COOKIE;

        let header = cookie.to_header(secure_default)?;
        let identity = cookie_identity(&header);
        let headers = &mut self.parts.headers;
        let existing = headers
            .get_all(SET_COOKIE)
            .iter()
            .filter(|current| cookie_identity(current) != identity)
            .cloned()
            .collect::<Vec<_>>();
        headers.remove(SET_COOKIE);
        for current in existing {
            headers.append(SET_COOKIE, current);
        }
        headers.append(SET_COOKIE, header.clone());
        let values = self
            .parts
            .extensions
            .get_or_insert_default::<crate::cookie::ResponseCookies>();
        values
            .0
            .retain(|(current, _)| cookie_identity(current) != identity);
        values.0.push((header, cookie.clone()));
        Ok(())
    }

    pub(crate) fn with_allow(mut self, methods: &[Method], separator: &str) -> Self {
        let allow = methods
            .iter()
            .map(Method::as_str)
            .collect::<Vec<_>>()
            .join(separator);
        self.parts.headers.insert(
            ::http::header::ALLOW,
            ::http::HeaderValue::from_str(&allow).expect("valid HTTP methods"),
        );
        self
    }

    pub fn from_parts(parts: ResponseParts, body: Body) -> Self {
        Self {
            parts,
            body,
            content: None,
            binary_file: None,
        }
    }
    pub fn parts(&self) -> &ResponseParts {
        &self.parts
    }
    pub fn parts_mut(&mut self) -> &mut ResponseParts {
        &mut self.parts
    }
    pub(crate) fn is_binary_file(&self) -> bool {
        self.binary_file.is_some()
    }
    pub(crate) fn replace_body(&mut self, body: Body) {
        self.body = body;
        self.content = None;
    }
    pub(crate) fn retain_stream_scope(&mut self) {
        use http_body::Body as _;

        let streaming = self.parts.extensions.get::<ResponseKind>() == Some(&ResponseKind::Stream)
            || self.body.size_hint().exact().is_none();
        if streaming
            && !self.body.is_end_stream()
            && let Some(scope) = super::stream_scope::CapturedStreamScope::capture()
        {
            let body = std::mem::replace(&mut self.body, Body::empty());
            self.body = Body::new(super::stream_scope::ScopedBody::new(body, scope));
        }
    }

    pub fn take_body(&mut self) -> Body {
        self.content = Some(Box::new(Bytes::new()));
        std::mem::replace(&mut self.body, Body::empty())
    }
    pub fn into_parts(mut self) -> (ResponseParts, Body) {
        self.parts
            .extensions
            .remove::<crate::cookie::ResponseCookies>();
        (self.parts, self.body)
    }
    pub(crate) fn redirect_target(&self) -> Option<&str> {
        self.parts
            .extensions
            .get::<super::redirect_response::RedirectMarker>()?;
        self.parts
            .headers
            .get(http::header::LOCATION)?
            .to_str()
            .ok()
    }

    pub fn status(&self) -> StatusCode {
        self.parts.status
    }
    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }
}

/// 向响应应用一个已有的响应头表或有序键值对。
pub trait ResponseHeaders<Kind> {
    #[doc(hidden)]
    fn apply(self, response: Response) -> Response;
}

impl ResponseHeaders<()> for HeaderMap {
    fn apply(self, mut response: Response) -> Response {
        response.parts.headers.extend(self);
        response
    }
}

impl<I, K, V> ResponseHeaders<(K, V)> for I
where
    I: IntoIterator<Item = (K, V)>,
    K: TryInto<HeaderName>,
    V: TryInto<HeaderValue>,
{
    fn apply(self, mut response: Response) -> Response {
        for (name, value) in self {
            response = response.with_header(name, value);
        }
        response
    }
}

pub(crate) fn parse_response_header<K, V>(
    name: K,
    value: V,
) -> Result<(HeaderName, HeaderValue), HttpError>
where
    K: TryInto<HeaderName>,
    V: TryInto<HeaderValue>,
{
    pending_header(name, value).map_err(InvalidResponseHeader::into_http_error)
}

#[derive(Clone, Debug)]
pub(crate) enum InvalidResponseHeader {
    Name,
    Value(HeaderName),
}

impl InvalidResponseHeader {
    pub(crate) fn into_http_error(self) -> HttpError {
        let message = match self {
            Self::Name => "响应头名称无效".into(),
            Self::Value(name) => format!("响应头 {name} 的值无效"),
        };
        HttpError::Internal {
            source: io::Error::other(message).into(),
        }
    }
}

pub(crate) fn pending_header<K, V>(
    name: K,
    value: V,
) -> Result<(HeaderName, HeaderValue), InvalidResponseHeader>
where
    K: TryInto<HeaderName>,
    V: TryInto<HeaderValue>,
{
    let name = name.try_into().map_err(|_| InvalidResponseHeader::Name)?;
    let value = value
        .try_into()
        .map_err(|_| InvalidResponseHeader::Value(name.clone()))?;
    Ok((name, value))
}

fn cookie_identity(header: &HeaderValue) -> Option<(&str, &str, &str)> {
    let mut parts = header.to_str().ok()?.split(';');
    let (name, _) = parts.next()?.split_once('=')?;
    let mut domain = "";
    let mut path = "/";
    for attribute in parts {
        if let Some((key, value)) = attribute.trim().split_once('=') {
            if key.eq_ignore_ascii_case("domain") {
                domain = value.trim_start_matches('.');
            } else if key.eq_ignore_ascii_case("path") {
                path = value;
            }
        }
    }
    Some((name, domain, path))
}
