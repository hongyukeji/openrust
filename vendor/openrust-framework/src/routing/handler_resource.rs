use std::{any::type_name_of_val, fmt, panic::Location};

use super::{
    Action, IntoRouteHandler, MiddlewareEntry, ResourceController, ResourceKind, Route, Router,
    RoutingError,
};

/// 一个或多个常规资源动作。
pub trait Actions {
    fn into_actions(self) -> Vec<Action>;
}

impl Actions for Action {
    fn into_actions(self) -> Vec<Action> {
        vec![self]
    }
}

impl<const N: usize> Actions for [Action; N] {
    fn into_actions(self) -> Vec<Action> {
        self.to_vec()
    }
}

impl Actions for &[Action] {
    fn into_actions(self) -> Vec<Action> {
        self.to_vec()
    }
}

/// 由独立处理器组成的资源。用 `Router::resource` 或 `resource!` 注册。
#[derive(Default)]
#[must_use = "使用 Router::resource 登记资源"]
pub struct Resource {
    controller: ResourceController<()>,
    actions: Vec<Action>,
}

macro_rules! resource_actions {
    ($($method:ident => $action:ident),+ $(,)?) => {$(
        pub fn $method<T>(self, handler: impl IntoRouteHandler<T>) -> Self {
            self.action(Action::$action, handler)
        }
    )+};
}

impl Resource {
    pub fn new() -> Self {
        Self::default()
    }

    fn action<T>(mut self, action: Action, handler: impl IntoRouteHandler<T>) -> Self {
        self.actions.retain(|existing| *existing != action);
        self.actions.push(action);
        let identity = handler.routing_identity();
        let name = type_name_of_val(&handler);
        self.controller
            .insert_handler(action, handler.into_route_handler(), identity, name);
        self
    }

    resource_actions! {
        index => Index, create => Create, store => Store, show => Show,
        edit => Edit, update => Update, destroy => Destroy,
    }
}

impl fmt::Debug for Resource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(&self.actions).finish()
    }
}

#[doc(hidden)]
pub struct __MissingResourceAction;

#[doc(hidden)]
pub struct __ResourceAction<H>(pub H);

#[doc(hidden)]
pub trait __SkipResourceAction {
    fn add(self, resource: Resource, action: Action) -> Resource;
}

impl __SkipResourceAction for &__ResourceAction<__MissingResourceAction> {
    fn add(self, resource: Resource, _: Action) -> Resource {
        resource
    }
}

#[doc(hidden)]
pub trait __AddResourceAction<T> {
    fn add(self, resource: Resource, action: Action) -> Resource;
}

impl<T, H: IntoRouteHandler<T> + Copy> __AddResourceAction<T> for &&__ResourceAction<H> {
    fn add(self, resource: Resource, action: Action) -> Resource {
        resource.action(action, self.0)
    }
}

mod sealed {
    pub trait Sealed {}
}

/// 兼容控制器描述和独立处理器资源的注册入口。
#[doc(hidden)]
pub trait ResourceDefinition: sealed::Sealed {
    type Registration<'a>;

    fn register_on<'a>(
        self,
        router: &'a mut Router,
        name: &str,
        location: &'static Location<'static>,
    ) -> Self::Registration<'a>;
}

impl<C> sealed::Sealed for ResourceController<C> {}

impl<C: Send + Sync + 'static> ResourceDefinition for ResourceController<C> {
    type Registration<'a> = Result<(), RoutingError>;

    fn register_on<'a>(
        self,
        router: &'a mut Router,
        name: &str,
        location: &'static Location<'static>,
    ) -> Self::Registration<'a> {
        router.register_resource(name, self, ResourceKind::Resource, location)
    }
}

impl sealed::Sealed for Resource {}

impl ResourceDefinition for Resource {
    type Registration<'a> = ResourceRoutes<'a>;

    fn register_on<'a>(
        self,
        router: &'a mut Router,
        name: &str,
        location: &'static Location<'static>,
    ) -> Self::Registration<'a> {
        ResourceRoutes {
            router,
            name: name.trim_matches('/').into(),
            resource: Some(self),
            location,
            shape: Shape::Nested,
            parameters: Default::default(),
            scoped: None,
            configure: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape {
    Nested,
    Shallow,
    Single,
}

type ConfigureRoute = Box<dyn Fn(Action, &mut Route)>;

/// 调整资源动作的路由。配置完成后，资源在作用域结束时登记。
pub struct ResourceRoutes<'a> {
    router: &'a mut Router,
    name: String,
    resource: Option<Resource>,
    location: &'static Location<'static>,
    shape: Shape,
    parameters: std::collections::BTreeMap<String, String>,
    scoped: Option<bool>,
    configure: Vec<ConfigureRoute>,
}

