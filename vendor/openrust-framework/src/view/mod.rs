//! View-facing framework services.

use std::{
    borrow::Cow, collections::HashMap, future::Future, io, path::PathBuf, pin::Pin, sync::Arc,
};

use ::http::{HeaderMap, HeaderName, HeaderValue, header::CONTENT_TYPE};

use crate::cookie::{Cookie, Removal};
use crate::http::{
    Body, HttpError, HttpFuture, IntoResponse, IntoStatusCode, InvalidResponseHeader, Request,
    Response, StatusCode,
};

mod attributes;
mod blade_facade;
pub mod compilers;
mod component;
mod config;
mod javascript;
pub use blade_facade::Blade;
pub(crate) mod console;
pub mod engines;
pub(crate) mod error_bags;
mod error_pages;
mod factory;
mod file_view_finder;
#[cfg(feature = "minijinja")]
mod jinja;
#[cfg(feature = "minijinja")]
pub use jinja::MiniJinja;
pub mod middleware;
mod native;
mod object;
mod rendering;
mod request_data;
mod template;
mod value;
mod view_exception;
mod view_finder;
mod view_service_provider;

use crate::foundation::vite::ViteFacade;
pub use crate::http::Html;
pub use attributes::{AttributeValue, Attributes};
pub use component::{Component, ComponentOutput};
pub use config::ViewConfig;
pub(crate) use config::ViewOrigin;
pub use factory::Factory;
pub use file_view_finder::{FileViewFinder, ViewFile, ViewSource};
pub use javascript::js;
pub use native::{FromViewValue, NativeBlock, NativeContext, NativeResult, NativeTemplate};
pub use object::{ObjectValue, ViewObject};
pub(crate) use rendering::{ComponentRenderer, EscapedEcho};
pub use template::{DataLayers, Engine, Format, Template, TemplateError, TemplateSession};
pub use view_exception::ViewException;
pub use view_finder::ViewFinder;
pub use view_service_provider::ViewServiceProvider;

pub use value::{ViewIndex, ViewNumber, ViewValue};
pub type ViewData = indexmap::IndexMap<String, ViewValue>;

/// 设置当前请求的资源标签 nonce，空字符串清除已设置的值。
#[track_caller]
pub fn use_csp_nonce(nonce: impl Into<String>) {
    ViteFacade::set_view_nonce(nonce.into()).expect("无法设置视图 CSP nonce");
}

#[track_caller]
#[must_use]
pub fn csp_nonce() -> Option<String> {
    ViteFacade::csp_nonce().expect("无法读取视图 CSP nonce")
}

/// 根据开发服务器或构建清单生成可直接插入视图的资源标签。
#[track_caller]
pub fn vite<I, S>(entries: I) -> Html
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let tags = ViteFacade::render(entries, None).expect("无法生成 Vite 资源标签");
    Html::raw(tags.to_html())
}

#[track_caller]
pub fn vite_react_refresh() -> Html {
    let tags = ViteFacade::react_refresh()
        .expect("无法生成 React 热刷新脚本")
        .unwrap_or_default();
    Html::raw(tags.to_html())
}

/// 将可序列化的结构体或映射转换为视图数据。
pub trait IntoViewData {
    fn into_view_data(self) -> ViewResult<ViewData>;
}

impl<T: serde::Serialize> IntoViewData for T {
    fn into_view_data(self) -> ViewResult<ViewData> {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(values)) => Ok(values
                .into_iter()
                .map(|(name, value)| (name, ViewValue::from(value)))
                .collect()),
            Ok(serde_json::Value::Null) => Ok(ViewData::new()),
            Ok(_) => Err(ViewError::RenderFailed(
                io::Error::other("视图数据必须为结构体或映射").into(),
            )),
            Err(error) => Err(ViewError::RenderFailed(Box::new(error))),
        }
    }
}

/// `data!` 构建的视图数据及其延迟转换错误。
#[derive(Debug, Clone, Default)]
pub struct ViewBindings {
    values: ViewData,
    error: Option<Arc<ViewError>>,
}

impl From<ViewData> for ViewBindings {
    fn from(values: ViewData) -> Self {
        Self {
            values,
            error: None,
        }
    }
}

