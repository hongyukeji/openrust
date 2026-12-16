//! 将 Inertia 页面协议接入框架的 HTTP、Blade 与会话机制。

mod devtools;
mod live;
mod pagination;
mod request;
mod session;
mod starter;
pub use starter::HandleInertiaRequests;
/// 用于识别同一 Web 组中已注册的任意 Inertia 适配器。
pub(crate) struct AdapterMarker;

pub use crate::http::Response as HttpResponse;
pub use devtools::DevToolsRecorder;
#[doc(hidden)]
pub use live::LiveEvent;
pub use live::{BroadcastName, on, on_channel};
pub use request::Inertia;

use std::{
    any::TypeId,
    convert::Infallible,
    future::Future,
    sync::{Arc, OnceLock},
};

use ::inertia::{
    Inertia as ProtocolInertia, Response as ProtocolResponse, axum::InertiaLayer, ssr::HttpGateway,
};

pub use ::inertia::{
    ChannelType, Config, IntoProp, IntoProps, LiveChannel, LiveListener, Page as PageObject, Prop,
    Props, ProvidesScrollMetadata, ScrollMetadata, ValidationErrors, always, deep_merge, defer,
    lazy, live, merge, null, once, optional, props, scroll, scroll_with, testing::AssertablePage,
    try_lazy,
};

use crate::{
    contracts::{http::Middleware as HttpMiddleware, session::Session as _},
    http::{
        Body, BorrowedNext, Html, HttpError, HttpFuture, IntoResponse, Request, Response,
        StatusCode,
    },
    support::facades::{App, Config as ConfigFacade, Facade as _, Vite},
    view::{View, view},
};

tokio::task_local! {
    static CURRENT: OnceLock<ProtocolInertia>;
}

fn missing_middleware() -> HttpError {
    HttpError::Internal {
        source: std::io::Error::other("当前路由需要 Inertia 中间件").into(),
    }
}

fn current() -> Result<ProtocolInertia, HttpError> {
    CURRENT
        .try_with(|request| request.get().cloned())
        .ok()
        .flatten()
        .ok_or_else(missing_middleware)
}

/// 自定义页面根视图、共享数据及协议配置。
pub trait Middleware: Send + Sync + 'static {
    fn root_view(&self, page: &RootPage<'_>) -> Result<Html, HttpError> {
        Ok(page.view("app").render()?)
    }

    fn version(&self) -> Option<String> {
        None
    }

    fn share(&self, request: &Request) -> impl Future<Output = Result<Props, HttpError>> + Send {
        let _ = request;
        async { Ok(Props::new()) }
    }

    /// 选择路由内异常所使用的 Inertia 页面组件。
    fn error_page(&self) -> Option<&str> {
        None
    }

    fn configure(&self, config: Config) -> Config {
        config
    }
}

/// 将页面协议适配器用于 Web 中间件链。
pub fn middleware<M: Middleware>(middleware: M) -> Arc<Adapter<M>> {
    Arc::new(Adapter(Arc::new(middleware)))
}

pub struct Adapter<M>(Arc<M>);

impl<M: Middleware> HttpMiddleware for Adapter<M> {
    fn middleware_type_id(&self) -> TypeId {
        TypeId::of::<M>()
    }

    fn matches_middleware_type(&self, id: TypeId) -> bool {
        id == TypeId::of::<M>() || id == TypeId::of::<AdapterMarker>()
    }

