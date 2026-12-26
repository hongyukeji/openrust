use std::{
    borrow::Cow,
    fmt,
    sync::{Arc, Mutex, OnceLock, PoisonError, Weak},
    time::Instant,
};

use percent_encoding::percent_decode_str;

use crate::{
    container::ParameterValue,
    routing::binding::{BindingPlan, RouteModels},
    validation::secret_paths::SecretStore,
};

use super::{Body, HeaderMap, HttpError, Method, RequestParts, Uri};

mod content_types;
pub(crate) mod context;
pub(super) mod cookies;
mod flash_data;
mod input;
mod input_value;
mod languages;
mod metadata;
mod native;
mod precognition;
pub(crate) mod query;
mod session_lease;
mod signature;
mod validation;
pub(crate) use query::{parse as parse_query, parse_uri as parse_uri_query};
mod url;
pub use url::{FullUrlQueryAddition, FullUrlQueryRemoval};
mod variables;
pub use context::RequestAttributes;
pub use input_value::{RequestField, RequestValue};

type UserCallback = dyn for<'a> Fn(
        &'a mut Request,
        Option<&'a str>,
    ) -> super::HttpFuture<
        'a,
        crate::auth::AuthResult<Option<Arc<dyn crate::contracts::auth::Authenticatable>>>,
    > + Send
    + Sync;
/// 请求级用户解析器，可替换当前请求的默认 Guard 解析。
#[derive(Clone)]
pub struct UserResolver(pub Arc<UserCallback>);
/// 解析器返回的路由信息、参数与模型绑定。
#[derive(Clone, Default)]
pub struct ResolvedRoute {
    pub name: Option<String>,
    pub metadata: Option<crate::routing::RouteMetadata>,
    pub parameters: std::collections::BTreeMap<String, String>,
    pub models: std::collections::BTreeMap<String, ParameterValue>,
}
/// 请求级路由解析器；首次读取后缓存当前路由对象。
#[derive(Clone)]
pub struct RouteResolver(pub Arc<dyn Fn() -> ResolvedRoute + Send + Sync>);

/// An incoming HTTP request with owned metadata and body.
pub struct Request {
    parts: RequestParts,
    pub(crate) proxy: super::ProxyRequest,
    real_method: Option<Method>,
    // 共享借用只能读取请求元数据，正文仍然只通过独占借用访问。
    body: Mutex<Body>,
    pub(crate) received_at: Instant,
    query_cache: OnceLock<Result<serde_json::Value, input::InputFailure>>,
    query_input: Option<serde_json::Value>,
    acceptable_content_types: OnceLock<Vec<String>>,
    languages: OnceLock<Vec<String>>,
    cookie_cache: OnceLock<serde_json::Value>,
    decrypted_cookies: Option<serde_json::Value>,
    pub(crate) cookie_encryption: Option<crate::cookie::CookieEncryption>,
    session: session_lease::SessionLease,
    raw_input: input::RawBody,
    loaded_body_input: Option<input::LoadedBodyInput>,
    body_limit: Option<usize>,
    global_body_limits: super::middleware::BodyLimits,
    route_body_limits: super::middleware::BodyLimits,
    storage_upload: bool,
    form_limits: input::FormLimits,
    pub(crate) streaming_body_limit: Option<usize>,
    payload_input: Option<Result<input::Payload, input::InputFailure>>,
    form_input: Option<serde_json::Value>,
    json_input: Option<Result<input::JsonDocument, input::InputFailure>>,
    pub(crate) validation_secrets: OnceLock<SecretStore>,
    attributes: RequestAttributes,
    route_parameters: context::RouteParameters,
    pub(crate) route_models: RouteModels,
    pub(crate) binding_plan: BindingPlan,
    pub(crate) exceptions: Option<Weak<crate::container::Container>>,
    pub(crate) api_prefix: Option<Arc<str>>,
    pub(crate) api_route: bool,
    pub(crate) matched_route: bool,
    pub(crate) route_name: Option<String>,
    pub(crate) session_block: Option<crate::session::RouteBlock>,
    pub(crate) route_terminators: Vec<Arc<dyn crate::contracts::http::Middleware>>,
}

