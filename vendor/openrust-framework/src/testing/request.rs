//! 用应用的真实 HTTP 内核发送测试请求。
use std::{
    error::Error,
    fmt,
    future::{Future, IntoFuture},
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    panic::Location,
    pin::Pin,
};

use axum::{body::Bytes, extract::ConnectInfo};
use futures_util::TryStreamExt as _;
use http::{HeaderMap, HeaderName, HeaderValue, Method, Uri, header};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    auth::{Authenticatable, insert_test_actor},
    contracts::foundation::Application as _,
    foundation::{Application, http::Kernel},
    http::{
        Body,
        client::{Attachment, Form},
    },
    support::utc_now_for,
};

use super::{
    TestResponse,
    request_cookies::RequestCookies,
    request_dispatch::{DispatchOptions, Referer, dispatch},
};

/// 在应用内构造测试请求，不打开套接字。
pub trait MakesHttpRequests {
    #[track_caller]
    fn request(&self, method: Method, uri: impl AsRef<str>) -> TestRequest;

    #[track_caller]
    fn get(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::GET, uri)
    }

    #[track_caller]
    fn head(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::HEAD, uri)
    }

    #[track_caller]
    fn post(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::POST, uri)
    }

    #[track_caller]
    fn put(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::PUT, uri)
    }

    #[track_caller]
    fn patch(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::PATCH, uri)
    }

    #[track_caller]
    fn delete(&self, uri: impl AsRef<str>) -> TestRequest {
        self.request(Method::DELETE, uri)
    }
}

impl MakesHttpRequests for Application {
    #[track_caller]
    fn request(&self, method: Method, uri: impl AsRef<str>) -> TestRequest {
        TestRequest::new(self.share(), method, uri.as_ref())
    }
}

#[derive(Clone)]
pub(crate) struct TestSessionSeed(pub(crate) Map<String, Value>);

/// 可配置的测试请求，等待时启动应用并捕获响应。
#[must_use = "测试请求需等待执行"]
pub struct TestRequest {
    application: Application,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
    ip: IpAddr,
    referer: Option<Referer>,
    cookies: RequestCookies,
    session: Option<Map<String, Value>>,
    attachments: Vec<(String, Attachment)>,
    extensions: http::Extensions,
    follow_redirects: bool,
    location: &'static Location<'static>,
}

impl Clone for TestRequest {
    fn clone(&self) -> Self {
        Self {
            application: self.application.share(),
            method: self.method.clone(),
            uri: self.uri.clone(),
            headers: self.headers.clone(),
            body: self.body.clone(),
            ip: self.ip,
            referer: self.referer.clone(),
            cookies: self.cookies.clone(),
            session: self.session.clone(),
            attachments: self.attachments.clone(),
            extensions: self.extensions.clone(),
            follow_redirects: self.follow_redirects,
            location: self.location,
        }
    }
}

impl fmt::Debug for TestRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TestRequest")
            .field("method", &self.method)
            .field("header_count", &self.headers.len())
            .field("body_len", &self.body.len())
            .field("attachment_count", &self.attachments.len())
            .field("follow_redirects", &self.follow_redirects)
            .finish_non_exhaustive()
    }
}

impl TestRequest {
    #[track_caller]
    fn new(application: Application, method: Method, uri: &str) -> Self {
        let parsed = uri.parse::<Uri>();
        let uri = match parsed {
            Ok(uri) if uri.scheme().is_some() || uri.path().starts_with('/') => uri,
            _ => format!("/{uri}")
                .parse()
                .unwrap_or_else(|source| panic!("无效的测试请求地址 {uri:?}：{source}")),
        };
        let mut headers = HeaderMap::new();
        headers.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        Self {
            application,
            method,
            uri,
            headers,
            body: Bytes::new(),
            ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
            referer: None,
            cookies: RequestCookies::default(),
            session: None,
            attachments: Vec::new(),
            extensions: http::Extensions::new(),
            follow_redirects: false,
            location: Location::caller(),
        }
    }

    #[track_caller]
    pub fn header(mut self, name: &str, value: impl AsRef<str>) -> Self {
        let name = HeaderName::from_bytes(name.as_bytes()).expect("无效的测试请求头名称");
        if name == header::REFERER {
            self.referer = None;
        }
        self.headers.insert(
            name,
            HeaderValue::from_str(value.as_ref()).expect("无效的测试请求头值"),
        );
        self
    }

    #[track_caller]
    pub fn token(self, token: impl AsRef<str>) -> Self {
        self.header("authorization", format!("Bearer {}", token.as_ref()))
    }