impl ResourceRoutes<'_> {
    pub fn middleware(&mut self, middleware: impl Into<MiddlewareEntry>) -> &mut Self {
        let middleware = middleware.into();
        self.configure.push(Box::new(move |_, route| {
            route.middleware(middleware.clone());
        }));
        self
    }

    pub fn middleware_for(
        &mut self,
        actions: impl Actions,
        middleware: impl Into<MiddlewareEntry>,
    ) -> &mut Self {
        let actions = actions.into_actions();
        let middleware = middleware.into();
        self.configure.push(Box::new(move |action, route| {
            if actions.contains(&action) {
                route.middleware(middleware.clone());
            }
        }));
        self
    }

    pub fn without_middleware<M: 'static>(&mut self) -> &mut Self {
        self.configure.push(Box::new(|_, route| {
            route.without_middleware_type::<M>();
        }));
        self
    }

    pub fn without_middleware_for<M: 'static>(&mut self, actions: impl Actions) -> &mut Self {
        let actions = actions.into_actions();
        self.configure.push(Box::new(move |action, route| {
            if actions.contains(&action) {
                route.without_middleware_type::<M>();
            }
        }));
        self
    }

    pub fn with_head(&mut self, head: crate::head::Head) -> &mut Self {
        self.configure.push(Box::new(move |_, route| {
            route.with_head(head.clone());
        }));
        self
    }

    pub fn scope_bindings(&mut self) -> &mut Self {
        self.scoped = Some(true);
        self
    }

    pub fn without_scoped_bindings(&mut self) -> &mut Self {
        self.scoped = Some(false);
        self
    }

    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name = name.trim_matches('/').into();
        self
    }

    pub fn except(&mut self, actions: impl Actions) -> &mut Self {
        let actions = actions.into_actions();
        if let Some(resource) = &mut self.resource {
            resource.actions.retain(|action| !actions.contains(action));
        }
        self
    }

    pub fn single(&mut self) -> &mut Self {
        self.shape = Shape::Single;
        self
    }

    pub fn shallow(&mut self) -> &mut Self {
        if self.shape == Shape::Nested {
            self.shape = Shape::Shallow;
        }
        self
    }

    pub fn parameters<'a>(
        &mut self,
        names: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> &mut Self {
        self.parameters.extend(
            names
                .into_iter()
                .map(|(segment, name)| (segment.replace('_', "-"), name.into())),
        );
        self
    }

    /// 立即登记资源并返回配置错误。
    pub fn register(&mut self) -> Result<(), RoutingError> {
        let Some(Resource {
            mut controller,
            actions,
        }) = self.resource.take()
        else {
            return Ok(());
        };
        if self.name.contains('/') {
            return Err(RoutingError::InvalidUri {
                uri: self.name.clone(),
            });
        }
        let kind = if self.shape == Shape::Single {
            if actions.contains(&Action::Index) {
                return Err(RoutingError::SingletonResourceIndex {
                    resource: self.name.clone(),
                });
            }
            ResourceKind::Singleton
        } else {
            ResourceKind::Resource
        };
        let parameters = std::mem::take(&mut self.parameters);
        for (segment, parameter) in parameters {
            let Some(part) = self
                .name
                .split('.')
                .find(|part| part.replace('_', "-") == segment)
            else {
                return Err(RoutingError::UnknownResourceSegment {
                    resource: self.name.clone(),
                    segment,
                });
            };
            controller = controller.parameter(part, parameter);
        }
        controller = match self.scoped {
            Some(true) => controller.scope_bindings(),
            Some(false) => controller.without_scoped_bindings(),
            None => controller,
        };
        if self.shape == Shape::Shallow {
            controller = controller.shallow();
        }
        let configure = std::mem::take(&mut self.configure);
        self.router.register_resource_actions(
            &self.name,
            controller.configure(move |action, route| {
                for apply in &configure {
                    apply(action, route);
                }
                Ok(())
            }),
            kind,
            self.location,
            &actions,
        )
    }
}

impl fmt::Debug for ResourceRoutes<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ResourceRoutes")
            .field("name", &self.name)
            .field("shape", &self.shape)
            .field("resource", &self.resource)
            .finish_non_exhaustive()
    }
}

impl Drop for ResourceRoutes<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Err(error) = self.register()
            && self.router.resource_registration_error.is_none()
        {
            self.router.resource_registration_error = Some(error);
        }
    }
}
