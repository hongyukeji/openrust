use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use http::{HeaderValue, Method};

use super::{InvalidRequest, PendingRequest, Response, native::Configure};
use crate::time::ExactDuration;

type Before = Arc<dyn Fn(PendingRequest) -> PendingRequest + Send + Sync>;
type After = Arc<dyn Fn(&Response) + Send + Sync>;
pub(super) type TransportCache =
    Arc<OnceLock<std::result::Result<reqwest::Client, InvalidRequest>>>;

/// 可复用的出站客户端。克隆共享连接，修改传输设置后使用独立连接池。
#[derive(Clone)]
pub struct Client {
    pub(super) timeout: Duration,
    pub(super) connect_timeout: Duration,
    pub(super) user_agent: Option<HeaderValue>,
    pub(super) before: Vec<Before>,
    pub(super) after: Vec<After>,
    pub(super) configure: Vec<Configure>,
    pub(super) transport: TransportCache,
}

impl Default for Client {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
            user_agent: Some(HeaderValue::from_static(concat!(
                "HTTP-Client/",
                env!("CARGO_PKG_VERSION")
            ))),
            before: Vec::new(),
            after: Vec::new(),
            configure: Vec::new(),
            transport: Default::default(),
        }
    }
}

impl Client {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn for_provider() -> Self {
        Self::new().configure_transport(|builder| {
            builder
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
        })
    }

    pub fn get(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::GET, url)
    }

    pub fn head(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::HEAD, url)
    }

    pub fn post(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::POST, url)
    }

    pub fn put(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::PUT, url)
    }

    pub fn patch(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::PATCH, url)
    }

    pub fn delete(&self, url: impl Into<String>) -> PendingRequest {
        self.request(Method::DELETE, url)
    }

    pub fn request(&self, method: Method, url: impl Into<String>) -> PendingRequest {
        super::request(method, url).with_client(self.clone())
    }

    pub fn base_url(&self, url: impl Into<String>) -> PendingRequest {
        super::base_url(url).with_client(self.clone())
    }

    #[must_use]
    pub fn timeout(mut self, timeout: impl Into<ExactDuration>) -> Self {
        self.timeout = timeout.into().into();
        self
    }

    #[must_use]
    pub fn connect_timeout(mut self, timeout: impl Into<ExactDuration>) -> Self {
        self.connect_timeout = timeout.into().into();
        self.transport = Default::default();
        self
    }

    #[must_use]
    pub fn configure_transport(
        mut self,
        configure: impl Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync + 'static,
    ) -> Self {
        self.configure.push(Arc::new(configure));
        self.transport = Default::default();
        self
    }

    #[must_use]
    pub fn user_agent(mut self, value: &str) -> Self {
        self.user_agent = HeaderValue::try_from(value).ok();
        self
    }

    #[must_use]
    pub fn before_sending(
        mut self,
        hook: impl Fn(PendingRequest) -> PendingRequest + Send + Sync + 'static,
    ) -> Self {
        self.before.push(Arc::new(hook));
        self
    }

    #[must_use]
    pub fn after_response(mut self, hook: impl Fn(&Response) + Send + Sync + 'static) -> Self {
        self.after.push(Arc::new(hook));
        self
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("timeout", &self.timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("before_sending", &self.before.len())
            .field("after_response", &self.after.len())
            .finish_non_exhaustive()
    }
}