impl std::ops::Deref for ViewBindings {
    type Target = ViewData;

    fn deref(&self) -> &ViewData {
        &self.values
    }
}

impl serde::Serialize for ViewBindings {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Some(error) = &self.error {
            return Err(serde::ser::Error::custom(error));
        }
        serde::Serialize::serialize(&self.values, serializer)
    }
}

impl ViewBindings {
    #[doc(hidden)]
    pub fn insert_result(&mut self, name: String, result: ViewResult<ViewValue>) {
        match result {
            Ok(value) => {
                self.values.insert(name, value);
            }
            Err(error) => {
                self.error.get_or_insert_with(|| Arc::new(error));
            }
        }
    }
}

#[doc(hidden)]
pub struct BindingValue<'a, T: ?Sized>(pub &'a T);

#[doc(hidden)]
pub trait ConvertBindingValue {
    fn convert_binding(self) -> ViewResult<ViewValue>;
}

// 宏调用处通过自动解引用优先保留原生视图值，再回退到 Serde。
impl<T: Clone + Into<ViewValue>> ConvertBindingValue for &&BindingValue<'_, T> {
    fn convert_binding(self) -> ViewResult<ViewValue> {
        Ok(self.0.clone().into())
    }
}

impl<T: serde::Serialize + ?Sized> ConvertBindingValue for &BindingValue<'_, T> {
    fn convert_binding(self) -> ViewResult<ViewValue> {
        serde_json::to_value(self.0)
            .map(ViewValue::from)
            .map_err(|error| ViewError::RenderFailed(Box::new(error)))
    }
}

impl ConvertBindingValue for &&&BindingValue<'_, ViewBindings> {
    fn convert_binding(self) -> ViewResult<ViewValue> {
        match &self.0.error {
            Some(error) => Err(ViewError::RenderFailed(Box::new(error.clone()))),
            None => Ok(self.0.values.clone().into()),
        }
    }
}

/// 构造一组原生或可序列化的视图数据，支持变量简写、标识符键和字符串键。
#[macro_export]
macro_rules! data {
    (@value $value:expr) => {{
        use $crate::view::ConvertBindingValue as _;
        (&&&$crate::view::BindingValue(&$value)).convert_binding()
    }};
    (@insert $data:ident;) => {};
    (@insert $data:ident; $name:ident => $value:expr $(, $($rest:tt)*)?) => {
        $data.insert_result(stringify!($name).trim_start_matches("r#").to_owned(), $crate::data!(@value $value));
        $crate::data!(@insert $data; $($($rest)*)?);
    };
    (@insert $data:ident; $name:literal => $value:expr $(, $($rest:tt)*)?) => {
        $data.insert_result(::std::string::String::from($name), $crate::data!(@value $value));
        $crate::data!(@insert $data; $($($rest)*)?);
    };
    (@insert $data:ident; $name:ident $(, $($rest:tt)*)?) => {
        $data.insert_result(stringify!($name).trim_start_matches("r#").to_owned(), $crate::data!(@value $name));
        $crate::data!(@insert $data; $($($rest)*)?);
    };
    () => { $crate::view::ViewBindings::default() };
    ($($tokens:tt)*) => {{
        let mut data = $crate::view::ViewBindings::default();
        $crate::data!(@insert data; $($tokens)*);
        data
    }};
}

pub use crate::data;
pub type ViewFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type ViewResult<T> = Result<T, ViewError>;

type IterationEntries = Box<dyn Iterator<Item = (ViewValue, ViewValue)>>;
type ViewIteration = Arc<dyn Fn() -> (Option<usize>, IterationEntries) + Send + Sync>;

/// A lookup, compilation, or rendering failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum ViewError {
    InvalidName,
    NotFound,
    OutsideRoot,
    UnknownEngine,
    Unavailable(crate::contracts::container::BindingResolutionError),
    ReadFailed(io::Error),
    CompileFailed(Box<dyn std::error::Error + Send + Sync>),
    RenderFailed(Box<dyn std::error::Error + Send + Sync>),
}