    fn middleware_type_name(&self) -> &'static str {
        std::any::type_name::<M>()
    }

    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let capture = request.extensions().get::<devtools::Capture>().cloned();
            if let Some(capture) = &capture {
                capture.mark(request);
            }
            let version = self
                .0
                .version()
                .or_else(|| Vite::get_facade_root().ok()?.inertia_version().ok())
                .unwrap_or_default();
            let config = Config::new().version(version);
            let head_prop = crate::head::inertia_prop_name()?;
            let root_head_prop = head_prop.clone();
            type RenderRequest = (::inertia::OwnedView, tokio::sync::oneshot::Sender<String>);
            let (root_sender, mut root_views) = tokio::sync::mpsc::channel::<RenderRequest>(1);
            let config = config.root_view_async(move |view| {
                let root_sender = root_sender.clone();
                async move {
                    let (reply, result) = tokio::sync::oneshot::channel();
                    if root_sender.send((view, reply)).await.is_err() {
                        return String::new();
                    }
                    result.await.unwrap_or_default()
                }
            });
            let config = self.0.configure(configure_ssr(config)?);
            let config = if let Some(observer) = capture.clone() {
                config.observe_page(move |page| observer.page(page))
            } else {
                config
            };
            let shared = self.0.share(request).await?;
            let session = request.session().ok().map(session::Bridge::capture);
            let layer = InertiaLayer::new(config)
                .session(|parts| parts.extensions.get::<session::Bridge>().cloned());
            let mut protocol = http::Request::new(Body::empty());
            *protocol.method_mut() = request.method().clone();
            // 跳转地址沿用内核验证后的来源，避免协议适配器自行信任转发头。
            let path = request
                .uri()
                .path_and_query()
                .map_or("/", |value| value.as_str());
            *protocol.uri_mut() = format!("{}{path}", request.root()?)
                .parse()
                .map_err(|_| HttpError::InvalidRequest)?;
            *protocol.headers_mut() = request.headers().clone();
            protocol.headers_mut().remove("x-forwarded-proto");
            protocol.headers_mut().insert(
                http::header::HOST,
                http::HeaderValue::from_str(&request.http_host()?)
                    .map_err(|_| HttpError::InvalidRequest)?,
            );
            if let Some(session) = &session {
                protocol.extensions_mut().insert(session.clone());
            }
            if let Some(previous) = request
                .session()
                .ok()
                .and_then(|session| session.previous_url())
            {
                protocol
                    .extensions_mut()
                    .insert(::inertia::axum::PreviousUrl(previous.to_owned()));
            }

            let previous = request.extensions_mut().remove::<Inertia>();
            let previous_error = request.extensions_mut().remove::<ErrorPage>();
            let error_page = self.0.error_page().map(str::to_owned);
            let request_access = tokio::sync::Mutex::new(&mut *request);
            let kernel_request = &request_access;
            let failed_request = &request_access;
            let adapter = &self.0;
            let failure_head_prop = head_prop.clone();
            let mut root_failure = None;
            let flash = OnceLock::new();
            let stored_flash = &flash;
            let mut response = {
                let mut protocol = std::pin::pin!(CURRENT
                .scope(
                    OnceLock::new(),
                    layer.handle_with(
                        protocol,
                        |request| async move {
                            let inertia = request
                                .extensions()
                                .get::<ProtocolInertia>()
                                .cloned()
                                .expect("Inertia 层必须为当前请求建立状态");
                            let mut kernel_request = kernel_request.lock().await;
                            kernel_request
                                .extensions_mut()
                                .insert(Inertia(inertia.clone()));
                            if let Some(component) = error_page {
                                kernel_request.extensions_mut().insert(ErrorPage(component));
                            }
                            share_head(&inertia, head_prop, false);
                            for (key, prop) in shared {
                                inertia.share(key, prop);
                            }
                            CURRENT.with(|active| {
                                let _ = active.set(inertia);
                            });
                            let mut response = next.run(&mut kernel_request).await;
                            if let Some(flash) = response.parts_mut().extensions.remove::<crate::http::ResponseFlash>() {
                                let _ = stored_flash.set(flash);
                            }
                            Ok::<_, Infallible>(response.into())
                        },
                        async move |error| {
                            let mut request = failed_request.lock().await;
                            let name = error.type_name();
                            let error = crate::Error::from_boxed(error.into_inner(), name);
                            if request.extensions().get::<ErrorPage>().is_some()
                                && let Some(Inertia(inertia)) = request.inertia()
                            {
                                match adapter.share(&request).await {
                                    Ok(shared) => {
                                        for (key, prop) in shared {
                                            inertia.share(key, prop.rescue());
                                        }
                                    }
                                    Err(share_error) => {
                                        let _ = crate::foundation::exceptions::Exceptions::report_for_request(
                                            &mut request, share_error,
                                        ).await;
                                    }
                                }
                                share_head(&inertia, failure_head_prop, true);
                            }
                            BorrowedNext::render_error(&mut request, error.into()).await.into()
                        },
                    ),
                ));
                loop {
                    tokio::select! {
                        result = &mut protocol => break result.unwrap_or_else(|never| match never {}),
                        Some((view, reply)) = root_views.recv() => {
                            let mut request = request_access.lock().await;
                            let adapter = self.0.clone();
                            let name = root_head_prop.clone();
                            let capture = capture.clone();
                            let Inertia(inertia) = request.inertia().expect("根视图需要 Inertia 请求状态");
                            let result = crate::view::render_in_http_scope(&mut request, move || {
                                CURRENT.sync_scope(OnceLock::from(inertia), || {
                                    let view = view.as_view();
                                    let mut head = root_head(&view, &name);
                                    if let Some(capture) = capture {
                                        capture.append_discovery(&mut head);
                                    }
                                    adapter.root_view(&RootPage(&view, &head))
                                })
                            }).await;
                            let html = match result {
                                Ok(Ok(html)) => html.to_string(),
                                Ok(Err(error)) => {
                                    root_failure = Some(error);
                                    String::new()
                                }
                                Err(error) => {
                                    root_failure = Some(HttpError::Internal { source: Box::new(error) });
                                    String::new()
                                }
                            };
                            let _ = reply.send(html);
                        }
                    }
                }
            };
            let request = request_access.into_inner();
            request.extensions_mut().remove::<Inertia>();
            request.extensions_mut().remove::<ErrorPage>();
            if let Some(previous) = previous {
                request.extensions_mut().insert(previous);
            }
            if let Some(component) = previous_error {
                request.extensions_mut().insert(component);
            }
            if let Ok(native) = request.session_mut() {
                if let Some(session) = session {
                    session.apply(native)?;
                }
                if response.status() == StatusCode::CONFLICT
                    && response.headers().contains_key(::inertia::header::VERSION)
                {
                    native.reflash();
                }
            }
            if let Some(error) = root_failure {
                return Err(error);
            }
            if let Some(flash) = flash.into_inner() {
                response.extensions_mut().insert(flash);
            }
            crate::http::middleware::tag_rendered(response.into()).await
        })
    }
}

