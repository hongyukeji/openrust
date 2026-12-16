use std::{
    any::type_name_of_val,
    collections::{HashMap, HashSet},
    panic::Location,
    path::Path,
    sync::Arc,
};

use serde::Serialize;

use crate::{
    contracts::routing::{Handler, Registrar, UrlRoutable},
    contracts::{container::Container as _, events::Dispatcher as _},
    http::{
        BorrowedNext, HttpError, HttpFuture, Method, Request, Response, StatusCode,
        middleware::{BodyLimits, MethodOverrideApplied, TimedOut, Timeout},
    },
};

use super::{
    BindingContext, HandlerId, IntoMiddleware, MiddlewareEntry, Route, RouteGroup, RouterGroup,
    RoutingError,
    binding::{self, Resolver},
    events::RouteMatched,
    middleware::{MiddlewareRegistry, MiddlewareStack},
    request_path::RequestPath,
    route::RouteCaptures,
    route_pattern::constraint,
    static_mount::StaticMount,
};

const VERBS: &[&str] = &[
    "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "QUERY",
];

enum RouteResolution<'a> {
    Matched(&'a Route),
    MethodNotAllowed {
        allowed: Vec<Method>,
        route: &'a Route,
    },
    Missing(Option<&'a Route>),
}

#[derive(Default)]
struct HostMatches<'a> {
    routes: Vec<(&'a Method, usize, &'a Route)>,
    fallback: Option<(usize, &'a Route, bool)>,
}

impl<'a> HostMatches<'a> {
    fn consider(
        &mut self,
        method: &'a Method,
        index: usize,
        route: &'a Route,
        path: &RequestPath<'_>,
        segments: &mut Option<usize>,
        requested: bool,
    ) {
        if route.is_fallback {
            if self.fallback.is_none_or(|(previous, candidate, _)| {
                route.is_more_specific_than(candidate)
                    || (!candidate.is_more_specific_than(route) && index < previous)
            }) {
                self.fallback = Some((index, route, requested));
            }
            return;
        }

        if let Some(previous) = self.routes.iter_mut().find(|entry| entry.0 == method) {
            let (_, previous_index, previous_route) = *previous;
            let prefer_route =
                if method == Method::HEAD && route.implicit_head != previous_route.implicit_head {
                    !route.implicit_head
                } else {
                    let shape = route.shape_at(path, segments);
                    let previous_shape = previous_route.shape_at(path, segments);
                    let (more_specific, less_specific) = if shape.uri == previous_shape.uri {
                        (
                            route.is_more_specific_than(previous_route),
                            previous_route.is_more_specific_than(route),
                        )
                    } else {
                        (
                            shape.is_more_specific_than(previous_shape),
                            previous_shape.is_more_specific_than(shape),
                        )
                    };
                    more_specific || (!less_specific && index < previous_index)
                };
            if prefer_route {
                *previous = (method, index, route);
            }
        } else {
            self.routes.push((method, index, route));
        }
    }
}

struct RouteDispatcher<'a>(&'a dyn Handler, Timeout);

impl Handler for RouteDispatcher<'_> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        let result = if request.is_precognitive() {
            self.0.handle_precognitive(request)
        } else {
            self.0.handle(request)
        };
        let Some(after) = self.1.duration() else {
            return result;
        };
        Box::pin(async move {
            tokio::time::timeout(after, result)
                .await
                .map_err(|_| HttpError::TimedOut(TimedOut::new(after)))?
        })
    }
}

/// Converts a route callback into a handler for the HTTP pipeline.
#[diagnostic::on_unimplemented(
    message = "这个函数无法处理路由请求",
    label = "处理器参数、返回值或异步约束不匹配",
    note = "检查参数和响应类型，并将 Valid<T> 或 Json<T> 等读取正文的参数放在最后",
    note = "可在异步函数上使用 #[openrust::routing::debug_handler] 查看定义处的诊断"
)]
pub trait IntoRouteHandler<Arguments> {
    /// 允许登记端保留原始处理器身份，第三方适配器可以沿用默认行为。
    #[doc(hidden)]
    fn routing_identity(&self) -> Option<HandlerId> {
        None
    }

    fn into_route_handler(self) -> Arc<dyn Handler>;
}

impl<H: Handler + 'static> IntoRouteHandler<(Request,)> for H {
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(self)
    }
}

/// Registers routes and dispatches requests to their handlers.
#[derive(Default)]
pub struct Router {
    routes: Vec<Route>,
    pub(super) registration_error: Option<RoutingError>,
    rejected_route: Option<Box<Route>>,
    by_method: HashMap<Method, Vec<usize>>,
    groups: Vec<RouteGroup>,
    patterns: HashMap<String, String>,
    pub(super) resource_verb_overrides: HashMap<String, String>,
    bindings: HashMap<String, Resolver>,
    static_mounts: Vec<StaticMount>,
    package_assets: Option<Arc<super::assets::PackageAssets>>,
    has_domains: bool,
    has_streaming_routes: Option<bool>,
    route_cache: Option<super::route_cache::RouteCache>,
    locale_middleware: Vec<Arc<dyn crate::contracts::http::Middleware>>,
    group_middleware: HashMap<String, Vec<MiddlewareEntry>>,
}

