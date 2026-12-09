use std::{
    any::{TypeId, type_name},
    sync::Arc,
};

use crate::http::{Request, matches_pattern};

use super::Route;

/// 注册处理器的 Rust 类型标识。函数项有各自的类型，函数指针类型不会区分指针指向。
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct HandlerId {
    kind: TypeId,
    name: &'static str,
}

impl HandlerId {
    pub fn of<H: RouteHandler<Arguments>, Arguments>(handler: H) -> Self {
        drop(handler);
        Self::of_type::<H>()
    }

    pub(super) fn of_type<H: 'static>() -> Self {
        Self {
            kind: TypeId::of::<H>(),
            name: type_name::<H>(),
        }
    }
}

/// 标识函数或闭包的签名，无需校验它的响应类型。
pub trait RouteHandler<Arguments>: 'static {}

macro_rules! route_handlers {
    ($(($($arg:ident),*)),+ $(,)?) => {
        $(
            impl<Action, R, $($arg),*> RouteHandler<($($arg,)*)> for Action
            where
                Action: FnOnce($($arg),*) -> R + 'static,
            {}
        )+
    };
}

route_handlers!(
    (),
    (A),
    (A, B),
    (A, B, C),
    (A, B, C, D),
    (A, B, C, D, E),
    (A, B, C, D, E, F),
    (A, B, C, D, E, F, G),
    (A, B, C, D, E, F, G, H),
    (A, B, C, D, E, F, G, H, I),
    (A, B, C, D, E, F, G, H, I, J),
    (A, B, C, D, E, F, G, H, I, J, K),
    (A, B, C, D, E, F, G, H, I, J, K, L),
    (A, B, C, D, E, F, G, H, I, J, K, L, M),
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N),
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N, O),
    (A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P),
);

/// 当前请求匹配的路由及其有序参数。
#[derive(Clone, Debug)]
pub struct CurrentRoute {
    route: Arc<RouteIdentity>,
    parameters: Arc<[(String, String)]>,
}

#[derive(Debug)]
pub(super) struct RouteIdentity {
    handler_id: Option<HandlerId>,
    handler: String,
    uri: String,
    domain: Option<String>,
}

impl CurrentRoute {
    pub(super) fn new(route: &Route, parameters: Arc<[(String, String)]>) -> Self {
        let identity = route.current_identity.get_or_init(|| {
            let handler = route
                .target_description
                .as_deref()
                .or_else(|| route.handler_id.map(|handler| handler.name));
            Arc::new(RouteIdentity {
                handler_id: route.handler_id,
                handler: handler
                    .or(route.controller_action.as_deref())
                    .unwrap_or(&route.action)
                    .to_owned(),
                uri: route.uri.clone(),
                domain: route.domain.clone(),
            })
        });
        Self {
            route: Arc::clone(identity),
            parameters,
        }
    }

    pub fn handler(&self) -> &str {
        &self.route.handler
    }

    pub fn is<H: RouteHandler<Arguments>, Arguments>(&self, handler: H) -> bool {
        self.route.handler_id == Some(HandlerId::of(handler))
    }

    pub fn uri(&self) -> &str {
        &self.route.uri
    }

    pub fn domain(&self) -> Option<&str> {
        self.route.domain.as_deref()
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.parameters
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn params(&self) -> &[(String, String)] {
        &self.parameters
    }
}

#[doc(hidden)]
pub struct NamePatterns<'a>(std::marker::PhantomData<&'a str>);

#[doc(hidden)]
pub struct HandlerPattern<Arguments>(std::marker::PhantomData<fn() -> Arguments>);

/// 供 `Request::route_is` 识别名称模式或处理器。
pub trait RouteMatcher<Kind> {
    #[doc(hidden)]
    fn matches_route(self, request: &Request) -> bool;
}

impl<'a, P: AsRef<[&'a str]> + ?Sized> RouteMatcher<NamePatterns<'a>> for &P {
    fn matches_route(self, request: &Request) -> bool {
        request.route_name().is_some_and(|name| {
            self.as_ref()
                .iter()
                .any(|pattern| matches_pattern(name, pattern))
        })
    }
}

impl<'a, P: AsRef<[&'a str]> + ?Sized> RouteMatcher<NamePatterns<'a>> for &mut P {
    fn matches_route(self, request: &Request) -> bool {
        (&*self).matches_route(request)
    }
}

impl<H: RouteHandler<Arguments>, Arguments> RouteMatcher<HandlerPattern<Arguments>> for H {
    fn matches_route(self, request: &Request) -> bool {
        request.current_route().is_some_and(|route| route.is(self))
    }
}
