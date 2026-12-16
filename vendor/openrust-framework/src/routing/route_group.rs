use std::collections::HashMap;

use super::{IntoMiddleware, MiddlewareEntry, Router, RoutingError, route_pattern::constraint};

/// 通过 Router 配置一组路由，调用 group 时登记。
#[must_use = "调用 group 才会登记路由"]
pub struct RouterGroup<'a> {
    router: &'a mut Router,
    settings: RouteGroup,
}

impl<'a> RouterGroup<'a> {
    pub(super) fn new(router: &'a mut Router) -> Self {
        Self {
            router,
            settings: RouteGroup::new(),
        }
    }

    pub fn prefix(mut self, prefix: &str) -> Self {
        let prefix = prefix.trim_matches('/');
        if !prefix.is_empty() {
            if !self.settings.prefix.is_empty() {
                self.settings.prefix.push('/');
            }
            self.settings.prefix.push_str(prefix);
        }
        self
    }

    pub fn domain(mut self, domain: &str) -> Self {
        self.settings = self.settings.domain(domain);
        self
    }

    pub fn middleware(mut self, middleware: impl IntoMiddleware) -> Self {
        self.settings = self.settings.middleware(middleware);
        self
    }

    /// 为组内路由合并页面头部元数据。
    pub fn with_head(mut self, head: crate::head::Head) -> Self {
        self.settings = self.settings.with_head(head);
        self
    }

    /// 从组的路由管线排除指定类型，包括继承的路由中间件。
    pub fn without_middleware<M: 'static>(mut self) -> Self {
        self.settings
            .excluded_middleware_types
            .push(std::any::TypeId::of::<M>());
        self
    }

    /// 让组内的子模型通过父模型解析，包括使用默认字段的绑定。
    pub fn scope_bindings(mut self) -> Self {
        self.settings.scoped_bindings = Some(true);
        self
    }

    /// 关闭从外层继承的模型作用域，包括使用自定义字段的绑定。
    pub fn without_scoped_bindings(mut self) -> Self {
        self.settings.scoped_bindings = Some(false);
        self
    }

    pub fn group(self, register: impl FnOnce(&mut Router)) {
        self.router.push_group(self.settings);
        register(self.router);
        self.router.pop_group();
    }

    pub fn try_group(
        self,
        register: impl FnOnce(&mut Router) -> Result<(), RoutingError>,
    ) -> Result<(), RoutingError> {
        self.router.group_with(self.settings, register)
    }
}

/// Shared prefix and middleware settings for a group of routes.
#[derive(Default)]
pub struct RouteGroup {
    pub(super) file_group: Option<super::Group>,
    pub(super) prefix: String,
    pub(super) name: String,
    pub(super) domain: Option<String>,
    pub(super) constraints: HashMap<String, String>,
    pub(super) middleware: Vec<MiddlewareEntry>,
    pub(super) excluded_middleware: Vec<String>,
    pub(super) excluded_middleware_types: Vec<std::any::TypeId>,
    pub(super) scoped_bindings: Option<bool>,
    pub(super) head: Option<crate::head::Head>,
}

impl RouteGroup {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn for_route_file(group: super::Group) -> Self {
        let mut settings = Self::new().middleware_name(match group {
            super::Group::Web => "web",
            super::Group::Api => "api",
        });
        settings.file_group = Some(group);
        settings
    }

    /// 在组作用域内使用路由门面登记路由。
    pub fn group(
        self,
        register: impl FnOnce() -> Result<(), RoutingError>,
    ) -> Result<(), RoutingError> {
        crate::support::facades::register_group(self, register)
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    pub fn with_head(mut self, head: crate::head::Head) -> Self {
        self.head = Some(self.head.take().unwrap_or_default().overlay(head));
        self
    }

    pub fn name(mut self, prefix: impl Into<String>) -> Self {
        self.name = prefix.into();
        self
    }

    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    pub fn r#where(mut self, parameter: &str, expression: &str) -> Result<Self, RoutingError> {
        self.constraints
            .insert(parameter.to_owned(), constraint(parameter, expression)?);
        Ok(self)
    }

    pub fn middleware(mut self, middleware: impl IntoMiddleware) -> Self {
        self.middleware
            .extend(middleware.into_group().into_route_entries());
        self
    }

    pub fn without_middleware(mut self, name: impl Into<String>) -> Self {
        self.excluded_middleware.push(name.into());
        self
    }

    pub fn middleware_name(self, name: impl Into<String>) -> Self {
        self.middleware(MiddlewareEntry::named(name))
    }
}