/// Metadata for the methods that still dispatch to a registered route.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RouteListEntry {
    pub domain: Option<String>,
    pub method: String,
    pub uri: String,
    pub name: Option<String>,
    pub action: String,
    pub path: String,
    #[serde(skip)]
    pub vendor: bool,
    pub middleware: Vec<String>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    /// 在现有组末尾追加中间件，保留应用装配的Cookie、会话及优先级。
    pub fn push_middleware_to_group(
        &mut self,
        group: impl Into<String>,
        middleware: MiddlewareEntry,
    ) -> &mut Self {
        let entries = self.group_middleware.entry(group.into()).or_default();
        if !entries.iter().any(|entry| match (entry, &middleware) {
            (MiddlewareEntry::Named(a), MiddlewareEntry::Named(b)) => a == b,
            (MiddlewareEntry::Instance(a), MiddlewareEntry::Instance(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }) {
            entries.push(middleware);
        }
        self
    }

    fn middleware_registry(&self, registry: &MiddlewareRegistry) -> MiddlewareRegistry {
        let mut registry = registry.clone();
        for (group, entries) in &self.group_middleware {
            registry
                .groups
                .entry(group.clone())
                .or_default()
                .extend(entries.iter().cloned());
        }
        registry
    }

    pub(crate) fn compile_cache(&self) -> Option<super::route_cache::RouteCache> {
        (!self.by_method.is_empty())
            .then(|| super::route_cache::RouteCache::compile(&self.by_method, &self.routes))
    }

    pub(crate) fn load_cache(&mut self, path: &std::path::Path) -> bool {
        self.route_cache =
            super::route_cache::RouteCache::load(path, &self.by_method, &self.routes);
        self.route_cache.is_some()
    }

    pub(crate) fn url_routes(&self) -> super::url_generator::UrlRoutes {
        let active: HashSet<_> = self.by_method.values().flatten().copied().collect();
        let mut urls = super::url_generator::UrlRoutes {
            package_assets: self.package_assets.clone(),
            ..Default::default()
        };
        use super::url_generator::HandlerDestination;
        for (index, route) in self.routes.iter().enumerate() {
            if !active.contains(&index) {
                continue;
            }
            if let Some(name) = route.get_name() {
                urls.named
                    .entry(name.to_owned())
                    .or_insert_with(|| route.url_pattern());
            }
            if let Some(handler) = route.handler_id {
                let target = route.url_pattern();
                urls.handlers
                    .entry(handler)
                    .and_modify(|existing| {
                        if let HandlerDestination::Unique(previous) = existing
                            && !previous.same_path(&target)
                        {
                            *existing = HandlerDestination::Ambiguous;
                        }
                    })
                    .or_insert(HandlerDestination::Unique(target));
            }
        }
        // the framework rebuilds the action lookup with domain routes first.
        for domain in [true, false] {
            for (index, route) in self.routes.iter().enumerate() {
                if route.domain.is_some() == domain
                    && active.contains(&index)
                    && let Some(action) = &route.controller_action
                {
                    urls.actions
                        .entry(action.clone())
                        .or_insert_with(|| route.url_pattern());
                }
            }
        }
        urls
    }

    pub(crate) fn register_package_assets(
        &mut self,
        entries: Vec<(String, crate::embed::Embedded)>,
        public: &std::path::Path,
        debug: bool,
    ) -> Result<(), RoutingError> {
        self.package_assets = Some(Arc::new(super::assets::PackageAssets::new(
            entries, public, debug,
        )?));
        Ok(())
    }

    pub(crate) fn route_table(
        &self,
        registry: &MiddlewareRegistry,
        locale: &crate::http::middleware::SetLocale,
    ) -> Result<super::RouteTable, RoutingError> {
        let registry = self.middleware_registry(registry);
        let groups = registry.resolve_groups()?;
        let mut records = self.routes_with_methods().collect::<Vec<_>>();
        records.sort_by_key(|(route, _)| route.is_fallback);
        let mut table = super::RouteTable::default();
        for (route, mut methods) in records {
            let methods = if ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"]
                .iter()
                .all(|method| methods.contains(method))
            {
                vec!["ANY".to_owned()]
            } else {
                methods.sort_unstable_by_key(|method| {
                    route.methods.iter().position(|value| value == method)
                });
                methods.into_iter().map(str::to_owned).collect()
            };
            let mut stack = registry.resolve_stack(
                route.middleware_entries(),
                &route.excluded_middleware,
                &route.excluded_middleware_types,
                &groups,
            )?;
            Self::insert_route_locale(&mut stack, locale);
            let info = super::RouteInfo {
                methods,
                uri: route.uri.clone(),
                domain: route.domain.clone(),
                handler: route.handler_description().to_owned(),
                middleware: stack
                    .iter()
                    .map(|item| item.middleware_type_name().to_owned())
                    .collect(),
            };
            table.record(info, route.handler_id);
        }
        Ok(table)
    }

    pub fn get_routes(&self) -> Vec<RouteListEntry> {
        self.routes_with_info().map(|(_, info)| info).collect()
    }

    /// 在应用装配阶段拒绝重复方法和参数名称不同的同形普通路由。
    pub(crate) fn validate_unique_routes(&mut self) -> Result<(), RoutingError> {
        if let Some(error) = self.registration_error.take() {
            return Err(error);
        }
        let mut registered = HashMap::with_capacity(self.routes.len());
        let mut shapes = HashMap::new();
        let mut methods = HashSet::new();
        for route in self.routes.iter().filter(|route| !route.is_fallback) {
            let domain = route.domain.as_deref();
            for uri in route.registration_paths() {
                if let Some(shape) = route.registration_shape(uri) {
                    let (first_uri, first) = *shapes
                        .entry((route.storage_mount, domain, shape))
                        .or_insert((uri, route.definition));
                    if first_uri != uri {
                        return Err(RoutingError::ConflictingRouteShape {
                            first_uri: first_uri.into(),
                            second_uri: uri.into(),
                            domain: domain.map(str::to_owned),
                            first,
                            second: route.definition,
                        });
                    }
                }
                methods.clear();
                for method in route.methods.iter().map(String::as_str) {
                    if (method == "HEAD" && route.implicit_head) || !methods.insert(method) {
                        continue;
                    }
                    if let Some(first) = registered
                        .insert((route.storage_mount, domain, uri, method), route.definition)
                    {
                        return Err(RoutingError::DuplicateRoute {
                            method: method.into(),
                            uri: uri.into(),
                            domain: domain.map(str::to_owned),
                            first,
                            second: route.definition,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn has_health_route_conflict(&self, uri: &str) -> bool {
        self.routes.iter().any(|route| {
            route.registration_uri() == uri
                && route
                    .methods
                    .iter()
                    .any(|method| matches!(method.as_str(), "GET" | "HEAD"))
        })
    }

    pub(crate) fn resolved_route_info(
        &self,
        registry: &MiddlewareRegistry,
    ) -> Result<Vec<RouteListEntry>, RoutingError> {
        let registry = self.middleware_registry(registry);
        let groups = registry.resolve_groups()?;
        self.routes_with_info()
            .map(|(route, mut info)| {
                let stack = registry.resolve_stack(
                    route.middleware_entries(),
                    &route.excluded_middleware,
                    &route.excluded_middleware_types,
                    &groups,
                )?;
                info.middleware = registry.describe_stack(&stack);
                Ok(info)
            })
            .collect()
    }

    fn routes_with_methods(&self) -> impl Iterator<Item = (&Route, Vec<&str>)> {
        let mut methods_by_route = vec![Vec::new(); self.routes.len()];
        for (method, indices) in &self.by_method {
            for &index in indices {
                methods_by_route[index].push(method.as_str());
            }
        }

        self.routes
            .iter()
            .zip(methods_by_route)
            .filter(|(_, methods)| !methods.is_empty())
    }

    fn routes_with_info(&self) -> impl Iterator<Item = (&Route, RouteListEntry)> {
        self.routes_with_methods().map(|(route, mut methods)| {
            methods.sort_unstable_by_key(|method| {
                (
                    VERBS
                        .iter()
                        .position(|verb| verb == method)
                        .unwrap_or(VERBS.len()),
                    *method,
                )
            });
            let uri = route
                .uri
                .strip_prefix('/')
                .filter(|uri| !uri.is_empty())
                .unwrap_or(&route.uri);
            let file = route.definition.file().replace('\\', "/");
            let vendor = file.split('/').any(|component| component == "vendor");
            (
                route,
                RouteListEntry {
                    domain: route.domain.clone(),
                    method: methods.join("|"),
                    uri: uri.to_owned(),
                    name: route.get_name().map(str::to_owned),
                    action: route
                        .controller_action
                        .as_deref()
                        .unwrap_or(route.action.as_ref())
                        .to_owned(),
                    path: format!("{file}:{}", route.definition.line()),
                    vendor,
                    middleware: route
                        .middleware_entries()
                        .map(|middleware| match middleware {
                            MiddlewareEntry::Named(name) => name.clone(),
                            MiddlewareEntry::Instance(_) => "Closure".to_owned(),
                        })
                        .collect(),
                },
            )
        })
    }

    // 构造阶段保留首个错误，统一在路由表校验时报告。失败后的链式设置不能改到上一条路由。
    fn finish_registration(&mut self, result: Result<(), RoutingError>) -> &mut Route {
        if let Err(error) = result {
            self.registration_error.get_or_insert(error);
            return self.rejected_route.get_or_insert_with(|| {
                let handler = (|| async { crate::abort(404) }).into_route_handler();
                Box::new(
                    Route::new("/".into(), None, handler, Vec::new(), HashMap::new())
                        .expect("固定根路径不含参数或约束"),
                )
            });
        }
        self.routes.last_mut().expect("登记成功时已追加路由")
    }

    #[track_caller]
    pub fn get<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::GET], uri, handler)
    }

    /// 注册仅接受 POST 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn post<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::POST], uri, handler)
    }

    /// 注册仅接受 PUT 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn put<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::PUT], uri, handler)
    }

    /// 注册仅接受 PATCH 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn patch<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::PATCH], uri, handler)
    }

    /// 注册仅接受 DELETE 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn delete<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::DELETE], uri, handler)
    }

    /// 注册仅接受 OPTIONS 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn options<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&[Method::OPTIONS], uri, handler)
    }

    /// 注册仅接受 QUERY 的路由，并返回可配置的路由对象。
    #[track_caller]
    pub fn query<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> Result<&mut Route, RoutingError> {
        self.r#match(
            &[Method::from_bytes(b"QUERY").expect("有效的 QUERY 方法")],
            uri,
            handler,
        )
    }

    /// 登记七种常规方法，其他方法用 on 显式选择。
    #[track_caller]
    pub fn any<Arguments>(
        &mut self,
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        self.on(&Self::all_methods(), uri, handler)
    }

    pub(crate) fn all_methods() -> [Method; 7] {
        [
            Method::GET,
            Method::HEAD,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ]
    }

    /// 为 GET 和 HEAD 注册后备路由，继承组的前缀、域名和中间件。
    #[track_caller]
    pub fn fallback<Arguments>(&mut self, handler: impl IntoRouteHandler<Arguments>) -> &mut Route {
        let result = self
            .register_fallback(handler, std::panic::Location::caller())
            .map(|_| ());
        self.finish_registration(result)
    }

    pub(crate) fn register_fallback<Arguments>(
        &mut self,
        handler: impl IntoRouteHandler<Arguments>,
        definition: &'static std::panic::Location<'static>,
    ) -> Result<&mut Route, RoutingError> {
        let uri = if self.route_file_group() == Some(super::Group::Api)
            && self.groups.iter().any(|group| !group.prefix.is_empty())
        {
            "/{fallbackPlaceholder?}"
        } else {
            "/{fallbackPlaceholder}"
        };
        let route = self.register_with(&[Method::GET], uri, handler, definition)?;
        route.r#where("fallbackPlaceholder", ".*")?;
        Ok(route.fallback())
    }

    fn route_file_group(&self) -> Option<super::Group> {
        self.groups.iter().rev().find_map(|group| group.file_group)
    }

    /// 注册直接渲染视图的 GET/HEAD 路由。
    #[track_caller]
    pub fn view(
        &mut self,
        uri: &str,
        view: &str,
        options: super::ViewRouteOptions,
    ) -> Result<&mut Route, RoutingError> {
        self.register_view(uri, view, options, Location::caller())
    }

    pub(crate) fn register_view(
        &mut self,
        uri: &str,
        view: &str,
        options: super::ViewRouteOptions,
        definition: &'static Location<'static>,
    ) -> Result<&mut Route, RoutingError> {
        let route = self.register_with(
            &[Method::GET],
            uri,
            super::ViewController::new(view, options),
            definition,
        )?;
        route.target_description = Some(format!("view {view}"));
        Ok(route)
    }

    /// 注册仅接收共享属性的 Inertia 页面，接受 GET 和 HEAD。
    #[cfg(feature = "inertia")]
    #[track_caller]
    pub fn inertia(&mut self, uri: &str, component: &str) -> Result<&mut Route, RoutingError> {
        let page = component.to_owned();
        let route = self.r#match(&[Method::GET], uri, move || {
            crate::inertia::render(page.clone(), ())
        })?;
        route.action = format!("inertia {component}").into();
        route.handler_id = None;
        Ok(route)
    }

    /// 为指定的标准 HTTP 方法注册路由。GET 仍自动提供 HEAD。
    #[track_caller]
    pub fn on<Arguments>(
        &mut self,
        methods: &[Method],
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> &mut Route {
        let result = self.try_on(methods, uri, handler).map(|_| ());
        self.finish_registration(result)
    }

    /// 供需要立即处理注册错误的动态路由使用。
    #[track_caller]
    pub fn try_on<Arguments>(
        &mut self,
        methods: &[Method],
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> Result<&mut Route, RoutingError> {
        if let Some(method) = methods.iter().find(|method| {
            !matches!(
                method.as_str(),
                "GET"
                    | "HEAD"
                    | "POST"
                    | "PUT"
                    | "PATCH"
                    | "DELETE"
                    | "OPTIONS"
                    | "TRACE"
                    | "CONNECT"
            )
        }) {
            return Err(RoutingError::UnsupportedMethod {
                method: method.clone(),
            });
        }
        self.r#match(methods, uri, handler)
    }

    #[track_caller]
    pub fn r#match<Arguments>(
        &mut self,
        methods: &[Method],
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
    ) -> Result<&mut Route, RoutingError> {
        self.register_with(methods, uri, handler, Location::caller())
    }

    pub(crate) fn register_with<Arguments>(
        &mut self,
        methods: &[Method],
        uri: &str,
        handler: impl IntoRouteHandler<Arguments>,
        definition: &'static Location<'static>,
    ) -> Result<&mut Route, RoutingError> {
        let action = type_name_of_val(&handler);
        let identity = handler.routing_identity();
        let route = Registrar::r#match(self, methods, uri, handler.into_route_handler())?;
        route.definition = definition;
        route.handler_id = identity;
        if !action.contains("{{closure}}") {
            route.action = action.into();
        }
        Ok(route)
    }

    /// 注册默认返回 302 的重定向路由。
    #[track_caller]
    pub fn redirect(&mut self, uri: &str, target: &str) -> &mut Route {
        let result = self
            .redirect_with_status(uri, target, crate::http::StatusCode::FOUND)
            .map(|_| ());
        self.finish_registration(result)
    }

    /// 注册返回指定状态的重定向路由。
    #[track_caller]
    pub fn redirect_with_status(
        &mut self,
        uri: &str,
        target: &str,
        status: crate::http::StatusCode,
    ) -> Result<&mut Route, RoutingError> {
        let invalid = |reason| RoutingError::InvalidRedirectTarget {
            uri: uri.to_owned(),
            target: target.to_owned(),
            reason,
        };
        let template = super::redirect_target::RedirectTarget::parse(target).map_err(invalid)?;
        let handler = Arc::new(super::redirector::RedirectRoute::new(template, status));
        let mut route = self.prepare_route(uri, handler.clone())?;
        handler.check_target(&route).map_err(invalid)?;
        route.target_description = Some(format!("redirect {status} → {target}"));
        Ok(self.insert_route(&Self::all_methods(), route))
    }

    #[track_caller]
    pub fn permanent_redirect(&mut self, uri: &str, target: &str) -> &mut Route {
        let result = self
            .redirect_with_status(uri, target, crate::http::StatusCode::MOVED_PERMANENTLY)
            .map(|_| ());
        self.finish_registration(result)
    }

    pub fn prefix(&mut self, prefix: &str) -> RouterGroup<'_> {
        RouterGroup::new(self).prefix(prefix)
    }

    pub fn domain(&mut self, domain: &str) -> RouterGroup<'_> {
        RouterGroup::new(self).domain(domain)
    }

    pub fn middleware(&mut self, middleware: impl IntoMiddleware) -> RouterGroup<'_> {
        RouterGroup::new(self).middleware(middleware)
    }

    pub fn with_head(&mut self, head: crate::head::Head) -> RouterGroup<'_> {
        RouterGroup::new(self).with_head(head)
    }

    pub fn without_middleware<M: 'static>(&mut self) -> RouterGroup<'_> {
        RouterGroup::new(self).without_middleware::<M>()
    }

    pub fn scope_bindings(&mut self) -> RouterGroup<'_> {
        RouterGroup::new(self).scope_bindings()
    }

    pub fn without_scoped_bindings(&mut self) -> RouterGroup<'_> {
        RouterGroup::new(self).without_scoped_bindings()
    }

    /// 登记一组仅继承外层属性的路由。
    pub fn group(&mut self, register: impl FnOnce(&mut Self)) {
        register(self)
    }

    pub fn try_group(
        &mut self,
        register: impl FnOnce(&mut Self) -> Result<(), RoutingError>,
    ) -> Result<(), RoutingError> {
        register(self)
    }

    /// 登记带显式组配置的路由。
    pub fn group_with(
        &mut self,
        group: RouteGroup,
        register: impl FnOnce(&mut Self) -> Result<(), RoutingError>,
    ) -> Result<(), RoutingError> {
        self.push_group(group);
        let result = register(self);
        self.pop_group();
        result
    }

    pub(crate) fn mount_static(
        &mut self,
        prefix: &str,
        directory: &Path,
    ) -> Result<(), RoutingError> {
        self.static_mounts
            .push(StaticMount::new(prefix, directory)?);
        Ok(())
    }

    pub(crate) fn mount_public_disk(
        &mut self,
        prefix: &str,
        directory: &Path,
        permissions: crate::filesystem::LocalPermissions,
    ) -> Result<(), RoutingError> {
        self.static_mounts
            .push(StaticMount::public_disk(prefix, directory, permissions)?);
        Ok(())
    }

    pub(crate) fn resolve_static_directories(&mut self, base: &Path) {
        for mount in &mut self.static_mounts {
            mount.resolve_directory(base);
        }
    }

    pub(crate) fn parameter_bindings(&self) -> &HashMap<String, Resolver> {
        &self.bindings
    }

    pub fn bind<T, F>(&mut self, name: impl Into<String>, resolve: F) -> &mut Self
    where
        T: Send + Sync + 'static,
        F: for<'a> Fn(BindingContext<'a>) -> HttpFuture<'a, Result<Option<T>, HttpError>>
            + Send
            + Sync
            + 'static,
    {
        self.bindings
            .insert(name.into(), binding::resolver(resolve));
        self
    }

    pub fn model<T: UrlRoutable>(&mut self, name: impl Into<String>) -> &mut Self {
        self.bindings.insert(name.into(), binding::model::<T>());
        self
    }

    pub fn pattern(&mut self, name: &str, expression: &str) -> Result<&mut Self, RoutingError> {
        self.patterns
            .insert(name.to_owned(), constraint(name, expression)?);
        Ok(self)
    }

    pub(crate) fn configure_middleware(
        &mut self,
        registry: &MiddlewareRegistry,
        locale: &crate::http::middleware::SetLocale,
    ) -> Result<(), RoutingError> {
        self.locale_middleware = vec![Arc::new(locale.clone())];
        let registry = self.middleware_registry(registry);
        let groups = registry.resolve_groups()?;
        let active_routes: HashSet<_> = self.by_method.values().flatten().copied().collect();
        self.has_streaming_routes = Some(
            active_routes
                .iter()
                .any(|&index| self.routes[index].streaming_body_limit.is_some()),
        );
        for index in active_routes {
            let route = &mut self.routes[index];
            let mut stack = registry.resolve_stack(
                route.middleware_entries(),
                &route.excluded_middleware,
                &route.excluded_middleware_types,
                &groups,
            )?;
            Self::insert_route_locale(&mut stack, locale);
            route.resolved_timeout = Timeout::closest(&stack);
            route.resolved_body_limits = BodyLimits::closest(&stack);
            route.resolved_middleware = Some(stack);
        }
        Ok(())
    }

    fn insert_route_locale(
        stack: &mut MiddlewareStack,
        locale: &crate::http::middleware::SetLocale,
    ) {
        use std::any::TypeId;

        use crate::cookie::middleware::{AddQueuedCookiesToResponse, EncryptCookies};

        // Web 先完成 Cookie 解密和队列装配，再根据请求选择语言。
        let position = stack
            .iter()
            .rposition(|middleware| {
                let kind = middleware.middleware_type_id();
                #[cfg(feature = "sanctum")]
                if kind == TypeId::of::<crate::sanctum::EnsureFrontendRequestsAreStateful>() {
                    return true;
                }
                kind == TypeId::of::<AddQueuedCookiesToResponse>()
                    || kind == TypeId::of::<EncryptCookies>()
            })
            .map_or(0, |index| index + 1);
        stack.insert(position, Arc::new(locale.clone()));
    }

    pub(crate) fn storage_route(
        &mut self,
        uri: &str,
        name: &str,
        upload: bool,
        mounted: bool,
        handler: impl Handler + 'static,
    ) -> Result<(), RoutingError> {
        let methods: &[Method] = if upload {
            &[Method::PUT]
        } else {
            &[Method::GET, Method::HEAD]
        };
        let route = self.add_route(methods, uri, Arc::new(handler))?;
        route.r#where("path", ".+")?.name(name);
        route.public_files_first = !mounted && !upload;
        route.storage_mount = mounted;
        route.storage_upload = upload;
        Ok(())
    }

    async fn static_response(
        &self,
        path: &str,
        method: &Method,
        headers: &crate::http::HeaderMap,
        trailing_slash: bool,
    ) -> Option<Response> {
        if !matches!(*method, Method::GET | Method::HEAD) || trailing_slash {
            return None;
        }
        for mount in &self.static_mounts {
            if let Some(response) = mount.serve(path, method, headers).await {
                return Some(response);
            }
        }
        None
    }

    fn matched(&self, method: &Method, host: &str, path: &RequestPath<'_>) -> Option<&Route> {
        let routes = self.by_method.get(method)?;
        let mut fallback = None;
        let mut selected: Option<&Route> = None;
        let mut segments = None;
        // 同一个域名组先比较路径。多个域名均命中时保留先匹配的域名组。
        let mut takes_precedence = |route: &Route, previous: Option<&Route>| {
            previous.is_none_or(|previous| {
                let priority = |route: &Route| {
                    (
                        route.storage_mount,
                        route.domain.is_none(),
                        method == Method::HEAD && route.implicit_head,
                    )
                };
                if !route.is_fallback && priority(route) != priority(previous) {
                    return priority(route) < priority(previous);
                }
                if route.domain == previous.domain {
                    if route.is_fallback {
                        route.is_more_specific_than(previous)
                    } else {
                        let shape = route.shape_at(path, &mut segments);
                        let previous_shape = previous.shape_at(path, &mut segments);
                        if shape.uri == previous_shape.uri {
                            route.is_more_specific_than(previous)
                        } else {
                            shape.is_more_specific_than(previous_shape)
                        }
                    }
                } else {
                    previous.domain.is_none()
                }
            })
        };
        let mut select = |index: usize| {
            let route = &self.routes[index];
            if route.is_fallback {
                if takes_precedence(route, fallback) && route.matches(host, path) {
                    fallback = Some(route);
                }
                return false;
            }
            if !takes_precedence(route, selected) || !route.matches(host, path) {
                return false;
            }
            selected = Some(route);
            route.is_literal()
                && (!self.has_domains || route.domain.is_some())
                && !(method == Method::HEAD && route.implicit_head)
        };
        if let Some(cache) = &self.route_cache {
            cache
                .candidates(method, path.matching())
                .map(|position| routes[position])
                .any(&mut select);
        } else {
            routes.iter().copied().any(&mut select);
        }
        selected.or(fallback)
    }

    fn resolve(
        &self,
        requested: &Method,
        host: &str,
        path: &RequestPath<'_>,
        decoded: bool,
    ) -> RouteResolution<'_> {
        let mut domains = HashMap::<Option<&str>, HostMatches<'_>>::new();
        let mut mount: Option<(&Route, bool)> = None;
        let mut segments = None;
        let methods = self
            .by_method
            .get_key_value(requested)
            .into_iter()
            .chain(self.by_method.iter().filter(|(verb, _)| *verb != requested));
        for (verb, indices) in methods {
            let mut select = |index: usize| {
                let route = &self.routes[index];
                if (!decoded && route.has_path_constraints()) || !route.matches(host, path) {
                    return false;
                }
                // 先让应用路由决定命中或 405，再从挂载中选择最长前缀。
                if route.storage_mount {
                    if mount.is_none_or(|(previous, _)| route.uri.len() > previous.uri.len()) {
                        mount = Some((route, verb == requested));
                    }
                    return false;
                }
                if !self.has_domains
                    && verb == requested
                    && route.is_literal()
                    && !route.is_fallback
                    && !(verb == Method::HEAD && route.implicit_head)
                {
                    return true;
                }
                domains
                    .entry(route.domain.as_deref())
                    .or_default()
                    .consider(verb, index, route, path, &mut segments, verb == requested);
                false
            };
            let found = match &self.route_cache {
                Some(cache) => cache
                    .candidates(verb, path.matching())
                    .map(|position| indices[position])
                    .find(|&index| select(index)),
                None => indices.iter().copied().find(|&index| select(index)),
            };
            if let Some(index) = found {
                return RouteResolution::Matched(&self.routes[index]);
            }
            // 非请求方法只在没有普通路由命中时用于生成 Allow。
            if verb == requested
                && let Some((_, _, route)) = domains
                    .values()
                    .flat_map(|matches| &matches.routes)
                    .min_by_key(|(_, index, route)| {
                        (
                            route.domain.is_none(),
                            verb == Method::HEAD && route.implicit_head,
                            *index,
                        )
                    })
            {
                return RouteResolution::Matched(route);
            }
        }

        let routes = domains.values().flat_map(|matches| &matches.routes);
        let mut allowed = Vec::new();
        let refused = routes.clone().copied().min_by_key(|(_, index, route)| {
            let api_file = route.file_group == Some(super::Group::Api);
            (
                route.domain.is_none(),
                !api_file && !route.is_api(),
                !api_file,
                *index,
            )
        });
        for &(verb, _, _) in routes {
            if !allowed.contains(verb) {
                allowed.push(verb.clone());
            }
        }
        if let Some((_, _, route)) = refused {
            fn method_order(method: &Method) -> usize {
                VERBS
                    .iter()
                    .position(|verb| *verb == method.as_str())
                    .unwrap_or(usize::MAX)
            }
            allowed.sort_unstable_by(|left, right| {
                method_order(left)
                    .cmp(&method_order(right))
                    .then_with(|| left.as_str().cmp(right.as_str()))
            });
            return RouteResolution::MethodNotAllowed { allowed, route };
        }

        if let Some((route, supported)) = mount {
            return if supported {
                RouteResolution::Matched(route)
            } else {
                RouteResolution::MethodNotAllowed {
                    allowed: vec![Method::GET, Method::HEAD, Method::PUT],
                    route,
                }
            };
        }

        domains
            .values()
            .filter_map(|matches| matches.fallback)
            .min_by_key(|(index, route, _)| (route.domain.is_none(), *index))
            .map_or(RouteResolution::Missing(None), |(_, route, requested)| {
                if requested {
                    RouteResolution::Matched(route)
                } else {
                    RouteResolution::Missing(Some(route))
                }
            })
    }

    pub async fn dispatch(&self, request: &mut Request) -> Result<Response, HttpError> {
        self.prepare_streaming_body(request);
        request.clear_route_body_limits();
        request.set_route_parameters(None);
        request.route_terminators.clear();
        request.extensions_mut().remove::<super::RouteMetadata>();
        request.matched_route = false;
        request.api_route = false;
        request.route_name = None;
        request
            .extensions_mut()
            .remove::<super::middleware::MatchedRouteDomain>();
        request.session_block = None;
        if request
            .extensions_mut()
            .remove::<MethodOverrideApplied>()
            .is_none()
        {
            request.apply_method_override().await?;
        }
        let raw = request.effective_uri().path();
        let (path, path_error) = match RequestPath::new(raw) {
            Ok(path) => (path, None),
            Err(error) => (RequestPath::for_method_lookup(raw), Some(error)),
        };
        let authority = (self.has_domains && request.effective_uri().host().is_none())
            .then(|| request.headers().get(::http::header::HOST))
            .flatten()
            .and_then(|header| header.to_str().ok())
            .and_then(|host| host.parse::<::http::uri::Authority>().ok());
        let host = request
            .effective_uri()
            .host()
            .or_else(|| authority.as_ref().map(::http::uri::Authority::host))
            .unwrap_or_default();
        let resolution = self.resolve(request.method(), host, &path, path_error.is_none());
        let mismatch = match (resolution, path_error) {
            (RouteResolution::MethodNotAllowed { allowed, route }, error) => {
                let current = Self::route_error_metadata(route, host, &path, error.is_none());
                request.api_route = route.is_api();
                request.extensions_mut().insert(current);
                Some(allowed)
            }
            (_, Some(error)) => return Err(error),
            (RouteResolution::Matched(route), None) => {
                if (route.is_fallback || route.public_files_first)
                    && (route.is_fallback
                        || request.effective_uri().query().is_none_or(|query| {
                            !query.split('&').any(|part| part.starts_with("signature="))
                        }))
                    && let Some(response) = self
                        .static_response(
                            path.decoded(),
                            request.method(),
                            request.headers(),
                            request.effective_uri().path().ends_with('/'),
                        )
                        .await
                {
                    return Ok(self.localize_response(request, response).await);
                }
                if route.is_fallback
                    && let Some(assets) = &self.package_assets
                    && let Some(response) = assets.respond(request).await
                {
                    return Ok(self.localize_response(request, response).await);
                }
                let parameters = route.parameters(host, &path);
                return self.run_route(request, route, parameters).await;
            }
            (RouteResolution::Missing(fallback), None) => {
                if let Some(route) = fallback {
                    let current = Self::route_error_metadata(route, host, &path, true);
                    request.api_route = route.is_api();
                    request.extensions_mut().insert(current);
                }
                None
            }
        };
        let mismatch = mismatch.as_deref();

        if self.locale_middleware.is_empty() {
            return self.dispatch_unmatched(request, mismatch).await;
        }
        Ok(BorrowedNext::new(
            &self.locale_middleware,
            &UnmatchedDispatcher(self, mismatch),
        )
        .run(request)
        .await)
    }

    pub(crate) fn prepare_streaming_body(&self, request: &mut Request) {
        request.streaming_body_limit = self.streaming_limit(request);
    }

    fn streaming_limit(&self, request: &Request) -> Option<usize> {
        if !self.has_streaming_routes.unwrap_or_else(|| {
            self.routes
                .iter()
                .any(|route| route.streaming_body_limit.is_some())
        }) {
            return None;
        }
        let path = RequestPath::new(request.effective_uri().path()).ok()?;
        let authority = (self.has_domains && request.effective_uri().host().is_none())
            .then(|| request.headers().get(::http::header::HOST))
            .flatten()
            .and_then(|header| header.to_str().ok())
            .and_then(|host| host.parse::<::http::uri::Authority>().ok());
        let host = request
            .effective_uri()
            .host()
            .or_else(|| authority.as_ref().map(::http::uri::Authority::host))
            .unwrap_or_default();
        let RouteResolution::Matched(route) = self.resolve(request.method(), host, &path, true)
        else {
            return None;
        };
        route.streaming_body_limit
    }

    /// 使用当前请求重新绑定命名路由，并运行目标路由的中间件与处理器。
    pub async fn respond_with_route(
        &self,
        name: &str,
        request: &mut Request,
    ) -> Result<Response, HttpError> {
        let active: HashSet<_> = self.by_method.values().flatten().copied().collect();
        let route = [true, false]
            .into_iter()
            .find_map(|domain| {
                self.routes.iter().enumerate().find_map(|(index, route)| {
                    (route.domain.is_some() == domain
                        && active.contains(&index)
                        && route.get_name() == Some(name))
                    .then_some(route)
                })
            })
            .ok_or_else(|| HttpError::Internal {
                source: std::io::Error::other(format!("命名路由 {name:?} 不存在")).into(),
            })?;
        let path = RequestPath::new(request.effective_uri().path())?;
        let host = request
            .effective_uri()
            .host()
            .map(str::to_owned)
            .or_else(|| {
                request
                    .headers()
                    .get(::http::header::HOST)
                    .and_then(|header| header.to_str().ok())
                    .and_then(|host| host.parse::<::http::uri::Authority>().ok())
                    .map(|authority| authority.host().to_owned())
            })
            .unwrap_or_default();
        let parameters = route.parameters(&host, &path);
        self.run_route(request, route, parameters).await
    }

    // 在全局中间件和 RequestReceived 之前识别保护路由；覆盖方法覆写及 405。
    pub(crate) fn protect_sensitive_request(&self, request: &Request) {
        let Ok(path) = RequestPath::new(request.effective_uri().path()) else {
            return;
        };
        let authority = request
            .headers()
            .get(::http::header::HOST)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<::http::uri::Authority>().ok());
        let host = request
            .effective_uri()
            .host()
            .or_else(|| authority.as_ref().map(::http::uri::Authority::host))
            .unwrap_or_default();
        for verb in VERBS {
            if let Ok(method) = Method::from_bytes(verb.as_bytes())
                && let Some(route) = self.matched(&method, host, &path)
                && route.resolved_middleware.as_ref().is_some_and(|stack| stack.iter().any(|item| item.middleware_type_id() == std::any::TypeId::of::<crate::http::middleware::ProtectSensitiveData>()))
            {
                crate::http::middleware::ProtectSensitiveData::mark(request, &route.uri);
                return;
            }
        }
    }

    async fn run_route(
        &self,
        request: &mut Request,
        route: &Route,
        captures: RouteCaptures,
    ) -> Result<Response, HttpError> {
        // 命名分发会替换当前路由；不保留原路由参数、模型、域名和终结器。
        crate::http::request_context::set_route_head(route.head.clone());
        request.clear_route_resolver();
        request.route_terminators.clear();
        request
            .extensions_mut()
            .remove::<super::middleware::MatchedRouteDomain>();
        request.extensions_mut().insert(super::RouteMetadata {
            methods: route.methods.clone(),
            uri: route.uri.clone(),
            domain: route.domain.clone(),
            action: route
                .controller_action
                .clone()
                .unwrap_or_else(|| route.action.to_string()),
            middleware: Vec::new(),
        });
        request.matched_route = true;
        request.api_route = route.is_api();
        request.route_name = (!route.name.is_empty()).then(|| route.name.clone());
        crate::foundation::http::RequestSpan::record_route(request, &route.uri);
        if let Some(domain) = &route.domain {
            request
                .extensions_mut()
                .insert(super::middleware::MatchedRouteDomain(domain.clone()));
        }
        request.session_block = route.session_block;
        let plan = route.binding_plan(&self.bindings, &captures.bindings);
        request.set_route_parameters(Some(captures.bindings));
        let parameters = request
            .extension::<super::params::MatchedParameters>()
            .expect("匹配路由已写入参数")
            .clone();
        if !parameters.0.is_empty() {
            let lookup = route.model_lookup(parameters.clone());
            request.extensions_mut().insert(lookup);
        }
        let parameters = if let Some(ordered) = captures.ordered {
            request.extensions_mut().insert(ordered.clone());
            ordered
        } else {
            parameters
        };
        request
            .extensions_mut()
            .insert(super::CurrentRoute::new(route, parameters.0));
        if let Some(handler) = route.handler_id {
            request.extensions_mut().insert(handler);
        }
        request.binding_plan = plan;
        let resolved;
        let (middleware, route_timeout, body_limits) =
            if let Some(stack) = &route.resolved_middleware {
                (stack, route.resolved_timeout, route.resolved_body_limits)
            } else {
                resolved = MiddlewareRegistry::default()
                    .resolve_stack(
                        route.middleware_entries(),
                        &route.excluded_middleware,
                        &route.excluded_middleware_types,
                        &HashMap::new(),
                    )
                    .map_err(|source| HttpError::Internal {
                        source: Box::new(source),
                    })?;
                let timeout = Timeout::closest(&resolved);
                (&resolved, timeout, BodyLimits::closest(&resolved))
            };
        if middleware.iter().any(|item| {
            item.middleware_type_id()
                == std::any::TypeId::of::<crate::http::middleware::ProtectSensitiveData>()
        }) {
            crate::http::middleware::ProtectSensitiveData::mark(request, &route.uri);
        }
        if let Some(metadata) = request.extensions_mut().get_mut::<super::RouteMetadata>() {
            metadata.middleware = middleware
                .iter()
                .map(|item| item.middleware_type_name().to_owned())
                .collect();
        }
        request.apply_route_body_limits(
            body_limits,
            route.streaming_body_limit,
            route.storage_upload,
        )?;
        if let Some(container) = crate::support::facades::current_container() {
            let events = container.make::<crate::events::Dispatcher>()?;
            if events.observes(RouteMatched::NAME) {
                let mut parts = request.parts().clone();
                parts.uri = request.effective_uri().clone();
                let route = parts
                    .extensions
                    .get::<super::RouteMetadata>()
                    .expect("已匹配路由包含元数据")
                    .clone();
                events
                    .dispatch(
                        Arc::new(RouteMatched {
                            route,
                            request: parts,
                            route_name: request.route_name.clone(),
                            parameters: request.route_parameters().to_vec(),
                        }),
                        &mut crate::events::EventContext::new(),
                    )
                    .await
                    .map_err(|error| HttpError::Internal {
                        source: Box::new(error),
                    })?;
            }
        }
        request.route_terminators.extend(
            middleware
                .iter()
                .filter(|middleware| middleware.terminable().is_some())
                .cloned(),
        );
        let timeout = route_timeout
            .or_else(|| request.extension::<Timeout>().copied())
            .unwrap_or(Timeout::DEFAULT);
        let dispatcher = RouteDispatcher(route.handler.as_ref(), timeout);
        Ok(BorrowedNext::new(middleware, &dispatcher)
            .run(request)
            .await)
    }

    async fn localize_response(&self, request: &mut Request, response: Response) -> Response {
        // Handler 通过共享引用调用，响应体则必须按所有权移交；这个容器只属于当前请求。
        let handler = StaticResponseDispatcher(std::sync::Mutex::new(Some(response)));
        BorrowedNext::new(&self.locale_middleware, &handler)
            .run(request)
            .await
    }

    async fn dispatch_unmatched(
        &self,
        request: &mut Request,
        mismatch: Option<&[Method]>,
    ) -> Result<Response, HttpError> {
        if let Some(allowed) = mismatch {
            if request.method() == Method::OPTIONS {
                return Ok(Response::empty(StatusCode::OK).with_allow(allowed, ", "));
            }
            return Err(HttpError::MethodNotAllowed {
                allowed: allowed.to_vec(),
            });
        }
        let path = RequestPath::new(request.effective_uri().path())?;
        if let Some(response) = self
            .static_response(
                path.decoded(),
                request.method(),
                request.headers(),
                request.effective_uri().path().ends_with('/'),
            )
            .await
        {
            return Ok(response);
        }
        if let Some(assets) = &self.package_assets
            && let Some(response) = assets.respond(request).await
        {
            return Ok(response);
        }
        Err(HttpError::NotFound)
    }

    fn route_error_metadata(
        route: &Route,
        host: &str,
        path: &RequestPath<'_>,
        decoded: bool,
    ) -> super::CurrentRoute {
        let parameters = if decoded {
            let captures = route.parameters(host, path);
            captures
                .ordered
                .map_or_else(|| captures.bindings.into(), |parameters| parameters.0)
        } else {
            Arc::default()
        };
        super::CurrentRoute::new(route, parameters)
    }
}