fn configure_ssr(config: Config) -> Result<Config, HttpError> {
    if !ConfigFacade::boolean_with_default("inertia.ssr", false)? {
        return Ok(config);
    }
    let gateway = HttpGateway::new()
        .hot_file(Vite::hot_file()?)
        .bundle(App::base_path("bootstrap/ssr/app.js")?)
        .watch(ConfigFacade::boolean_with_default("app.debug", false)?);
    Ok(config.ssr(gateway))
}

#[derive(Clone)]
struct ErrorPage(String);

pub(crate) fn render_error_page(
    request: &Request,
    status: StatusCode,
    message: &str,
) -> Option<Response> {
    let component = &request.extensions().get::<ErrorPage>()?.0;
    let Inertia(inertia) = request.inertia()?;
    let message = if status == StatusCode::FORBIDDEN {
        message
    } else {
        status.canonical_reason().unwrap_or(message)
    };
    crate::http::request_context::with_page_head(|head| head.status = Some(status));
    let response = inertia.render(
        component,
        props! { error => serde_json::json!({
            "status": status.as_u16(),
            "message": message,
        }) },
    );
    Some(pending_page(response, status))
}

impl IntoResponse for ProtocolResponse {
    fn into_response(self) -> Response {
        // 由既有 Inertia 层异步解析属性和根模板。
        Response::from_http(axum::response::IntoResponse::into_response(self))
    }
}

fn pending_page(page: ProtocolResponse, status: StatusCode) -> Response {
    page.into_response().with_status(status)
}

fn share_head(inertia: &ProtocolInertia, name: String, rescue: bool) {
    inertia.before_render(move |shared, page| {
        for keys in [&*shared, page] {
            if !rescue
                && let Some(key) = keys.keys().find(|key| {
                    fn contains_path(parent: &str, child: &str) -> bool {
                        child
                            .strip_prefix(parent)
                            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('.'))
                    }

                    contains_path(&name, key) || contains_path(key, &name)
                })
            {
                return Err(::inertia::props::PropError::new(std::io::Error::other(
                    format!("Inertia 页面属性 `{key}` 与页面头部属性 `{name}` 冲突"),
                )));
            }
        }
        let head = ::inertia::try_lazy(|| async { crate::head::keyed() });
        shared.insert(name, if rescue { head.rescue() } else { head });
        Ok(())
    });
}

