//! 将 Inertia 页面协议接入框架的 HTTP、Blade 与会话机制。

mod session;

use std::{
    any::TypeId,
    convert::Infallible,
    future::Future,
    sync::{Arc, Mutex, OnceLock},
};

use ::inertia::{
    Inertia as ProtocolInertia, Response as ProtocolResponse, axum::InertiaLayer, ssr::HttpGateway,
};

pub use ::inertia::{
    Config, IntoProp, IntoProps, Page as PageObject, Prop, Props, always, defer, lazy, merge,
    optional, props, testing::AssertablePage,
};

use crate::{
    contracts::{http::Middleware as HttpMiddleware, session::Session as _, support::Responsable},
    http::{Body, HttpError, HttpFuture, Next, Request, Response, StatusCode},
    support::{
        HtmlString,
        facades::{App, Config as ConfigFacade, Facade as _, View as ViewFacade, Vite},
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
            let config = Config::new().version(version);
            let failure = Arc::new(Mutex::new(None));
            let root_failure = failure.clone();
            let head_prop = crate::head::inertia_prop_name()?;
            let root_head_prop = head_prop.clone();
            let adapter = self.0.clone();
            let config = config.root_view(move |view: &::inertia::View<'_>| {
                let head = root_head(view, &root_head_prop);
                match adapter.root_view(&RootPage(view, &head)) {
                    Ok(html) => html.to_string(),
                    Err(error) => {
                        *root_failure.lock().expect("Inertia 错误锁中毒") = Some(error);
                        String::new()
                    }
                }
            });
            let config = self.0.configure(configure_ssr(config)?);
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
                            share_head(&inertia, head_prop);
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
            if let Some(error) = failure.lock().expect("Inertia 错误锁中毒").take() {
                return Err(error);
            }
            Ok(response.into())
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

fn share_head(inertia: &ProtocolInertia, name: String) {
    inertia.before_render(move |shared, page| {
        for keys in [&*shared, page] {
            if let Some(key) = keys.keys().find(|key| {
                fn contains_path(parent: &str, child: &str) -> bool {
                    child
                        .strip_prefix(parent)
                        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('.'))
                }

                contains_path(&name, key) || contains_path(key, &name)
            }) {
                return Err(::inertia::props::PropError::new(std::io::Error::other(
                    format!("Inertia 页面属性 `{key}` 与页面头部属性 `{name}` 冲突"),
                )));
            }
        }
        shared.insert(name, ::inertia::try_lazy(|| async { crate::head::keyed() }));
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

    pub fn body(&self) -> HtmlString {
        HtmlString::new(self.0.body)
    }

    pub fn head(&self) -> HtmlString {
        HtmlString::new(self.1)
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