impl fmt::Debug for Request {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let input = self
            .input_snapshot()
            .or_else(|| self.query(None).ok().flatten())
            .map(|mut value| {
                self.redact_diagnostic_input(&mut value);
                value
            });
        output
            .debug_struct("Request")
            .field("method", self.method())
            .field("path", &self.effective_uri().path())
            .field("headers", &DiagnosticHeaders(self.headers()))
            .field("input", &input)
            .finish_non_exhaustive()
    }
}

struct DiagnosticHeaders<'a>(&'a HeaderMap);

impl fmt::Debug for DiagnosticHeaders<'_> {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ::http::header::{AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION};

        let mut headers = output.debug_map();
        for (name, value) in self.0 {
            if [AUTHORIZATION, COOKIE, PROXY_AUTHORIZATION].contains(name) {
                headers.entry(name, &"[redacted]");
            } else {
                headers.entry(name, value);
            }
        }
        headers.finish()
    }
}

impl Request {
    /// 在不持有请求引用的异步操作中借出当前请求，完成或取消后恢复原实例。
    pub async fn with_container<T>(&mut self, resolve: impl std::future::Future<Output = T>) -> T {
        context::resolving(self, resolve).await
    }

    pub fn from_parts(mut parts: RequestParts, body: Body) -> Self {
        let validation_secrets = parts
            .extensions
            .remove::<SecretStore>()
            .map(OnceLock::from)
            .unwrap_or_default();
        Self {
            parts,
            proxy: Default::default(),
            real_method: None,
            body: Mutex::new(body),
            received_at: Instant::now(),
            query_cache: OnceLock::new(),
            query_input: None,
            acceptable_content_types: OnceLock::new(),
            languages: OnceLock::new(),
            cookie_cache: OnceLock::new(),
            decrypted_cookies: None,
            cookie_encryption: None,
            session: session_lease::SessionLease::default(),
            raw_input: input::RawBody::Unread,
            loaded_body_input: None,
            body_limit: None,
            global_body_limits: Default::default(),
            route_body_limits: Default::default(),
            storage_upload: false,
            form_limits: input::FormLimits::default(),
            streaming_body_limit: None,
            payload_input: None,
            form_input: None,
            json_input: None,
            validation_secrets,
            attributes: RequestAttributes::default(),
            route_parameters: Arc::default(),
            route_models: RouteModels::new(),
            binding_plan: BindingPlan::default(),
            exceptions: None,
            api_prefix: None,
            api_route: false,
            matched_route: false,
            route_name: None,
            session_block: None,
            route_terminators: Vec::new(),
        }
    }
    pub fn parts(&self) -> &RequestParts {
        &self.parts
    }
    pub fn parts_mut(&mut self) -> &mut RequestParts {
        self.query_cache.take();
        self.invalidate_header_caches();
        if self.loaded_body_input.is_none() {
            self.payload_input.take();
        }
        &mut self.parts
    }
    /// 仅变更请求扩展时保留已解析的请求数据。
    pub fn extensions_mut(&mut self) -> &mut ::http::Extensions {
        &mut self.parts.extensions
    }
    pub fn take_body(&mut self) -> Body {
        let body = self.take_raw_body();
        match self
            .streaming_limit()
            .or_else(|| self.effective_body_limit())
        {
            Some(max) => Body::new(http_body_util::Limited::new(body, max)),
            None => body,
        }
    }