impl std::fmt::Display for ViewError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidName => "Invalid view name.",
            Self::NotFound => "View not found.",
            Self::OutsideRoot => "View is outside the view directory.",
            Self::UnknownEngine => "View engine is unavailable.",
            Self::Unavailable(_) => "View factory is unavailable.",
            Self::ReadFailed(_) => "Could not read the view.",
            Self::CompileFailed(_) => "Could not compile the view.",
            Self::RenderFailed(_) => "Could not render the view.",
        })
    }
}

impl std::error::Error for ViewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ReadFailed(source) => Some(source),
            Self::Unavailable(source) => Some(source),
            Self::CompileFailed(source) | Self::RenderFailed(source) => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// 已渲染根视图的名称与最终绑定数据，保留创建器、组合器及共享数据的结果。
#[derive(Clone)]
pub(crate) struct RenderedView {
    pub(crate) name: String,
    pub(crate) data: ViewData,
    pub(crate) source_path: PathBuf,
    pub(crate) fragment: Option<String>,
    local_bindings: Vec<String>,
    local_json: std::sync::OnceLock<serde_json::Map<String, serde_json::Value>>,
}

impl RenderedView {
    pub(crate) fn local_json(&self) -> &serde_json::Map<String, serde_json::Value> {
        self.local_json.get_or_init(|| {
            self.local_bindings
                .iter()
                .filter_map(|key| Some((key.clone(), self.data.get(key)?.to_json().ok()?)))
                .collect()
        })
    }

    pub(crate) fn diagnostic_data(&self) -> serde_json::Map<String, serde_json::Value> {
        self.local_bindings
            .iter()
            .filter_map(|key| self.data.get(key).map(|value| (key, value)))
            .map(|(key, value)| {
                let properties = value.to_json().unwrap_or_default();
                let data = match value {
                    ViewValue::Instance(instance) => serde_json::json!({
                        "class": instance.diagnostic_type_name(),
                        "properties": properties,
                    }),
                    _ => properties,
                };
                (key.clone(), data)
            })
            .collect()
    }
}

/// A named view to be rendered when the HTTP response is prepared.
#[derive(Clone)]
pub struct View {
    name: Cow<'static, str>,
    data: ViewData,
    binding: Option<Box<ViewBinding>>,
    created: bool,
    creation_error: Option<Arc<ViewError>>,
    options: Option<Box<ViewOptions>>,
}

#[derive(Clone, Default)]
struct ViewOptions {
    fragments: Option<FragmentSelection>,
    iterations: HashMap<String, ViewIteration>,
    gate_arguments: HashMap<String, Arc<crate::auth::access::Argument>>,
    status: Option<StatusCode>,
    headers: HeaderMap,
    cookies: Vec<Cookie>,
    header_error: Option<crate::http::InvalidResponseHeader>,
    old_input: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Clone)]
enum FragmentSelection {
    Named(Vec<String>),
    All,
}

#[derive(Clone)]
struct ViewBinding {
    factory: Factory,
    file: Option<PathBuf>,
}

/// Creates a named view from the current application's view directory.
///
/// Dot-separated names map to directories.
pub fn view(name: impl Into<String>, data: impl IntoViewData) -> View {
    use crate::support::facades::{Facade as _, View as ViewFacade};

    let (data, creation_error) = match data.into_view_data() {
        Ok(data) => (data, None),
        Err(error) => (ViewData::new(), Some(Arc::new(error))),
    };
    let mut view = View {
        name: Cow::Owned(name.into()),
        data,
        binding: None,
        created: false,
        creation_error,
        options: None,
    };
    if view.creation_error.is_none()
        && let Ok(factory) = ViewFacade::get_facade_root()
    {
        view.creation_error = factory.call_creator(&mut view).err().map(Arc::new);
    }
    view
}

impl View {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn data(&self) -> &ViewData {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut ViewData {
        &mut self.data
    }

    pub fn with(mut self, key: impl Into<String>, value: impl Into<ViewValue>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }

