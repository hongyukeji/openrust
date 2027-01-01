use std::{any::TypeId, collections::HashSet, sync::Arc};

use crate::{
    config::{ConfigError, Value},
    contracts::{config::Repository, http::Middleware as HttpMiddleware},
    cookie::middleware::{AddQueuedCookiesToResponse, EncryptCookies},
    foundation::http::middleware::{ConvertEmptyStringsToNull, PreventRequestForgery, TrimStrings},
    http::{
        Request,
        middleware::{CorsSkipCallback, SetLocale},
    },
    routing::{
        IntoMiddleware, MiddlewareEntry,
        middleware::{MiddlewareRegistry, SubstituteBindings},
    },
    session::StartSession,
    view::middleware::ShareErrorsFromSession,
};

/// 调整默认路由中间件组，按配置顺序应用更改。
#[derive(Clone, Default)]
pub struct MiddlewareGroup {
    defaults: Vec<MiddlewareEntry>,
    edits: Vec<MiddlewareEdit>,
    members: Vec<MiddlewareMember>,
    registry: MiddlewareRegistry,
}

#[derive(Clone)]
enum MiddlewareEdit {
    Append(MiddlewareEntry),
    Prepend(MiddlewareEntry),
    Remove(TypeId),
    Replace(Vec<MiddlewareEntry>),
}

#[derive(Clone)]
enum MiddlewareMember {
    Instance(Arc<dyn HttpMiddleware>),
    #[cfg(feature = "sanctum")]
    StatefulApi,
}

impl MiddlewareMember {
    fn type_id(&self) -> TypeId {
        match self {
            Self::Instance(instance) => instance.middleware_type_id(),
            #[cfg(feature = "sanctum")]
            Self::StatefulApi => TypeId::of::<crate::sanctum::EnsureFrontendRequestsAreStateful>(),
        }
    }

    fn matches(&self, id: TypeId) -> bool {
        match self {
            Self::Instance(instance) => instance.matches_middleware_type(id),
            #[cfg(feature = "sanctum")]
            Self::StatefulApi => self.type_id() == id,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Instance(instance) => instance.middleware_type_name(),
            #[cfg(feature = "sanctum")]
            Self::StatefulApi => {
                std::any::type_name::<crate::sanctum::EnsureFrontendRequestsAreStateful>()
            }
        }
    }
}

fn replace_matching<T>(
    entries: &mut Vec<T>,
    replacement: Vec<T>,
    type_id: impl Fn(&T) -> Option<TypeId>,
) {
    let replacement_ids: Vec<_> = replacement.iter().filter_map(&type_id).collect();
    let matches = |item: &T| type_id(item).is_some_and(|id| replacement_ids.contains(&id));
    if let Some(index) = entries.iter().position(matches) {
        entries.retain(|item| !matches(item));
        entries.splice(index..index, replacement);
    }
}

impl MiddlewareGroup {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn from_entry(entry: MiddlewareEntry) -> Self {
        let mut group = Self::new();
        group.record(MiddlewareEdit::Append(entry));
        group
    }

    pub fn with(mut self, middleware: impl IntoMiddleware) -> Self {
        self.append(middleware);
        self
    }

    pub fn append(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        for entry in middleware.into_group().into_route_entries() {
            self.record(MiddlewareEdit::Append(entry));
        }
        self
    }

    pub fn prepend(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        for entry in middleware
            .into_group()
            .into_route_entries()
            .into_iter()
            .rev()
        {
            self.record(MiddlewareEdit::Prepend(entry));
        }
        self
    }