// 首屏复用刚解析过的头部属性，保留未与框架标签冲突的 SSR 标记。
fn root_head(view: &::inertia::View<'_>, name: &str) -> String {
    let mut path = name.split('.');
    let head = path
        .next()
        .and_then(|first| view.page.props.get(first))
        .and_then(|first| path.try_fold(first, |value, segment| value.get(segment)));
    let keyed = head
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect::<Vec<_>>();
    let keys = keyed
        .iter()
        .filter_map(|tag| tag_key(tag))
        .collect::<std::collections::HashSet<_>>();
    let has_title = keyed.iter().any(|tag| is_title(tag));
    keyed
        .iter()
        .copied()
        .chain(view.head.iter().map(String::as_str).filter(|tag| {
            !(tag_key(tag).is_some_and(|key| keys.contains(key)) || has_title && is_title(tag))
        }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn tag_key(tag: &str) -> Option<&str> {
    let opening = tag.split_once('>').map_or(tag, |(opening, _)| opening);
    let (_, key) = opening.split_once(" data-inertia=\"")?;
    key.split_once('"').map(|(key, _)| key)
}

fn is_title(tag: &str) -> bool {
    let tag = tag.trim_start().as_bytes();
    tag.get(..6)
        .is_some_and(|name| name.eq_ignore_ascii_case(b"<title"))
        && tag
            .get(6)
            .is_some_and(|byte| *byte == b'>' || byte.is_ascii_whitespace())
}

/// 首次加载时用于渲染 Blade 根模板的页面数据。
pub struct RootPage<'a>(&'a ::inertia::View<'a>, &'a str);

impl RootPage<'_> {
    pub const fn page(&self) -> &PageObject {
        self.0.page
    }

    pub const fn ssr(&self) -> bool {
        self.0.ssr
    }

    pub const fn view_data(&self) -> &serde_json::Map<String, serde_json::Value> {
        self.0.data
    }

    pub fn body(&self) -> Html {
        Html::raw(self.0.body)
    }

    pub fn head(&self) -> Html {
        Html::raw(self.1)
    }

    pub fn view(&self, name: &str) -> View {
        let mut view = view(name, ());
        for (key, value) in self.0.data {
            view = view.with(key, value.clone());
        }
        view.with(
            "page",
            serde_json::to_value(self.0.page).expect("Inertia 页面必须是 JSON 数据"),
        )
        .with_html("inertia", self.body())
        .with_html("inertia_head", self.head())
    }
}

/// 路由处理器返回的 Inertia 页面。
pub struct Page(Result<ProtocolResponse, HttpError>, StatusCode);

impl Page {
    fn map(self, configure: impl FnOnce(ProtocolResponse) -> ProtocolResponse) -> Self {
        Self(self.0.map(configure), self.1)
    }

    pub fn with_status(mut self, status: impl crate::http::IntoStatusCode) -> Self {
        self.1 = status.into_status_code();
        self
    }

    pub fn with(self, key: impl Into<String>, value: impl IntoProp) -> Self {
        self.map(|page| page.with(key, value))
    }

    pub fn with_header<K, V>(self, name: K, value: V) -> Self
    where
        K: TryInto<http::HeaderName>,
        K::Error: std::fmt::Debug,
        V: TryInto<http::HeaderValue>,
        V::Error: std::fmt::Debug,
    {
        self.map(|page| page.with_header(name, value))
    }

    pub fn with_headers<K, V>(self, headers: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: TryInto<http::HeaderName>,
        K::Error: std::fmt::Debug,
        V: TryInto<http::HeaderValue>,
        V::Error: std::fmt::Debug,
    {
        self.map(|page| page.with_headers(headers))
    }

    pub fn preserve_big_integers(self, preserve: bool) -> Self {
        self.map(|page| page.preserve_big_integers(preserve))
    }

    pub fn with_view_data(self, key: impl Into<String>, value: impl serde::Serialize) -> Self {
        self.map(|page| page.with_view_data(key, value))
    }

    pub fn flash(self, key: impl Into<String>, value: impl serde::Serialize) -> Self {
        self.map(|page| page.flash(key, value))
    }

    pub fn clear_history(self) -> Self {
        self.map(ProtocolResponse::clear_history)
    }

    pub fn encrypt_history(self, encrypt: bool) -> Self {
        self.map(|page| page.encrypt_history(encrypt))
    }

    pub fn without_ssr(self) -> Self {
        self.map(ProtocolResponse::without_ssr)
    }
}

impl IntoResponse for Page {
    fn into_response(self) -> Response {
        match self.0 {
            Ok(page) => pending_page(page, self.1),
            Err(error) => Response::failed_build(error),
        }
    }
}

pub fn render(component: impl Into<String>, props: impl IntoProps) -> Page {
    Page(
        current().map(|inertia| inertia.render(component, props)),
        StatusCode::OK,
    )
}

pub fn share(key: impl Into<String>, value: impl IntoProp) -> Result<(), HttpError> {
    current()?.share(key, value);
    Ok(())
}

pub fn flash(key: impl Into<String>, value: impl serde::Serialize) -> Result<(), HttpError> {
    current()?
        .try_flash(key, value)
        .map_err(|error| HttpError::Internal {
            source: error.into(),
        })
}

pub fn location(url: impl AsRef<str>) -> Result<Response, HttpError> {
    Ok(current()?.location(url).map(Body::from).into())
}

pub fn clear_history() -> Result<(), HttpError> {
    current()?.clear_history();
    Ok(())
}

pub fn encrypt_history(encrypt: bool) -> Result<(), HttpError> {
    current()?.encrypt_history(encrypt);
    Ok(())
}

pub fn preserve_fragment() -> Result<(), HttpError> {
    current()?.preserve_fragment();
    Ok(())
}