    /// 直接渲染表单错误，不写入下一次请求的会话。
    pub fn with_errors(
        mut self,
        errors: impl std::borrow::Borrow<crate::validation::InvalidInput>,
    ) -> Self {
        let errors = errors.borrow();
        let form = errors.page_form();
        if form == "default" {
            self.data
                .insert("errors".into(), serde_json::json!(errors.errors()).into());
        }
        self.data.insert(
            "form_errors".into(),
            serde_json::json!({ (form): errors.errors() }).into(),
        );
        self
    }

    /// 批量绑定视图数据，重复的键采用新的值。
    pub fn with_data(mut self, data: impl Into<ViewBindings>) -> Self {
        let data = data.into();
        self.data.extend(data.values);
        if self.creation_error.is_none() {
            self.creation_error = data.error;
        }
        self
    }

    /// 批量绑定可序列化数据，转换失败时在渲染阶段返回错误。
    pub fn with_serialized_data(mut self, data: impl IntoViewData) -> Self {
        match data.into_view_data() {
            Ok(data) => self.data.extend(data),
            Err(error) => {
                self.creation_error.get_or_insert_with(|| Arc::new(error));
            }
        }
        self
    }

    /// 将可信标记绑定为可直接输出的视图数据。
    pub fn with_html(self, key: impl Into<String>, markup: Html) -> Self {
        self.with(
            key,
            ViewValue::from_object(Arc::new(object::TrustedMarkup(markup))),
        )
    }

    /// 从已加载的请求中提取过滤后的旧输入，仅用于本次渲染。
    pub fn with_input(self, request: &crate::http::Request) -> Self {
        self.with_input_map(request.old_input_snapshot())
    }

    /// 将调用方已过滤的旧输入单独附加给渲染引擎。
    pub fn with_input_map(mut self, input: serde_json::Map<String, serde_json::Value>) -> Self {
        self.options.get_or_insert_default().old_input = Some(input);
        self
    }

    /// 为视图生成的 HTTP 响应设置状态码。
    #[track_caller]
    pub fn with_status(mut self, status: impl IntoStatusCode) -> Self {
        self.options.get_or_insert_default().status = Some(status.into_status_code());
        self
    }

    /// 设置一个响应头，同名响应头会被替换。非法响应头会使视图响应失败。
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        let options = self.options.get_or_insert_default();
        match crate::http::pending_header(name, value) {
            Ok((name, value)) => {
                options.headers.insert(name, value);
            }
            Err(error) => {
                options.header_error.get_or_insert(error);
            }
        }
        self
    }

    /// 批量设置视图的响应头。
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

    /// Registers a fresh keyed iterator per Blade loop, with unknown length.
    pub fn with_iterator<I, F>(self, key: impl Into<String>, create: F) -> Self
    where
        I: Iterator<Item = (ViewValue, ViewValue)> + 'static,
        F: Fn() -> I + Send + Sync + 'static,
    {
        self.with_iteration(key, move || (None, Box::new(create())))
    }

    /// Registers a fresh keyed iterator whose exact length is available without consuming it.
    pub fn with_exact_size_iterator<I, F>(self, key: impl Into<String>, create: F) -> Self
    where
        I: ExactSizeIterator<Item = (ViewValue, ViewValue)> + 'static,
        F: Fn() -> I + Send + Sync + 'static,
    {
        self.with_iteration(key, move || {
            let entries = create();
            (Some(entries.len()), Box::new(entries))
        })
    }

    fn with_iteration(
        mut self,
        key: impl Into<String>,
        create: impl Fn() -> (Option<usize>, IterationEntries) + Send + Sync + 'static,
    ) -> Self {
        self.options
            .get_or_insert_default()
            .iterations
            .insert(key.into(), Arc::new(create));
        self
    }