    pub fn remove<M: 'static>(&mut self) -> &mut Self {
        self.record(MiddlewareEdit::Remove(TypeId::of::<M>()));
        self
    }

    pub fn replace(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        self.record(MiddlewareEdit::Replace(
            middleware.into_group().into_route_entries(),
        ));
        self
    }

    pub fn contains<M: 'static>(&self) -> bool {
        self.members
            .iter()
            .any(|member| member.matches(TypeId::of::<M>()))
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.members.iter().map(MiddlewareMember::name)
    }

    /// 在匹配路由之前运行整组中间件，包括未命中的请求。
    pub fn apply_to_router(&self, router: axum::Router) -> axum::Router {
        self.ensure_ready();
        // 编辑时允许前向引用，装配时必须展开所有引用，不能依赖仅供查看的成员列表。
        let entries = self.apply_edits(&self.registry, self.defaults.clone());
        let stack = self
            .registry
            .expand_selected(&entries)
            .unwrap_or_else(|error| panic!("无法装配独立路由中间件：{error}"));
        crate::http::apply_group(router, stack)
    }

    fn ensure_ready(&self) {
        #[cfg(feature = "sanctum")]
        assert!(
            !self
                .members
                .iter()
                .any(|item| matches!(item, MiddlewareMember::StatefulApi)),
            "有状态 API 中间件必须由应用启动流程初始化"
        );
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    fn record(&mut self, edit: MiddlewareEdit) {
        Self::inspect(&mut self.members, &self.registry, &edit);
        self.edits.push(edit);
    }

    fn prepare(
        &mut self,
        registry: &MiddlewareRegistry,
        defaults: Vec<MiddlewareEntry>,
        mut members: Vec<MiddlewareMember>,
    ) {
        members.extend(defaults.iter().filter_map(|entry| {
            registry
                .entry_middleware(entry)
                .map(MiddlewareMember::Instance)
        }));
        self.defaults = defaults;
        for edit in &self.edits {
            Self::inspect(&mut members, registry, edit);
        }
        self.members = members;
        self.registry = registry.clone();
    }

    fn inspect(
        members: &mut Vec<MiddlewareMember>,
        registry: &MiddlewareRegistry,
        edit: &MiddlewareEdit,
    ) {
        let member = |entry| {
            registry
                .entry_middleware(entry)
                .map(MiddlewareMember::Instance)
        };
        match edit {
            MiddlewareEdit::Append(entry) => members.extend(member(entry)),
            MiddlewareEdit::Prepend(entry) => members.splice(0..0, member(entry)).for_each(drop),
            MiddlewareEdit::Remove(id) => members.retain(|member| !member.matches(*id)),
            MiddlewareEdit::Replace(entries) => {
                replace_matching(
                    members,
                    entries.iter().filter_map(member).collect(),
                    |member| Some(member.type_id()),
                );
            }
        }
    }

    fn apply(&self, registry: &mut MiddlewareRegistry, name: &str) {
        let entries = registry.groups.get(name).cloned().unwrap_or_default();
        let entries = self.apply_edits(registry, entries);
        registry.groups.insert(name.to_owned(), entries);
    }

    pub(crate) fn into_route_entries(mut self) -> Vec<MiddlewareEntry> {
        self.ensure_ready();
        let defaults = std::mem::take(&mut self.defaults);
        self.apply_edits(&self.registry, defaults)
    }

    fn apply_edits(
        &self,
        registry: &MiddlewareRegistry,
        mut entries: Vec<MiddlewareEntry>,
    ) -> Vec<MiddlewareEntry> {
        for edit in &self.edits {
            match edit {
                MiddlewareEdit::Append(entry) => entries.push(entry.clone()),
                MiddlewareEdit::Prepend(entry) => entries.insert(0, entry.clone()),
                MiddlewareEdit::Remove(id) => {
                    entries.retain(|entry| {
                        !registry
                            .entry_middleware(entry)
                            .is_some_and(|item| item.matches_middleware_type(*id))
                    });
                }
                MiddlewareEdit::Replace(replacement) => {
                    replace_matching(&mut entries, replacement.clone(), |entry| {
                        registry
                            .entry_middleware(entry)
                            .map(|item| item.middleware_type_id())
                    });
                }
            }
        }
        entries
    }
}