    fn take_raw_body(&mut self) -> Body {
        std::mem::replace(self.body_mut(), Body::empty())
    }
    pub fn into_parts(mut self) -> (RequestParts, Body) {
        if let Some(secrets) = self.validation_secrets.take() {
            self.parts.extensions.insert(secrets);
        }
        (
            self.parts,
            self.body
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
    fn body_mut(&mut self) -> &mut Body {
        self.body.get_mut().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// Returns the transport method before a POST method override.
    pub fn get_real_method(&self) -> &Method {
        self.real_method.as_ref().unwrap_or(&self.parts.method)
    }

    /// 返回客户端发送的原始请求目标，保留 Axum 挂载前缀和原始查询串。
    pub fn uri(&self) -> &Uri {
        self.original_uri()
    }

    /// 返回供应用路由使用的 URI，包含可信代理确定的来源。
    pub fn effective_uri(&self) -> &Uri {
        self.proxy.uri.as_ref().unwrap_or(&self.parts.uri)
    }
    /// Returns the query bag or an exact top-level key, independently of the body.
    pub fn query<'a>(
        &self,
        key: impl Into<Option<&'a str>>,
    ) -> Result<Option<serde_json::Value>, super::HttpError> {
        let key = key.into();
        let values = self.query_values()?;
        let value = match (key, values) {
            (None, values) => Some(values),
            (Some(key), serde_json::Value::Object(fields)) => fields.get(key),
            (Some(key), serde_json::Value::Array(fields)) => key
                .parse::<usize>()
                .ok()
                .filter(|index| index.to_string() == key)
                .and_then(|index| fields.get(index)),
            _ => None,
        };
        Ok(value.cloned())
    }

    /// 读取查询参数的精确顶层键，缺失或 null 时采用默认值。
    pub fn query_or(
        &self,
        key: &str,
        default: impl Into<serde_json::Value>,
    ) -> Result<serde_json::Value, super::HttpError> {
        Ok(self
            .query(key)?
            .filter(|value| !value.is_null())
            .unwrap_or_else(|| default.into()))
    }

    fn query_values(&self) -> Result<&serde_json::Value, super::HttpError> {
        if let Some(values) = self.query_input.as_ref() {
            return Ok(values);
        }
        let first_read = self.query_cache.get().is_none();
        let result = self
            .query_cache
            .get_or_init(|| {
                let mut parsed = query::parse_with_limit(
                    self.effective_uri().query().unwrap_or_default(),
                    self.form_limits.parts,
                )?;
                self.apply_parameter_transforms(&mut parsed)?;
                Ok(parsed)
            })
            .as_ref()
            .map_err(|error| error.clone().into());
        if first_read {
            context::refresh_page_form(self);
        }
        result
    }

    pub fn ajax(&self) -> bool {
        self.headers()
            .get("x-requested-with")
            .is_some_and(|value| value == "XMLHttpRequest")
    }

    pub fn pjax(&self) -> bool {
        self.headers()
            .get("x-pjax")
            .is_some_and(|value| !value.is_empty() && value != "0")
    }

    pub fn prefetch(&self) -> bool {
        let header = |name: &str| self.headers().get(name)?.to_str().ok();
        let sec_purpose = header("sec-purpose").and_then(|value| value.split(';').next());
        [sec_purpose, header("purpose"), header("x-moz")]
            .into_iter()
            .flatten()
            .any(|value| value.trim().eq_ignore_ascii_case("prefetch"))
    }

    pub fn user_agent(&self) -> Option<&str> {
        self.headers()
            .get("user-agent")
            .and_then(|value| value.to_str().ok())
    }

    pub async fn user(
        &mut self,
        guard: Option<&str>,
    ) -> crate::auth::AuthResult<Option<Arc<dyn crate::contracts::auth::Authenticatable>>> {
        if let Some(resolver) = self.extensions().get::<UserResolver>().cloned() {
            return (resolver.0)(self, guard).await;
        }
        crate::support::facades::Auth::manager()?
            .resolve_user(self, guard)
            .await
    }

    pub fn fingerprint(&self) -> Result<String, super::HttpError> {
        let route = self
            .route_metadata()
            .ok_or_else(|| super::HttpError::Internal {
                source: std::io::Error::other("无法生成请求指纹：尚未匹配路由").into(),
            })?;
        let mut parts = route.methods.clone();
        parts.extend([
            route.domain.clone().unwrap_or_default(),
            if route.uri == "/" {
                "/".to_owned()
            } else {
                route.uri.trim_matches('/').to_owned()
            },
            self.get_client_ip()
                .map(|ip| ip.to_string())
                .unwrap_or_default(),
        ]);
        let hash = aws_lc_rs::digest::digest(
            &aws_lc_rs::digest::SHA1_FOR_LEGACY_USE_ONLY,
            parts.join("|").as_bytes(),
        );
        Ok(hash
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// 返回 HTTP 内核为当前请求分配的日志关联标识。
    pub fn id(&self) -> Option<&str> {
        self.extensions()
            .get::<super::RequestId>()
            .map(super::RequestId::as_str)
    }

    /// 修改请求头，同时让媒体协商、语言和原始 Cookie 缓存重新读取。
    pub fn headers_mut(&mut self) -> &mut HeaderMap {
        self.invalidate_header_caches();
        &mut self.parts.headers
    }

    fn invalidate_header_caches(&mut self) {
        self.acceptable_content_types.take();
        self.languages.take();
        self.cookie_cache.take();
    }

    /// 读取请求头的首个可见 ASCII 值。
    pub fn header(&self, name: impl ::http::header::AsHeaderName) -> Option<&str> {
        self.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
    }

    /// 读取首个 UTF-8 值，无效名称或编码返回请求错误。
    pub fn try_header(&self, name: &str) -> Result<Option<&str>, super::HttpError> {
        let name = ::http::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| super::HttpError::InvalidRequest)?;
        self.headers()
            .get(name)
            .map(|value| {
                std::str::from_utf8(value.as_bytes()).map_err(|_| super::HttpError::InvalidRequest)
            })
            .transpose()
    }

    pub fn has_header(&self, name: &str) -> bool {
        self.headers().contains_key(name)
    }

    /// 读取由 Bearer 授权方案声明的非空令牌。
    pub fn bearer_token(&self) -> Option<&str> {
        parse_bearer_token(self.header(::http::header::AUTHORIZATION)?)
    }

    /// 读取 UTF-8 Bearer 授权方案，无效编码返回请求错误。
    pub fn try_bearer_token(&self) -> Result<Option<&str>, super::HttpError> {
        Ok(self
            .try_header("authorization")?
            .and_then(parse_bearer_token))
    }

    /// 按原始名称读取首个 Cookie。Web 中间件提供解密值。
    pub fn cookie(&self, name: &str) -> Option<String> {
        if let Some(encryption) = &self.cookie_encryption {
            return encryption.request_cookie(name);
        }
        cookies::parse_native(self.headers())
            .find(|cookie| cookie.name() == name)
            .map(|cookie| cookie.value().to_owned())
    }

    /// 读取应用 Cookie 集合或指定顶层键。
    pub fn cookie_input(
        &self,
        key: Option<&str>,
    ) -> Result<Option<serde_json::Value>, super::HttpError> {
        Ok(self.cookie_value(key)?.cloned())
    }

    /// An empty cookie is present. Missing values and failed decryptions are absent.
    pub fn has_cookie(&self, key: &str) -> Result<bool, super::HttpError> {
        Ok(self.cookie_value(Some(key))?.is_some())
    }

    fn cookie_value(
        &self,
        key: Option<&str>,
    ) -> Result<Option<&serde_json::Value>, super::HttpError> {
        let cookies = match self.decrypted_cookies.as_ref() {
            Some(cookies) => cookies,
            None => self.original_cookies()?,
        };
        Ok(match (key, cookies) {
            (None, cookies) => Some(cookies),
            (Some(key), serde_json::Value::Object(cookies)) => cookies.get(key),
            (Some(key), serde_json::Value::Array(cookies)) => key
                .parse::<usize>()
                .ok()
                .filter(|index| index.to_string() == key)
                .and_then(|index| cookies.get(index)),
            _ => None,
        }
        .filter(|value| key.is_none() || !value.is_null()))
    }

    /// 全局中间件须按进入 Web Cookie 解密层之前的原始值复核。
    pub(crate) fn original_cookies(&self) -> Result<&serde_json::Value, super::HttpError> {
        if let Some(cookies) = self.cookie_cache.get() {
            return Ok(cookies);
        }
        let parsed = cookies::parse(self.headers())?;
        Ok(self.cookie_cache.get_or_init(|| parsed))
    }

    pub(crate) fn replace_cookies(
        &mut self,
        cookies: Option<serde_json::Value>,
    ) -> Option<serde_json::Value> {
        std::mem::replace(&mut self.decrypted_cookies, cookies)
    }

    pub(crate) fn cookie_is_protected(&self, name: &str) -> bool {
        self.cookie_encryption
            .as_ref()
            .is_some_and(|encryption| !encryption.exceptions.contains(name))
    }

    pub fn has_session(&self) -> bool {
        self.session.as_ref().is_some()
    }

    pub fn session(&self) -> Result<&crate::session::Store, crate::session::SessionError> {
        self.session
            .as_ref()
            .ok_or(crate::session::SessionError::Configuration)
    }

    pub fn session_mut(
        &mut self,
    ) -> Result<&mut crate::session::Store, crate::session::SessionError> {
        self.session
            .as_mut()
            .ok_or(crate::session::SessionError::Configuration)
    }

    pub(crate) fn attach_session(&mut self, session: crate::session::Store) {
        context::set_session_state(self, Some(session.request_state()));
        self.session.set(session);
    }

    pub(crate) fn transfer_session(&mut self, holder: &mut Self) {
        holder.session = std::mem::take(&mut self.session);
    }

    pub(crate) fn lend_session(&mut self, holder: &mut Self) -> Result<(), HttpError> {
        holder.session = self.session.lend()?;
        Ok(())
    }

    pub(crate) fn release_session_lease(&mut self) {
        self.session = Default::default();
    }

    pub(crate) fn restore_handler_session(&mut self) -> Result<(), crate::session::SessionError> {
        if self.session.reclaim()? {
            context::set_session_state(
                self,
                self.session.as_ref().map(|store| store.request_state()),
            );
        }
        Ok(())
    }

    pub(crate) fn take_session(&mut self) -> Option<crate::session::Store> {
        context::set_session_state(self, None);
        self.session.reclaim().ok()?;
        self.session.take()
    }

    /// 检查经过可信代理策略计算的连接是否使用 HTTPS。
    pub fn is_secure(&self) -> bool {
        self.secure()
    }

    pub fn secure(&self) -> bool {
        self.proxy
            .secure
            .unwrap_or_else(|| self.effective_uri().scheme_str() == Some("https"))
    }

    /// 返回可信代理解析出的客户端地址或直连对端地址。缺少地址时返回 `0.0.0.0`。
    pub fn ip(&self) -> std::net::IpAddr {
        self.get_client_ip()
            .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
    }

    pub fn get_client_ip(&self) -> Option<std::net::IpAddr> {
        self.ips().first().copied()
    }

    pub fn get_client_ips(&self) -> &[std::net::IpAddr] {
        self.ips()
    }

    pub fn ips(&self) -> &[std::net::IpAddr] {
        self.proxy.ips.as_deref().unwrap_or_else(|| {
            self.parts
                .extensions
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|info| self.proxy.peer.get_or_init(|| info.0.ip().to_canonical()))
                .map_or(&[], std::slice::from_ref)
        })
    }

    pub fn get_base_url(&self) -> &str {
        &self.proxy.prefix
    }

    /// 返回应用路径，保留开头斜杠及已有编码，不包含可信代理的部署前缀。
    pub fn get_path_info(&self) -> &str {
        self.effective_uri().path()
    }

    /// 返回客户端发送的原始路径，保留挂载前缀、斜杠和百分号编码。
    pub fn path(&self) -> &str {
        self.uri().path()
    }

    /// 返回移除两端斜杠的应用路径，根路径返回 `/`。
    pub fn trimmed_path(&self) -> &str {
        let path = self.get_path_info().trim_matches('/');
        if path.is_empty() { "/" } else { path }
    }

    /// Percent-decodes the request path.
    pub fn decoded_path(&self) -> Cow<'_, str> {
        percent_decode_str(self.trimmed_path()).decode_utf8_lossy()
    }

    /// Returns the nonempty segments of the decoded path.
    pub fn segments(&self) -> Vec<String> {
        self.decoded_path()
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Returns the decoded segment at a one-based index.
    pub fn segment(&self, index: usize) -> Option<String> {
        self.decoded_path()
            .split('/')
            .filter(|segment| !segment.is_empty())
            .nth(index.checked_sub(1)?)
            .map(str::to_owned)
    }

    pub fn is_method(&self, method: &str) -> bool {
        self.method().as_str().eq_ignore_ascii_case(method)
    }

    /// 当前解析路由的名称；尊重自定义 RouteResolver。
    pub fn route_name(&self) -> Option<&str> {
        if let Some(route) = self.custom_resolved_route() {
            route.name.as_deref()
        } else {
            self.route_name.as_deref()
        }
    }

    /// 当前匹配的路由。全局中间件与未命中的请求没有当前路由。
    pub fn current_route(&self) -> Option<&crate::routing::CurrentRoute> {
        self.extension()
    }

    /// 按处理器的类型或一组名称模式判断当前路由。
    pub fn route_is<Kind>(&self, matcher: impl crate::routing::RouteMatcher<Kind>) -> bool {
        matcher.matches_route(self)
    }

    /// Matches the decoded request path against a pattern where `*` spans any characters.
    pub fn is(&self, pattern: &str) -> bool {
        matches_pattern(&self.decoded_path(), pattern)
    }

    /// 按原始路径匹配通配符。模式中的空格和非 ASCII 字符会进行百分号编码。
    pub fn resembles(&self, pattern: &str) -> bool {
        let pattern = crate::routing::encode_path_text(pattern.trim_matches('/'));
        matches_pattern(self.path().trim_matches('/'), &pattern)
    }

    /// 检查请求是否匹配 API 路由，或命中应用配置的非空 API 前缀。
    pub fn is_api_request(&self) -> bool {
        self.api_route || self.is_api_path()
    }

    pub(crate) fn wraps_json_errors(&self) -> bool {
        self.parts()
            .extensions
            .get::<super::ApiResultErrors>()
            .is_some()
    }

    /// 匹配 API 前缀本身及其子路径；空前缀不按路径匹配。
    pub fn is_api_path(&self) -> bool {
        self.api_prefix
            .as_deref()
            .filter(|prefix| !prefix.is_empty())
            .is_some_and(|prefix| {
                let path = self.decoded_path();
                path == prefix
                    || path
                        .strip_prefix(prefix)
                        .is_some_and(|suffix| suffix.starts_with('/'))
            })
    }

    pub(crate) fn matches_url_or_path(&self, pattern: &str) -> bool {
        let pattern = if pattern == "/" {
            pattern
        } else {
            pattern.trim_matches('/')
        };
        if self.is(pattern) {
            return true;
        }
        let authority = self
            .effective_uri()
            .authority()
            .map(|value| value.as_str())
            .or_else(|| self.headers().get(::http::header::HOST)?.to_str().ok());
        authority.is_some_and(|authority| {
            let scheme = self.effective_uri().scheme_str().unwrap_or("http");
            let target = self
                .effective_uri()
                .path_and_query()
                .map_or("/", ::http::uri::PathAndQuery::as_str);
            matches_pattern(
                &format!("{scheme}://{authority}{}{target}", self.get_base_url()),
                pattern,
            )
        })
    }

    /// 当前请求实际执行的语言中间件选择状态；未启用时为空。
    /// 当前实际语言请使用 App::current_locale。
    pub fn locale_selection(&self) -> Option<&super::middleware::LocaleSelection> {
        self.extensions()
            .get::<super::middleware::LocaleSelection>()
    }

    /// The named attributes set by server-side application code for this request.
    pub fn attributes(&self) -> &RequestAttributes {
        &self.attributes
    }

    pub fn route(&self, name: &str) -> Option<&str> {
        if let Some(route) = self.custom_resolved_route() {
            return route.parameters.get(name).map(String::as_str);
        }
        self.route_parameters
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// 按名称读取并解析当前路由的域名或路径参数。
    ///
    /// 同名域名和路径参数按域名在前的顺序解析，可用元组读取。
    /// 缺失的可选参数可用 `Option<T>` 读取。参数值不合法时返回 404。
    /// 在匹配路由前调用，或将缺失参数声明为必填类型时，返回 500。
    pub fn route_as<T: serde::de::DeserializeOwned>(&self, name: &str) -> Result<T, HttpError> {
        use crate::routing::params::{MatchedParameters, parameter_error, parse};

        let parse_parameter = |parameters: &[(String, String)]| {
            parse(parameters, |error| {
                if parameters.is_empty() {
                    format!("路由没有参数 `{name}`，可选参数请使用 Option")
                } else {
                    format!(
                        "路由参数 `{name}` 与 {} 不匹配：{error}",
                        std::any::type_name::<T>()
                    )
                }
            })
        };

        if let Some(route) = self.custom_resolved_route() {
            let parameter = route
                .parameters
                .get_key_value(name)
                .map(|(name, value)| (name.clone(), value.clone()));
            return parse_parameter(parameter.as_slice());
        }
        let matched = self
            .extensions()
            .get::<MatchedParameters>()
            .ok_or_else(|| parameter_error(format!("尚未匹配路由，无法读取参数 `{name}`")))?;
        let parameters: Vec<_> = matched
            .0
            .iter()
            .filter(|(key, _)| key == name)
            .cloned()
            .collect();
        parse_parameter(&parameters)
    }

    pub(crate) fn route_parameters(&self) -> &[(String, String)] {
        &self.route_parameters
    }

    pub fn route_model<T: std::any::Any>(&self, name: &str) -> Option<&T> {
        self.route_binding_value(name)?.downcast_ref()
    }

    pub(crate) fn route_binding_value(&self, name: &str) -> Option<&ParameterValue> {
        if let Some(route) = self.custom_resolved_route() {
            return route.models.get(name);
        }
        self.route_models.get(name)
    }

    pub(crate) fn set_route_parameters(&mut self, parameters: Option<Vec<(String, String)>>) {
        use crate::routing::{
            bound::RouteModelLookup,
            params::{MatchedParameters, MatchedPathParameters},
        };

        self.parts.extensions.remove::<RouteModelLookup>();
        self.parts
            .extensions
            .remove::<crate::routing::CurrentRoute>();
        self.parts.extensions.remove::<crate::routing::HandlerId>();
        self.parts.extensions.remove::<MatchedPathParameters>();
        super::axum_path::clear(&mut self.parts.extensions);

        self.route_parameters = match parameters {
            Some(parameters) => {
                let parameters = context::RouteParameters::from(parameters);
                self.parts
                    .extensions
                    .insert(MatchedParameters(parameters.clone()));
                parameters
            }
            None => {
                self.parts.extensions.remove::<MatchedParameters>();
                Arc::default()
            }
        };
        self.route_models.clear();
        self.binding_plan = BindingPlan::default();
        context::set_parameters(&self.attributes, &self.route_parameters);
    }

    pub(crate) fn set_route_model(&mut self, name: String, model: ParameterValue) {
        if let Some(lookup) = self
            .extensions()
            .get::<crate::routing::bound::RouteModelLookup>()
        {
            lookup.set_bound(&name, &model);
        }
        context::set_model(&self.attributes, &name, &model);
        self.route_models.insert(name, model);
    }
}

fn parse_bearer_token(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim_start();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

pub(crate) fn matches_pattern(path: &str, pattern: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return path == pattern;
    };
    let Some(path) = path.strip_prefix(prefix) else {
        return false;
    };
    let Some((middle, suffix)) = rest.rsplit_once('*') else {
        return path.ends_with(rest);
    };
    let Some(path) = path.strip_suffix(suffix) else {
        return false;
    };
    middle
        .split('*')
        .try_fold(path, |remaining, part| {
            remaining.split_once(part).map(|(_, tail)| tail)
        })
        .is_some()
}