    /// Adds a typed value or policy target for authorization directives.
    pub fn with_gate_argument<T: Send + Sync + 'static>(
        mut self,
        name: impl Into<String>,
        argument: T,
    ) -> Self {
        self.options
            .get_or_insert_default()
            .gate_arguments
            .insert(name.into(), Arc::new(argument));
        self
    }

    /// Adds a Rust value formatted as text by this application's Blade compiler.
    pub fn with_stringable<T: 'static>(
        self,
        key: impl Into<String>,
        value: &T,
    ) -> ViewResult<Self> {
        use crate::support::facades::{Facade as _, View as ViewFacade};

        let formatted = match &self.binding {
            Some(binding) => binding.factory.compiler().apply_echo_handler(value)?,
            None => ViewFacade::get_facade_root()?
                .compiler()
                .apply_echo_handler(value)?,
        };
        Ok(self.with(key, formatted))
    }

    /// Selects one Blade fragment for the response.
    pub fn fragment(self, name: impl Into<String>) -> Self {
        self.fragments([name])
    }

    /// Selects Blade fragments in the given output order.
    pub fn fragments(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.options.get_or_insert_default().fragments = Some(FragmentSelection::Named(
            names.into_iter().map(Into::into).collect(),
        ));
        self
    }

    /// Selects every captured Blade fragment.
    pub fn all_fragments(mut self) -> Self {
        self.options.get_or_insert_default().fragments = Some(FragmentSelection::All);
        self
    }

    /// Selects a fragment when the caller's condition is true.
    pub fn fragment_if(self, condition: bool, name: impl Into<String>) -> Self {
        self.fragments_if(condition, [name])
    }

    /// Selects fragments when the caller's condition is true.
    pub fn fragments_if(
        mut self,
        condition: bool,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.options.get_or_insert_default().fragments = condition
            .then(|| FragmentSelection::Named(names.into_iter().map(Into::into).collect()));
        self
    }

    /// 在当前应用作用域中渲染视图，返回 HTML。
    #[track_caller]
    pub fn render(&self) -> ViewResult<Html> {
        use crate::support::facades::{self, Facade as _, View as ViewFacade};

        assert!(
            facades::current_container().is_some(),
            "渲染视图需要应用作用域"
        );
        let view = self.clone();
        if let Some(binding) = &self.binding {
            return binding.factory.render_view(view).map(Html::raw);
        }
        ViewFacade::get_facade_root()?
            .render_view(view)
            .map(Html::raw)
    }

    pub(crate) fn render_for_mail(&self, format: Format) -> ViewResult<String> {
        use crate::support::facades::{Facade as _, View as ViewFacade};
        if let Some(binding) = &self.binding {
            return binding.factory.render_mail(self.clone(), format);
        }
        ViewFacade::get_facade_root()?.render_mail(self.clone(), format)
    }

    pub(crate) fn render_response(
        mut self,
        request: &mut Request,
    ) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let (status, headers, header_error) = self.take_response_options();
            let cookies = self.take_response_cookies();
            let factory = self
                .binding
                .as_ref()
                .map(|binding| Arc::new(binding.factory.clone()))
                .or_else(|| request.parts().extensions.get::<Arc<Factory>>().cloned())
                .ok_or_else(|| HttpError::Internal {
                    source: io::Error::other("No view factory is available for this request.")
                        .into(),
                })?;
            let capture_local_json = crate::testing::captures_test_response();
            let (html, original) = render_in_http_scope(request, move || {
                factory.render_in_request(self, capture_local_json)
            })
            .await??;
            Self::built_response(html, original, status, headers, header_error)
                .map(|response| response.with_response_cookies(cookies))
        })
    }

    /// 附加 Cookie 并保留当前响应类型。
    pub fn with_cookie(mut self, cookie: impl Into<Cookie>) -> Self {
        self.options
            .get_or_insert_default()
            .cookies
            .push(cookie.into());
        self
    }

    /// 发送用于删除指定浏览器值的 Cookie。
    pub fn without_cookie(self, cookie: impl Into<Removal>) -> Self {
        self.with_cookie(Cookie::from(cookie.into()))
    }

    fn take_response_cookies(&mut self) -> Vec<Cookie> {
        self.options
            .as_mut()
            .map(|options| std::mem::take(&mut options.cookies))
            .unwrap_or_default()
    }

    fn take_response_options(&mut self) -> (StatusCode, HeaderMap, Option<InvalidResponseHeader>) {
        match self.options.as_mut() {
            Some(options) => (
                options.status.take().unwrap_or(StatusCode::OK),
                std::mem::take(&mut options.headers),
                options.header_error.take(),
            ),
            None => (StatusCode::OK, HeaderMap::new(), None),
        }
    }

    fn built_response(
        html: String,
        original: RenderedView,
        status: StatusCode,
        headers: HeaderMap,
        header_error: Option<InvalidResponseHeader>,
    ) -> Result<Response, HttpError> {
        if let Some(error) = header_error {
            return Err(error.into_http_error());
        }
        let mut response = Response::new((status, Body::from(html)));
        response.parts_mut().extensions.insert(Arc::new(original));
        response.parts_mut().headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        );
        Ok(response.with_headers(headers))
    }
}