/// Configures global and route middleware during application assembly.
#[derive(Clone)]
pub struct Middleware {
    global: MiddlewareGroup,
    global_placements: Vec<GlobalMiddlewarePlacement>,
    pub(crate) maintenance_exceptions: Vec<String>,
    pub(crate) registry: MiddlewareRegistry,
    pub(crate) method_override: crate::http::MethodOverride,
    pub(crate) trusted_proxies: Option<crate::http::ProxyPolicy>,
    pub(crate) trusted_hosts: Option<crate::http::TrustedHosts>,
    pub(crate) cors_skip_callbacks: Vec<CorsSkipCallback>,
    pub(crate) trim_strings: TrimStrings,
    pub(crate) empty_strings_to_null: ConvertEmptyStringsToNull,
    pub(crate) set_locale: SetLocale,
    prepend_priority: Vec<(Vec<TypeId>, TypeId)>,
    append_priority: Vec<(Vec<TypeId>, TypeId)>,
    default_web: bool,
    default_api: bool,
    web_group: MiddlewareGroup,
    api_group: MiddlewareGroup,
    api_limiter: Option<String>,
    #[cfg(feature = "sanctum")]
    stateful_api: bool,
    cookie_exceptions: Arc<HashSet<String>>,
    csrf: PreventRequestForgery,
}

#[derive(Clone)]
struct GlobalMiddlewarePlacement {
    anchor: TypeId,
    before: Vec<MiddlewareEntry>,
    replacement: Option<Vec<MiddlewareEntry>>,
    after: Vec<MiddlewareEntry>,
}

impl std::fmt::Debug for Middleware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Middleware")
            .field("default_web", &self.default_web)
            .field("default_api", &self.default_api)
            .finish_non_exhaustive()
    }
}

impl Default for Middleware {
    fn default() -> Self {
        let mut middleware = Self {
            global: MiddlewareGroup::new(),
            global_placements: Vec::new(),
            maintenance_exceptions: Vec::new(),
            registry: MiddlewareRegistry::default(),
            trusted_proxies: None,
            method_override: crate::http::MethodOverride::default(),
            trusted_hosts: None,
            cors_skip_callbacks: Vec::new(),
            trim_strings: TrimStrings::default(),
            empty_strings_to_null: ConvertEmptyStringsToNull::default(),
            set_locale: SetLocale::default(),
            prepend_priority: Vec::new(),
            append_priority: Vec::new(),
            default_web: true,
            default_api: true,
            web_group: MiddlewareGroup::default(),
            api_group: MiddlewareGroup::default(),
            api_limiter: None,
            #[cfg(feature = "sanctum")]
            stateful_api: false,
            cookie_exceptions: Arc::default(),
            csrf: PreventRequestForgery::default(),
        };
        let bindings = Arc::new(SubstituteBindings);
        middleware.registry.groups.insert(
            "web".into(),
            vec![MiddlewareEntry::Instance(bindings.clone())],
        );
        middleware
            .registry
            .groups
            .insert("api".into(), vec![MiddlewareEntry::Instance(bindings)]);
        middleware.registry.priority.extend([
            TypeId::of::<crate::foundation::http::middleware::HandlePrecognitiveRequests>(),
            TypeId::of::<EncryptCookies>(),
            TypeId::of::<AddQueuedCookiesToResponse>(),
            TypeId::of::<StartSession>(),
            TypeId::of::<ShareErrorsFromSession>(),
            TypeId::of::<crate::auth::middleware::Authenticate>(),
            TypeId::of::<crate::auth::middleware::AuthenticateWithBasicAuth>(),
            TypeId::of::<crate::routing::middleware::ThrottleRequests>(),
            TypeId::of::<crate::routing::middleware::ThrottleRequestsWithRedis>(),
            TypeId::of::<crate::auth::middleware::AuthenticateSession>(),
            TypeId::of::<SubstituteBindings>(),
            TypeId::of::<crate::auth::middleware::Authorize>(),
        ]);
        middleware.alias(
            "sensitive",
            Arc::new(crate::http::middleware::ProtectSensitiveData),
        );
        middleware.alias(
            "auth",
            Arc::new(crate::auth::middleware::Authenticate::default()),
        );
        middleware.alias(
            "precognitive",
            Arc::new(crate::foundation::http::middleware::HandlePrecognitiveRequests),
        );
        middleware.alias(
            "auth.basic",
            Arc::new(crate::auth::middleware::AuthenticateWithBasicAuth::default()),
        );
        middleware.alias(
            "auth.session",
            Arc::new(crate::auth::middleware::AuthenticateSession),
        );
        middleware.alias(
            "password.confirm",
            Arc::new(crate::auth::middleware::RequirePassword::default()),
        );
        middleware.alias(
            "verified",
            Arc::new(crate::auth::middleware::EnsureEmailIsVerified::default()),
        );
        middleware.alias(
            "guest",
            Arc::new(crate::auth::middleware::RedirectIfAuthenticated::default()),
        );
        middleware
    }
}