    #[track_caller]
    pub fn from(mut self, page: &str) -> Self {
        // 应用可能尚未启动，但后续修改 Host 不能改变这里选定的来源。
        let host = self.headers.get(header::HOST).map(|value| {
            value.to_str().unwrap_or("localhost").to_owned()
        }).or_else(|| self.uri.authority().map(ToString::to_string));
        self.referer = Some(Referer {
            page: HeaderValue::from_str(page).expect("无效的测试请求来源"),
            host,
        });
        self
    }

    pub fn with_ip(mut self, ip: impl Into<IpAddr>) -> Self {
        self.ip = ip.into();
        self
    }

    pub fn body(mut self, content: impl Into<Bytes>) -> Self {
        self.body = content.into();
        self
    }

    #[track_caller]
    pub fn json(self, content: impl Serialize) -> Self {
        let bytes = serde_json::to_vec(&content).expect("测试请求的 JSON 无法序列化");
        self.header("content-type", "application/json")
            .header("accept", "application/json")
            .body(bytes)
    }

    #[track_caller]
    pub fn form(self, content: impl Serialize) -> Self {
        let encoded = serde_urlencoded::to_string(content).expect("测试请求的表单无法序列化");
        self.header("content-type", "application/x-www-form-urlencoded")
            .body(encoded)
    }

    /// 附加一个 multipart 文件。其他字段使用 `form` 提供。
    pub fn attach(mut self, name: &str, attachment: impl Into<Attachment>) -> Self {
        self.attachments.push((name.to_owned(), attachment.into()));
        self
    }

    /// 在首个 Web 请求的 Session 载入后写入测试数据，键支持点路径。
    #[track_caller]
    pub fn with_session(mut self, values: impl Serialize) -> Self {
        let Value::Object(values) = serde_json::to_value(values).expect("测试会话数据无法序列化")
        else {
            panic!("测试会话数据必须是对象");
        };
        self.session.get_or_insert_with(Map::new).extend(values);
        self
    }

    /// 在当前测试请求中使用指定身份，不建立用户的持久登录会话。
    pub fn acting_as<U: Authenticatable>(mut self, user: &U) -> Self {
        insert_test_actor(&mut self.extensions, user);
        self
    }

    /// 以明文值设置测试 Cookie，优先于回传的同名 Cookie。
    #[track_caller]
    pub fn cookie(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.cookies.insert(name, value.as_ref());
        self
    }

    /// 回传上一响应及其重定向中设置的仍有效的 Cookie。
    pub fn with_cookies_from(mut self, response: &TestResponse) -> Self {
        self.cookies.receive(response, false);
        self
    }

    /// 跟随同源重定向，同时传递沿途有效的 Cookie。
    pub fn follow_redirects(mut self) -> Self {
        self.follow_redirects = true;
        self
    }

