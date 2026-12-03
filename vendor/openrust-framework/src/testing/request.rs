//! 用应用的真实 HTTP 内核发送测试请求。
use std::{
    error::Error,
    future::{Future, IntoFuture},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    pin::Pin,
};

use axum::{body::Bytes, extract::ConnectInfo};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Uri, header};
use serde::Serialize;

use crate::{
    foundation::{Application, http::Kernel},
    http::Body,
};

use super::{
    TestResponse,
    request_dispatch::{DispatchOptions, dispatch},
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

/// 可配置的测试请求，等待时启动应用并捕获响应。
#[must_use = "测试请求需等待执行"]
pub struct TestRequest {
    application: Application,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
    ip: IpAddr,
    referer: Option<HeaderValue>,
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
        self.referer = Some(HeaderValue::from_str(page).expect("无效的测试请求来源"));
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

    /// 以可失败的方式发送测试请求。
    pub async fn send(self) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
        let mut request = ::http::Request::builder()
            .method(self.method)
            .uri(self.uri)
            .body(Body::from(self.body))?;
        *request.headers_mut() = self.headers;
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(self.ip, 0)));
        dispatch(
            &mut Kernel::new(self.application),
            request,
            DispatchOptions {
                capture: Default::default(),
                capture_body_failures: true,
                use_host_header: true,
                referer: self.referer,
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
        Box::pin(async move {
            self.send()
                .await
                .unwrap_or_else(|error| panic!("测试请求失败：{error}"))
        })
    }
}
