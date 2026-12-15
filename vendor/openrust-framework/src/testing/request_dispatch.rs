//! 共用测试请求的 HTTP 内核和响应捕获。
use std::{error::Error, sync::Arc};

use http::{HeaderValue, header};

use crate::{
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::http::Kernel,
    http::{Body, Request},
    support::TestClock,
};

use super::{ResponseCaptureOptions, TestResponse};

#[derive(Clone)]
pub(super) struct Referer {
    pub(super) page: HeaderValue,
    pub(super) host: Option<String>,
}

impl Referer {
    fn resolve(self, app_url: &str) -> HeaderValue {
        let Ok(page) = self.page.to_str() else {
            return self.page;
        };
        if page.contains("://") {
            return self.page;
        }
        let Ok(app) = url::Url::parse(app_url) else {
            return self.page;
        };
        if !matches!(app.scheme(), "http" | "https") {
            return self.page;
        }
        let host = self
            .host
            .as_deref()
            .unwrap_or(&app[url::Position::BeforeHost..url::Position::AfterPort]);
        url::Url::parse(&format!("{}://{host}", app.scheme()))
            .and_then(|root| root.join(page))
            .ok()
            .and_then(|url| HeaderValue::from_str(url.as_str()).ok())
            .unwrap_or(self.page)
    }
}

pub(super) struct DispatchOptions {
    pub(super) capture: ResponseCaptureOptions,
    pub(super) capture_body_failures: bool,
    pub(super) use_host_header: bool,
    pub(super) referer: Option<Referer>,
    pub(super) clock: Option<Arc<TestClock>>,
}

pub(super) async fn dispatch(
    kernel: &mut Kernel,
    request: ::http::Request<Body>,
    options: DispatchOptions,
) -> Result<TestResponse, Box<dyn Error + Send + Sync>> {
    kernel.bootstrap().await?;
    let app = kernel.get_application();
    let clock = options
        .clock
        .or_else(|| app.container().make::<TestClock>().ok())
        .unwrap_or_default();
    let (mut parts, body) = request.into_parts();
    // 测试入口同样通过应用 URL 生成器补全相对地址，保留子路径和根配置。
    if parts.uri.scheme().is_none() {
        let configured = app.config()?.get("app.url");
        let base: ::http::Uri = configured
            .as_ref()
            .and_then(serde_json::Value::as_str)
            .unwrap_or("http://localhost")
            .parse()?;
        let path = parts.uri.to_string();
        if options.use_host_header {
            let path = format!("{}{path}", base.path().trim_end_matches('/'));
            let mut origin = base.into_parts();
            if let Some(host) = parts.headers.get(header::HOST) {
                origin.authority = Some(host.to_str()?.parse()?);
            }
            origin.path_and_query = Some(path.parse()?);
            parts.uri = ::http::Uri::from_parts(origin)?;
        } else {
            use crate::contracts::routing::UrlGenerator as _;
            let generator = app
                .container()
                .get::<crate::routing::UrlGenerator>("url")?
                .with_uri(Some(base.clone()))
                .with_base_url(base.path().trim_end_matches('/').to_owned());
            let target = generator.to(path.strip_prefix('/').unwrap_or(&path), &[], None)?;
            parts.uri = target.trim_matches('/').parse()?;
        }
    }
    if options.use_host_header
        && !parts.headers.contains_key(header::HOST)
        && let Some(authority) = parts.uri.authority()
    {
        parts
            .headers
            .insert(header::HOST, HeaderValue::from_str(authority.as_str())?);
    }
    if let Some(referer) = options.referer {
        let configured = app.config()?.get("app.url");
        let base = configured
            .as_ref()
            .and_then(serde_json::Value::as_str)
            .unwrap_or("http://localhost");
        parts.headers.insert(header::REFERER, referer.resolve(base));
    }
    let test_request_uri = options.use_host_header.then(|| parts.uri.clone());
    let referer = parts
        .headers
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut request = Request::from_http(::http::Request::from_parts(parts, body));
    let (response, exceptions) =
        super::exception_handler_fake::collect_response_exceptions(async {
            let (parts, body) =
                super::exception_handler_fake::catch_reported(kernel.handle(&mut request))
                    .await?
                    .into_parts();
            let response_time: std::time::SystemTime =
                clock.now().unwrap_or_else(jiff::Timestamp::now).into();
            let urls = app
                .container()
                .get::<crate::routing::UrlGenerator>("url")?
                .for_request(&request);
            let captured = app
                .scope(async {
                    if options.capture_body_failures {
                        super::body_capture::capture_with_failure(body, options.capture).await
                    } else {
                        TestResponse::capture_body(body, options.capture)
                            .await
                            .map(|body| (body, None))
                    }
                })
                .await;
            use crate::contracts::session::Session as _;
            let session = request
                .session()
                .ok()
                .map(|session| serde_json::to_value(session.all()).expect("Session 可序列化"))
                .unwrap_or_default();
            let session_login_key = if session.is_object() {
                use crate::auth::{AuthManager, SessionGuard};
                let guard = AuthManager::selected_guard(&request)
                    .map(str::to_owned)
                    .or_else(|| {
                        app.container()
                            .make::<AuthManager>()
                            .ok()
                            .map(|auth| auth.get_default_driver())
                    });
                guard.as_deref().map(SessionGuard::storage_key)
            } else {
                None
            };
            kernel.terminate(request.parts(), &parts).await;
            let encrypter = app
                .container()
                .make::<dyn crate::contracts::encryption::Encrypter>()
                .ok();
            let (body, body_failure) = captured?;
            let mut response = TestResponse::from_parts(parts, body, response_time)
                .with_body_failure(body_failure)
                .with_request_context(urls, clock.clone(), referer)
                .with_session(session, session_login_key)
                .with_encrypter(encrypter);
            response.test_request_uri = test_request_uri;
            #[cfg(feature = "inertia")]
            if response.header("x-inertia") == Some("true")
                && app.container().bound::<crate::head::HeadConfig>()
            {
                response.inertia_head_prop = Some(
                    app.container()
                        .make::<crate::head::HeadConfig>()?
                        .inertia_prop_name()
                        .to_owned(),
                );
            }
            Ok::<_, Box<dyn Error + Send + Sync>>(response)
        })
        .await;
    response.map(|response| response.with_exceptions(exceptions))
}