impl Middleware {
    pub fn new() -> Self {
        Self::default()
    }

    // 构造回调可以捕获非 Send 值。只把它声明的栈操作带到扩展注册之后。
    pub(super) fn defer_stack_edits(
        &mut self,
        original: MiddlewareRegistry,
    ) -> crate::foundation::application::MiddlewareConfigurator {
        let global = std::mem::take(&mut self.global).edits;
        let web = std::mem::take(&mut self.web_group).edits;
        let api = std::mem::take(&mut self.api_group).edits;
        let placements = std::mem::take(&mut self.global_placements);
        let before = std::mem::take(&mut self.prepend_priority);
        let after = std::mem::take(&mut self.append_priority);
        let default_web = std::mem::replace(&mut self.default_web, true);
        let default_api = std::mem::replace(&mut self.default_api, true);
        let mut registry = std::mem::replace(&mut self.registry, original);
        registry.aliases.retain(|name, value| {
            self.registry
                .aliases
                .get(name)
                .is_none_or(|old| !Arc::ptr_eq(old, value))
        });
        if default_web {
            registry.groups.remove("web");
        }
        if default_api {
            registry.groups.remove("api");
        }
        let priority_changed = registry.priority != self.registry.priority;
        Box::new(move |middleware, _| {
            middleware.registry.aliases.extend(registry.aliases);
            middleware.registry.throttle_with_redis |= registry.throttle_with_redis;
            for (name, entries) in registry.groups {
                middleware.group(name, entries);
            }
            middleware.global.edits.extend(global);
            middleware.web_group.edits.extend(web);
            middleware.api_group.edits.extend(api);
            for placement in placements {
                let target = middleware.global_placement(placement.anchor);
                if placement.replacement.is_some() {
                    *target = placement;
                } else {
                    target.before.splice(..0, placement.before);
                    target.after.extend(placement.after);
                }
            }
            if priority_changed {
                middleware.priority(registry.priority);
            }
            for (targets, id) in before {
                middleware.prepend_to_priority_list(targets, id);
            }
            for (targets, id) in after {
                middleware.append_to_priority_list(targets, id);
            }
        })
    }

    /// 覆盖启动时自动发现的语言候选；空列表关闭识别，非法标签保留原设置。
    pub fn set_locale(
        &mut self,
        locales: &[&str],
    ) -> crate::localization::TranslationResult<&mut Self> {
        self.set_locale.set_locale(locales)?;
        Ok(self)
    }

    /// 配置当前应用的语言选择回调；候选与回调分别保存。
    pub fn locale_using(
        &mut self,
        callback: impl Fn(&Request) -> Result<Option<String>, crate::http::HttpError>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.set_locale.locale_using(callback);
        self
    }

    /// Skips CORS for requests matching this callback in the current application.
    pub fn skip_cors_when(
        &mut self,
        callback: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.cors_skip_callbacks.push(Arc::new(callback));
        self
    }

    /// Adds field patterns excluded from the default trimming middleware.
    pub fn trim_strings(
        &mut self,
        except: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        self.trim_strings.extend_exceptions(except);
        self
    }

    /// Skips trimming for requests which match this callback.
    pub fn skip_trim_strings_when(
        &mut self,
        callback: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.trim_strings.skip_when(callback);
        self
    }