struct StaticResponseDispatcher(std::sync::Mutex<Option<Response>>);
impl Handler for StaticResponseDispatcher {
    fn handle<'a>(&'a self, _: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(std::future::ready(Ok(self
            .0
            .lock()
            .expect("响应锁不可用")
            .take()
            .expect("响应只发送一次"))))
    }
}

// 未匹配路由的错误页及公开静态资源仍执行默认语言处理，不启用 Web Cookie 管线。
struct UnmatchedDispatcher<'a>(&'a Router, Option<&'a [Method]>);
impl Handler for UnmatchedDispatcher<'_> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(self.0.dispatch_unmatched(request, self.1))
    }
}

impl Handler for Router {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(self.dispatch(request))
    }
}

impl Registrar for Router {
    #[track_caller]
    fn add_route(
        &mut self,
        methods: &[Method],
        uri: &str,
        handler: Arc<dyn Handler>,
    ) -> Result<&mut Route, RoutingError> {
        if methods.is_empty() {
            return Err(RoutingError::MissingMethods);
        }
        let route = self.prepare_route(uri, handler)?;
        Ok(self.insert_route(methods, route))
    }
}

impl Router {
    #[track_caller]
    pub(super) fn prepare_route(
        &self,
        uri: &str,
        handler: Arc<dyn Handler>,
    ) -> Result<Route, RoutingError> {
        let mut uri = self
            .groups
            .iter()
            .map(|group| group.prefix.as_str())
            .chain(std::iter::once(uri))
            .map(|part| part.trim_matches('/'))
            .filter(|part| !part.is_empty())
            .fold(String::new(), |mut uri, part| {
                uri.push('/');
                uri.push_str(part);
                uri
            });
        if uri.is_empty() {
            uri.push('/');
        }
        let middleware = self
            .groups
            .iter()
            .flat_map(|group| group.middleware.iter().cloned())
            .collect();
        let domain = self
            .groups
            .iter()
            .rev()
            .find_map(|group| group.domain.clone());
        let mut constraints = self.patterns.clone();
        for group in &self.groups {
            constraints.extend(group.constraints.clone());
        }
        let mut route = Route::new(uri, domain, handler, middleware, constraints)?;
        route.file_group = self.route_file_group();
        for head in self.groups.iter().filter_map(|group| group.head.clone()) {
            route.with_head(head);
        }
        match self
            .groups
            .iter()
            .rev()
            .find_map(|group| group.scoped_bindings)
        {
            Some(true) => {
                route.scope_bindings();
            }
            Some(false) => {
                route.without_scoped_bindings();
            }
            None => {}
        }
        route.name = self
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        route.excluded_middleware.extend(
            self.groups
                .iter()
                .flat_map(|group| group.excluded_middleware.iter().cloned()),
        );
        route.excluded_middleware_types.extend(
            self.groups
                .iter()
                .flat_map(|group| group.excluded_middleware_types.iter().copied()),
        );
        Ok(route)
    }