/// 在同步 Blade 工作者里保留请求作用域，并在异步侧处理请求查询。
pub(crate) async fn render_in_http_scope<T: Send + 'static>(
    request: &mut Request,
    render: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let context = crate::support::facades::context_snapshot();
    let render_snapshot = crate::http::request_context::ViewRenderSnapshot::capture(request);
    let locale = crate::localization::LocaleSnapshot::capture();
    let scope = crate::container::ScopeSnapshot::capture();
    let errors = middleware::shared_errors();
    let (check_sender, mut checks) = tokio::sync::mpsc::channel(1);
    let request_data = Arc::new(request_data::ViewRequestData::capture(
        request,
        check_sender,
    ));
    let mut rendering = tokio::task::spawn_blocking(move || {
        middleware::render_scope(errors, || {
            locale.run(|| {
                scope.run(|| {
                    context.run(|| {
                        crate::http::request_context::ViewRenderSnapshot::run(
                            render_snapshot,
                            || request_data::render_scope(request_data, render),
                        )
                    })
                })
            })
        })
    });
    loop {
        tokio::select! {
            result = &mut rendering => return result,
            Some(query) = checks.recv() => query.resolve(request).await,
        }
    }
}

impl std::fmt::Debug for View {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("View")
            .field("name", &self.name)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

impl From<crate::contracts::container::BindingResolutionError> for ViewError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}

#[derive(Clone)]
pub(crate) struct PendingView(Arc<View>);

impl IntoResponse for View {
    fn into_response(mut self) -> Response {
        let (status, headers, header_error) = self.take_response_options();
        let cookies = self.take_response_cookies();
        if crate::http::request_context::with_uri(|_| ()).is_some() {
            if header_error.is_some() {
                self.options.get_or_insert_default().header_error = header_error;
            }
            let mut response = Response::empty(status).with_headers(headers);
            response
                .parts_mut()
                .extensions
                .insert(PendingView(Arc::new(self)));
            return response.with_response_cookies(cookies);
        }

        use crate::support::facades::{self, Facade as _, View as ViewFacade};
        assert!(
            facades::current_container().is_some(),
            "渲染视图需要应用作用域"
        );
        let factory = match &self.binding {
            Some(binding) => Ok(binding.factory.clone()),
            None => ViewFacade::get_facade_root().map(|factory| (*factory).clone()),
        };
        let rendered = factory
            .map_err(HttpError::from)
            .and_then(|factory| {
                factory
                    .render_in_request(self, crate::testing::captures_test_response())
                    .map_err(HttpError::from)
            })
            .and_then(|(html, view)| {
                Self::built_response(html, view, status, headers, header_error)
            });
        rendered
            .map(|response| response.with_response_cookies(cookies))
            .unwrap_or_else(Response::failed_build)
    }
}

impl Response {
    pub(crate) fn pending_view_name(&self) -> Option<&str> {
        self.parts()
            .extensions
            .get::<PendingView>()
            .map(|pending| pending.0.name())
    }

    pub(crate) async fn resolve_pending_view(
        &mut self,
        request: &mut Request,
    ) -> Result<(), HttpError> {
        let Some(PendingView(view)) = self.parts_mut().extensions.remove::<PendingView>() else {
            return Ok(());
        };
        let mut rendered = Box::pin(Arc::unwrap_or_clone(view).render_response(request)).await?;
        let parts = rendered.parts_mut();
        let source = self.parts_mut();
        parts.status = source.status;
        parts.version = source.version;
        parts.headers.extend(std::mem::take(&mut source.headers));
        parts
            .extensions
            .extend(std::mem::take(&mut source.extensions));
        *self = rendered;
        Ok(())
    }
}
