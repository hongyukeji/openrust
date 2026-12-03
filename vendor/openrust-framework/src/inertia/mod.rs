//! 将 Inertia 页面协议接入框架的 HTTP、Blade 与会话机制。

mod session;

use std::{
    any::TypeId,
    convert::Infallible,
    future::Future,
    sync::{Arc, Mutex, OnceLock},
};

use ::inertia::{Inertia as ProtocolInertia, Response as ProtocolResponse, axum::InertiaLayer};

pub use ::inertia::{
    Config, IntoProp, IntoProps, Page as PageObject, Prop, Props, always, defer, lazy, merge,
    optional, props, testing::AssertablePage,
};

use crate::{
    contracts::{http::Middleware as HttpMiddleware, support::Responsable},
    http::{Body, HttpError, HttpFuture, Next, Request, Response, StatusCode},
    support::{
        HtmlString,
        facades::{Facade as _, View as ViewFacade, Vite},
    },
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
    fn root_view(&self, page: &RootPage<'_>) -> Result<HtmlString, HttpError> {
        Ok(HtmlString::new(
            ViewFacade::get_facade_root()?.render_view(page.view("app"))?,
        ))
    }

    fn version(&self) -> Option<String> {
        None
    }

    fn share(
        &self,
        request: &mut Request,
    ) -> impl Future<Output = Result<Props, HttpError>> + Send {
        let _ = request;
        async { Ok(Props::new()) }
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

    fn middleware_type_name(&self) -> &'static str {
        std::any::type_name::<M>()
    }

    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let version = self
                .0
                .version()
                .or_else(|| Vite::manifest_hash(None).ok().flatten())
                .unwrap_or_default();
            let config = self.0.configure(Config::new().version(version));
            let failure = Arc::new(Mutex::new(None));
            let root_failure = failure.clone();
            let adapter = self.0.clone();
            let config = config.root_view(move |view: &::inertia::View<'_>| {
                match adapter.root_view(&RootPage(view)) {
                    Ok(html) => html.to_string(),
                    Err(error) => {
                        *root_failure.lock().expect("Inertia 错误锁中毒") = Some(error);
                        String::new()
                    }
                }
            });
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

            let kernel_request = &mut *request;
            let prop_failure = failure.clone();
            let response = CURRENT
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
                            for (key, prop) in shared {
                                inertia.share(key, prop);
                            }
                            CURRENT.with(|active| {
                                let _ = active.set(inertia);
                            });
                            Ok::<_, Infallible>(next.run(kernel_request).await.into())
                        },
                        async move |error| {
                            *prop_failure.lock().expect("Inertia 错误锁中毒") =
                                Some(HttpError::Internal {
                                    source: error.into_inner(),
                                });
                            http::Response::from(Response::empty(StatusCode::INTERNAL_SERVER_ERROR))
                        },
                    ),
                )
                .await
                .unwrap_or_else(|never| match never {});
            if let Some(session) = session
                && let Ok(native) = request.session_mut()
            {
                session.apply(native)?;
            }
            if let Some(error) = failure.lock().expect("Inertia 错误锁中毒").take() {
                return Err(error);
            }
            Ok(response.into())
        })
    }
}

/// 首次加载时用于渲染 Blade 根模板的页面数据。
pub struct RootPage<'a>(&'a ::inertia::View<'a>);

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

    pub fn body(&self) -> HtmlString {
        HtmlString::new(self.0.body)
    }

    pub fn head(&self) -> HtmlString {
        HtmlString::new(self.0.head.join("\n"))
    }

    pub fn view(&self, name: &str) -> View {
        let mut view = view(name.to_owned());
        for (key, value) in self.0.data {
            view = view.with(key, value.clone());
        }
        view.with(
            "page",
            serde_json::to_value(self.0.page).expect("Inertia 页面必须是 JSON 数据"),
        )
        .with("inertia", self.0.body)
        .with("inertia_head", self.head().to_string())
    }
}

/// 路由处理器返回的 Inertia 页面。
pub struct Page(Result<ProtocolResponse, HttpError>);

impl Page {
    fn map(self, configure: impl FnOnce(ProtocolResponse) -> ProtocolResponse) -> Self {
        Self(self.0.map(configure))
    }

    pub fn with(self, key: impl Into<String>, value: impl IntoProp) -> Self {
        self.map(|page| page.with(key, value))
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

impl Responsable for Page {
    async fn to_response(self, _: &mut Request) -> Result<Response, HttpError> {
        use axum::response::IntoResponse as _;
        Ok(self.0?.into_response().into())
    }
}

pub fn render(component: impl Into<String>, props: impl IntoProps) -> Page {
    Page(current().map(|inertia| inertia.render(component, props)))
}

pub fn share(key: impl Into<String>, value: impl IntoProp) -> Result<(), HttpError> {
    current()?.share(key, value);
    Ok(())
}

pub fn flash(key: impl Into<String>, value: impl serde::Serialize) -> Result<(), HttpError> {
    current()?.flash(key, value);
    Ok(())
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