    /// Skips empty-string conversion for requests which match this callback.
    pub fn convert_empty_strings_to_null(
        &mut self,
        except: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> &mut Self {
        self.empty_strings_to_null.skip_when(except);
        self
    }

    /// 配置本应用的请求参数覆写开关及允许的目标方法；空列表关闭所有覆写。
    pub fn method_override(&mut self, policy: crate::http::MethodOverride) -> &mut Self {
        self.method_override = policy;
        self
    }

    /// 按默认转发头策略配置代理，解析失败时保留原策略。
    pub fn try_trust_proxies(
        &mut self,
        proxies: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<&mut Self, crate::http::middleware::InvalidProxy> {
        self.trusted_proxies = Some(crate::http::ProxyPolicy::try_at(proxies)?);
        Ok(self)
    }

    pub fn trust_proxies(&mut self, at: &[&str], headers: u8) -> Result<&mut Self, ConfigError> {
        self.trusted_proxies = Some(crate::http::ProxyPolicy::new(at, headers)?);
        Ok(self)
    }

    /// 使用字面主机名和通配子域替换全局主机校验规则。
    pub fn trust_only_hosts(
        &mut self,
        hosts: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        self.replace(crate::http::middleware::TrustHosts::only(hosts))
    }

    pub fn trust_hosts(&mut self, at: &[&str], subdomains: bool) -> Result<&mut Self, ConfigError> {
        self.trusted_hosts = Some(crate::http::TrustedHosts::new(at, subdomains)?);
        Ok(self)
    }

    pub fn trust_hosts_with<Fut>(
        &mut self,
        at: impl Fn() -> Fut + Send + Sync + 'static,
        subdomains: bool,
    ) -> &mut Self
    where
        Fut: std::future::Future<Output = Result<Vec<String>, ConfigError>> + Send + 'static,
    {
        self.trusted_hosts = Some(crate::http::TrustedHosts::using(at, subdomains));
        self
    }

    /// 将中间件加到应用的全局栈末尾，按声明顺序执行。
    pub fn append(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        self.global.append(middleware);
        self
    }

    /// 将中间件加到应用的全局栈开头，按声明顺序执行。
    pub fn prepend(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        self.global.prepend(middleware);
        self
    }

    /// 从全局、Web 和 API 栈移除匹配类型的直接注册项。
    pub fn remove<M: 'static>(&mut self) -> &mut Self {
        for group in [&mut self.global, &mut self.web_group, &mut self.api_group] {
            group.remove::<M>();
        }
        self
    }

    /// 替换全局、Web 和 API 栈中的同类型项，在每个栈的第一个匹配位置插入。
    pub fn replace(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        let replacement = middleware.into_group().into_route_entries();
        for group in [&mut self.global, &mut self.web_group, &mut self.api_group] {
            group.record(MiddlewareEdit::Replace(replacement.clone()));
        }
        self
    }

    /// 在全局栈的指定类型之前插入中间件。类型缺席时不插入。
    pub fn insert_before<M: 'static>(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        let entries = middleware.into_group().into_route_entries();
        let placement = self.global_placement(TypeId::of::<M>());
        placement.before.splice(..0, entries);
        self
    }