    pub(crate) fn next_route_index(&self) -> usize {
        self.routes.len()
    }

    pub(crate) fn registered_route_mut(&mut self, index: usize) -> &mut Route {
        self.route_cache = None;
        &mut self.routes[index]
    }

    pub(crate) fn push_group(&mut self, group: RouteGroup) {
        self.groups.push(group);
    }

    pub(crate) fn pop_group(&mut self) {
        self.groups.pop();
    }

    pub(super) fn insert_route(&mut self, methods: &[Method], mut route: Route) -> &mut Route {
        let head = (methods.contains(&Method::GET) && !methods.contains(&Method::HEAD))
            .then_some(Method::HEAD);
        route.implicit_head = head.is_some();
        let all_methods = methods.iter().chain(head.iter());
        // 元数据保留原始方法顺序和重复项；补充的 HEAD 仍在最后。
        let mut metadata = Vec::with_capacity(methods.len() + usize::from(head.is_some()));
        metadata.extend(all_methods.clone().map(|method| method.as_str().to_owned()));
        route.methods = metadata;
        self.route_cache = None;
        self.has_domains |= route.domain.is_some();
        let index = self.routes.len();
        // 常用短方法列表直接借用输入；长列表保留哈希去重，避免平方级扫描。
        let mut seen = (methods.len() > VERBS.len())
            .then(|| HashSet::with_capacity(methods.len() + usize::from(head.is_some())));
        for (position, method) in all_methods.enumerate() {
            let duplicate = match &mut seen {
                Some(seen) => !seen.insert(method),
                None => methods[..position].contains(method),
            };
            if duplicate {
                continue;
            }
            let routes = self.by_method.entry(method.clone()).or_default();
            if let Some(slot) = routes.iter_mut().find(|&&mut entry| {
                let previous = &self.routes[entry];
                previous.registration_uri() == route.registration_uri()
                    && previous.domain == route.domain
            }) {
                if *method != Method::HEAD
                    || !route.implicit_head
                    || self.routes[*slot].implicit_head
                {
                    *slot = index;
                }
            } else {
                routes.push(index);
            }
        }
        self.routes.push(route);
        &mut self.routes[index]
    }
}