    /// 以可失败的方式发送测试请求。
    pub async fn send(mut self) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
        const MAX_REDIRECTS: usize = 10;
        self.prepare_multipart().await?;
        let mut kernel = Kernel::new(self.application.share());
        let mut response = self.dispatch(&mut kernel).await?;
        let mut followed = 0;
        while self.follow_redirects
            && let Some(target) = redirect_target(&response)
        {
            if followed == MAX_REDIRECTS {
                return Err(io::Error::other(format!(
                    "测试请求已跟随十次重定向，可能存在循环\nHTTP {}{}",
                    response.status(),
                    response.response_diagnostic()
                ))
                .into());
            }
            followed += 1;
            if !matches!(response.status.as_u16(), 307 | 308) {
                if self.method != Method::HEAD {
                    self.method = Method::GET;
                }
                self.body = Bytes::new();
                self.headers.remove(header::CONTENT_TYPE);
                self.headers.remove(header::CONTENT_LENGTH);
            }
            self.cookies.receive(&response, true);
            self.uri = target;
            let mut next = self.dispatch(&mut kernel).await?;
            next.inherit_redirect_metadata(&mut response);
            response = next;
        }
        #[cfg(feature = "inertia")]
        if response.has_inertia_payload() {
            // 以最终请求为起点，保留客户端上下文和沿途收到的 Cookie。
            self.cookies.receive(&response, true);
            self.body = Bytes::new();
            self.attachments.clear();
            response.inertia_client = Some(Box::new(self));
        }
        Ok(response)
    }

    #[cfg(feature = "inertia")]
    pub(super) fn inertia_pages(&self) -> std::path::PathBuf {
        self.application.base_path().join("resources/js/pages")
    }

    #[cfg(feature = "inertia")]
    pub(super) fn inertia_reload(
        mut self,
        original: &::http::Uri,
        reload: &::inertia::testing::ReloadRequest,
    ) -> Self {
        let source = ::url::Url::parse(&original.to_string()).expect("测试请求需要完整地址");
        let mut target = source.join(reload.url()).expect("Inertia 页面重载地址无效");
        assert_eq!(
            source.origin(),
            target.origin(),
            "Inertia 页面重载需要使用同源地址"
        );
        target.set_fragment(None);
        self.uri = target.as_str().parse().expect("Inertia 页面重载地址无效");
        let stale = self
            .headers
            .keys()
            .filter(|name| name.as_str().starts_with("x-inertia"))
            .cloned()
            .collect::<Vec<_>>();
        for header in stale.into_iter().chain([
            header::CONTENT_TYPE,
            header::CONTENT_LENGTH,
            header::TRANSFER_ENCODING,
        ]) {
            self.headers.remove(header);
        }
        self.headers.extend(reload.headers().clone());
        self.method = Method::GET;
        self
    }

    async fn prepare_multipart(&mut self) -> Result<(), Box<dyn Error + Send + Sync>> {
        if self.attachments.is_empty() {
            return Ok(());
        }
        // 保留 UTF-8 的 name 参数，避免编码器改写为接收端不识别的 name*。
        let mut form = Form::new().percent_encode_noop();
        if self.headers.get(header::CONTENT_TYPE).is_some_and(|value| {
            value.to_str().is_ok_and(|value| {
                value.split(';').next() == Some("application/x-www-form-urlencoded")
            })
        }) {
            let fields: Vec<(String, String)> = serde_urlencoded::from_bytes(&self.body)?;
            for (name, value) in fields {
                form = form.text(multipart_field_name(name)?, value);
            }
        } else if !self.body.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "附件需与 form 字段一起提交，不能同时指定 JSON 或原始正文",
            )
            .into());
        }
        for (name, attachment) in std::mem::take(&mut self.attachments) {
            let name = multipart_field_name(name)?;
            let part = attachment
                .buffered_part(self.application.base_path())
                .await?;
            form = form.part(name, part);
        }
        self.headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(&format!(
                "multipart/form-data; boundary={}",
                form.boundary()
            ))?,
        );
        let bytes = form
            .into_stream()
            .try_fold(Vec::new(), |mut bytes, chunk| async move {
                bytes.extend_from_slice(&chunk);
                Ok(bytes)
            })
            .await?;
        if self.headers.contains_key(header::CONTENT_LENGTH) {
            self.headers
                .insert(header::CONTENT_LENGTH, HeaderValue::from(bytes.len()));
        }
        self.body = bytes.into();
        Ok(())
    }

    async fn dispatch(
        &mut self,
        kernel: &mut Kernel,
    ) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
        let mut request = ::http::Request::builder()
            .method(self.method.clone())
            .uri(self.uri.clone())
            .body(Body::from(self.body.clone()))?;
        *request.headers_mut() = self.headers.clone();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(self.ip, 0)));
        request.extensions_mut().extend(self.extensions.clone());
        if let Some(values) = self.session.take() {
            request.extensions_mut().insert(TestSessionSeed(values));
        }
        self.cookies.apply(
            &mut request,
            utc_now_for(Some(&self.application.container_handle())).into(),
        )?;
        dispatch(
            kernel,
            request,
            DispatchOptions {
                capture: Default::default(),
                capture_body_failures: true,
                use_host_header: true,
                referer: self.referer.clone(),
                clock: None,
            },
        )
        .await
    }
}

impl IntoFuture for TestRequest {
    type Output = TestResponse;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        let location = self.location;
        Box::pin(async move {
            self.send()
                .await
                .unwrap_or_else(|error| panic!("测试请求失败，{error}\n请求构造位置 {location}"))
        })
    }
}

fn multipart_field_name(name: String) -> io::Result<String> {
    if name.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "上传字段名包含控制字符",
        ));
    }
    Ok(name.replace('\\', "%5C").replace('"', "%22"))
}

fn redirect_target(response: &TestResponse) -> Option<Uri> {
    if response.body_failure.is_some()
        || !matches!(response.status.as_u16(), 301 | 302 | 303 | 307 | 308)
    {
        return None;
    }
    let source = url::Url::parse(&response.test_request_uri.as_ref()?.to_string()).ok()?;
    let mut target = source.join(response.header("location")?).ok()?;
    if source.origin() != target.origin() {
        return None;
    }
    target.set_fragment(None);
    target.as_str().parse().ok()
}