    /// 在全局栈的指定类型之后插入中间件。类型缺席时不插入。
    pub fn insert_after<M: 'static>(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        let entries = middleware.into_group().into_route_entries();
        self.global_placement(TypeId::of::<M>())
            .after
            .extend(entries);
        self
    }

    /// 按类型替换全局栈中的中间件，允许使用元组或组指定多个替换项。
    /// 重新设置同一类型时，一并清除此前围绕该类型的插入项。
    pub fn replace_global<M: 'static>(&mut self, middleware: impl IntoMiddleware) -> &mut Self {
        let entries = middleware.into_group().into_route_entries();
        let placement = self.global_placement(TypeId::of::<M>());
        placement.before.clear();
        placement.replacement = Some(entries);
        placement.after.clear();
        self
    }

    fn global_placement(&mut self, anchor: TypeId) -> &mut GlobalMiddlewarePlacement {
        let index = self
            .global_placements
            .iter()
            .position(|placement| placement.anchor == anchor)
            .unwrap_or_else(|| {
                let index = self.global_placements.len();
                self.global_placements.push(GlobalMiddlewarePlacement {
                    anchor,
                    before: Vec::new(),
                    replacement: None,
                    after: Vec::new(),
                });
                index
            });
        &mut self.global_placements[index]
    }

    pub(crate) fn global_stack(
        &self,
        defaults: Vec<MiddlewareEntry>,
    ) -> Result<Vec<Arc<dyn HttpMiddleware>>, crate::routing::RoutingError> {
        let entries = self.global.apply_edits(&self.registry, defaults);
        let groups = self.registry.resolve_groups()?;
        if self.global_placements.is_empty() {
            return self.registry.expand(&entries, &groups);
        }
        let mut positioned = Vec::with_capacity(entries.len());
        for entry in entries {
            let placement = self
                .registry
                .entry_middleware(&entry)
                .and_then(|middleware| {
                    self.global_placements
                        .iter()
                        .find(|placement| middleware.matches_middleware_type(placement.anchor))
                });
            if let Some(placement) = placement {
                positioned.extend(placement.before.iter().cloned());
                match &placement.replacement {
                    Some(replacement) => positioned.extend(replacement.iter().cloned()),
                    None => positioned.push(entry),
                }
                positioned.extend(placement.after.iter().cloned());
            } else {
                positioned.push(entry);
            }
        }
        self.registry.expand(&positioned, &groups)
    }

    pub fn append_terminable<M: crate::contracts::http::TerminableMiddleware>(
        &mut self,
        middleware: Arc<M>,
    ) -> &mut Self {
        self.append(crate::foundation::http::terminable(middleware))
    }

    pub fn prepend_terminable<M: crate::contracts::http::TerminableMiddleware>(
        &mut self,
        middleware: Arc<M>,
    ) -> &mut Self {
        self.prepend(crate::foundation::http::terminable(middleware))
    }

    pub fn alias_terminable<M: crate::contracts::http::TerminableMiddleware>(
        &mut self,
        name: impl Into<String>,
        middleware: Arc<M>,
    ) -> &mut Self {
        self.alias(name, crate::foundation::http::terminable(middleware))
    }

    /// Excludes the named cookies from encryption in the default web group.
    pub fn encrypt_cookies(
        &mut self,
        except: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        Arc::make_mut(&mut self.cookie_exceptions).extend(except.into_iter().map(Into::into));
        self
    }

    /// Allows the given paths to remain accessible during maintenance mode.
    pub fn prevent_requests_during_maintenance(
        &mut self,
        except: impl IntoIterator<Item = impl Into<String>>,
    ) -> &mut Self {
        self.maintenance_exceptions
            .extend(except.into_iter().map(Into::into));
        self
    }

    /// Configures request forgery protection in the default web group.
    pub fn prevent_request_forgery(
        &mut self,
        except: impl IntoIterator<Item = impl Into<String>>,
        origin_only: bool,
        allow_same_site: bool,
    ) -> &mut Self {
        self.csrf.configure(except, origin_only, allow_same_site);
        self
    }

    pub(crate) fn configure_web(&mut self, config: &dyn Repository) -> Result<(), ConfigError> {
        self.configure_priority();
        if self.default_api {
            self.registry.groups.insert("api".into(), self.api_stack());
        }
        #[cfg(feature = "sanctum")]
        self.configure_stateful_api(config)?;
        self.api_group.apply(&mut self.registry, "api");
        if !self.default_web || matches!(config.get("session.driver"), None | Some(Value::Null)) {
            self.web_group.apply(&mut self.registry, "web");
            return Ok(());
        }
        let name = config.get("session.cookie");
        let name = name.as_ref().and_then(Value::as_str).unwrap_or("session");
        if self.cookie_exceptions.contains(name) || self.cookie_exceptions.contains("XSRF-TOKEN") {
            return Err(ConfigError::InvalidType {
                key: "session.cookie".into(),
                expected: "encrypted session and XSRF cookies in the web middleware group",
            });
        }
        let stack = self.web_stack();
        self.registry
            .aliases
            .insert("framework.prevent_request_forgery".into(), stack[4].clone());
        self.registry.groups.insert(
            "web".into(),
            stack.into_iter().map(MiddlewareEntry::Instance).collect(),
        );
        self.web_group.apply(&mut self.registry, "web");
        Ok(())
    }

    fn web_stack(&self) -> [Arc<dyn HttpMiddleware>; 6] {
        [
            Arc::new(EncryptCookies::for_application(
                self.cookie_exceptions.clone(),
            )),
            Arc::new(AddQueuedCookiesToResponse),
            Arc::new(StartSession),
            Arc::new(ShareErrorsFromSession),
            Arc::new(self.csrf.clone()),
            Arc::new(SubstituteBindings),
        ]
    }

    fn api_stack(&self) -> Vec<MiddlewareEntry> {
        let mut stack = Vec::new();
        if let Some(limiter) = &self.api_limiter
            && !limiter.is_empty()
            && limiter != "0"
        {
            stack.push(MiddlewareEntry::named(format!("throttle:{limiter}")));
        }
        stack.push(MiddlewareEntry::Instance(Arc::new(SubstituteBindings)));
        stack
    }

    /// Enables first-party session authentication on the API middleware group.
    pub fn stateful_api(&mut self) -> &mut Self {
        #[cfg(feature = "sanctum")]
        {
            self.stateful_api = true;
        }
        self
    }

    #[cfg(feature = "sanctum")]
    fn configure_stateful_api(&mut self, config: &dyn Repository) -> Result<(), ConfigError> {
        use crate::sanctum::{AuthenticateSession, EnsureFrontendRequestsAreStateful};
        if !self.stateful_api {
            return Ok(());
        }
        let cookie = config.get("session.cookie");
        let name = cookie.as_ref().and_then(Value::as_str).unwrap_or("session");
        if matches!(config.get("session.driver"), None | Some(Value::Null))
            || self.cookie_exceptions.contains(name)
            || self.cookie_exceptions.contains("XSRF-TOKEN")
        {
            return Err(ConfigError::InvalidType {
                key: "session".into(),
                expected: "a session driver and encrypted session and XSRF cookies for stateful API requests",
            });
        }
        let replacement = |key: &str,
                           value: Option<Value>|
         -> Result<Option<Arc<dyn HttpMiddleware>>, ConfigError> {
            match value {
                None | Some(Value::Null | Value::Bool(false)) => Ok(None),
                Some(Value::String(alias)) if self.registry.aliases.contains_key(&alias) => {
                    Ok(self.registry.aliases.get(&alias).cloned())
                }
                _ => Err(ConfigError::InvalidType {
                    key: key.into(),
                    expected: "a registered middleware alias, null, or false",
                }),
            }
        };
        let encrypt = "sanctum.middleware.encrypt_cookies";
        let csrf = "sanctum.middleware.validate_csrf_token";
        let authenticate = "sanctum.middleware.authenticate_session";
        let session = match config.get(authenticate) {
            None => Some(Arc::new(AuthenticateSession::new(config).map_err(|_| {
                ConfigError::InvalidType {
                    key: "sanctum.guard".into(),
                    expected: "configured session guard names",
                }
            })?) as Arc<dyn HttpMiddleware>),
            value => replacement(authenticate, value)?,
        };
        let mut stack = Vec::new();
        let encrypt_cookies = match config.get(encrypt) {
            None => Some(Arc::new(EncryptCookies::for_application(
                self.cookie_exceptions.clone(),
            )) as Arc<dyn HttpMiddleware>),
            value => replacement(encrypt, value)?,
        };
        let validate_csrf = match config
            .get(csrf)
            .or_else(|| config.get("sanctum.middleware.verify_csrf_token"))
        {
            None => Some(Arc::new(self.csrf.clone()) as Arc<dyn HttpMiddleware>),
            value => replacement(csrf, value)?,
        };
        stack.extend(encrypt_cookies);
        stack.push(Arc::new(AddQueuedCookiesToResponse));
        stack.push(Arc::new(StartSession));
        stack.extend(validate_csrf);
        stack.extend(session);
        let mut seen = Vec::new();
        stack.retain(|item| {
            if seen.iter().any(|previous| Arc::ptr_eq(previous, item)) {
                return false;
            }
            seen.push(item.clone());
            true
        });
        let middleware = EnsureFrontendRequestsAreStateful::new(config, stack)?;
        self.registry
            .groups
            .entry("api".into())
            .or_default()
            .insert(0, MiddlewareEntry::Instance(Arc::new(middleware)));
        self.registry
            .priority
            .insert(0, TypeId::of::<EnsureFrontendRequestsAreStateful>());
        Ok(())
    }

    /// 为默认 API 组指定限流策略；传入 `None` 可关闭组内限流。
    ///
    /// 使用 `Some("api")` 和 `false` 对应默认策略及缓存后端。
    pub fn throttle_api(&mut self, limiter: Option<&str>, redis: bool) -> &mut Self {
        self.api_limiter = limiter.map(str::to_owned);
        if redis {
            self.throttle_with_redis();
        }
        self
    }

    /// Resolves the throttle alias through the Redis duration limiter.
    pub fn throttle_with_redis(&mut self) -> &mut Self {
        self.registry.throttle_with_redis = true;
        self
    }

    pub fn group(
        &mut self,
        name: impl Into<String>,
        entries: impl IntoIterator<Item = MiddlewareEntry>,
    ) -> &mut Self {
        let name = name.into();
        if name == "web" {
            self.default_web = false;
            self.web_group = MiddlewareGroup::default();
        }
        if name == "api" {
            self.default_api = false;
            self.api_group = MiddlewareGroup::default();
        }
        self.registry
            .groups
            .insert(name, entries.into_iter().collect());
        self
    }

    /// 调整默认 Web 中间件组，保留应用配置生成的会话和 CSRF 中间件。
    pub fn web(&mut self, configure: impl FnOnce(&mut MiddlewareGroup)) -> &mut Self {
        let defaults = if self.default_web {
            self.web_stack()
                .into_iter()
                .map(MiddlewareEntry::Instance)
                .collect()
        } else {
            self.registry.groups.get("web").cloned().unwrap_or_default()
        };
        self.web_group.prepare(&self.registry, defaults, Vec::new());
        configure(&mut self.web_group);
        self
    }

    /// 调整默认 API 中间件组。
    pub fn api(&mut self, configure: impl FnOnce(&mut MiddlewareGroup)) -> &mut Self {
        let defaults = if self.default_api {
            self.api_stack()
        } else {
            self.registry.groups.get("api").cloned().unwrap_or_default()
        };
        let members = Vec::new();
        #[cfg(feature = "sanctum")]
        let members = if self.stateful_api {
            vec![MiddlewareMember::StatefulApi]
        } else {
            members
        };
        self.api_group.prepare(&self.registry, defaults, members);
        configure(&mut self.api_group);
        self
    }

    pub fn alias(
        &mut self,
        name: impl Into<String>,
        middleware: Arc<dyn HttpMiddleware>,
    ) -> &mut Self {
        self.registry.aliases.insert(name.into(), middleware);
        self
    }

    /// 在候选类型中最早的项之前加入优先级，不改变未列出的中间件。
    pub fn prepend_to_priority_list(
        &mut self,
        before: impl IntoIterator<Item = TypeId>,
        prepend: TypeId,
    ) -> &mut Self {
        let before = before.into_iter().collect();
        if let Some(entry) = self
            .prepend_priority
            .iter_mut()
            .find(|(_, id)| *id == prepend)
        {
            entry.0 = before;
        } else {
            self.prepend_priority.push((before, prepend));
        }
        self
    }

    /// 在候选类型中最晚的项之后加入优先级；目标不存在时追加到列表。
    pub fn append_to_priority_list(
        &mut self,
        after: impl IntoIterator<Item = TypeId>,
        append: TypeId,
    ) -> &mut Self {
        let after = after.into_iter().collect();
        if let Some(entry) = self
            .append_priority
            .iter_mut()
            .find(|(_, id)| *id == append)
        {
            entry.0 = after;
        } else {
            self.append_priority.push((after, append));
        }
        self
    }

    fn configure_priority(&mut self) {
        for (entries, after) in [
            (&self.prepend_priority, false),
            (&self.append_priority, true),
        ] {
            for (targets, id) in entries {
                if self.registry.priority.contains(id) {
                    continue;
                }
                let positions = self
                    .registry
                    .priority
                    .iter()
                    .enumerate()
                    .filter_map(|(i, candidate)| targets.contains(candidate).then_some(i));
                let index = if after {
                    positions.max().map(|i| i + 1)
                } else {
                    positions.min()
                }
                .unwrap_or(self.registry.priority.len());
                self.registry.priority.insert(index, *id);
            }
        }
    }

    pub fn priority(&mut self, types: impl IntoIterator<Item = TypeId>) -> &mut Self {
        self.registry.priority = types.into_iter().collect();
        self
    }
}
