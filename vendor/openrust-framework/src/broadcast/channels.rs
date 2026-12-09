use std::future::Future;

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    auth::{Authenticated, EmailVerification, MustVerifyEmail, guard::Auth},
    broadcasting::{
        BroadcastException, BroadcastFuture, BroadcastResult, ChannelAuthorization, ChannelModels,
        ChannelParameters, ChannelRegistry,
    },
    config::{ConfigSection, Section},
    container::{__ServiceDependency, Inject},
    contracts::{auth::Authenticatable, broadcasting::ChannelHandler},
    http::{FromRequest, FromRequestParts, Request},
    routing::{Bound, Params, RouteDependency, RouteModel},
    session::Session,
    validation::{Query, QueryInput},
};

/// 在线频道中的成员身份及共享信息。
#[derive(Clone, Debug)]
pub struct Member {
    id: String,
    info: serde_json::Value,
}

impl Member {
    pub fn new(id: impl Into<String>, info: impl Serialize) -> crate::Result<Self> {
        let id = id.into();
        if id.is_empty() {
            return Err(crate::fail("在线频道成员标识不能为空"));
        }
        Ok(Self {
            id,
            info: serde_json::to_value(info)?,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn info(&self) -> &serde_json::Value {
        &self.info
    }
}

/// 应用的频道注册表。
#[derive(Default)]
pub struct Channels {
    registry: ChannelRegistry,
}

impl Channels {
    /// 指定频道授权响应使用的广播连接。
    pub fn via(&mut self, connection: impl Into<String>) -> &mut Self {
        self.registry.set_connection(connection.into());
        self
    }

    /// 注册私有频道的异步授权处理器。
    #[track_caller]
    pub fn private<H, T>(&mut self, pattern: &str, handler: H) -> &mut Self
    where
        H: TypedChannelHandler<T, bool>,
        T: 'static,
    {
        self.register(pattern, super::ChannelKind::Private, handler)
    }

    /// 注册在线频道的异步成员授权处理器。
    #[track_caller]
    pub fn presence<H, T>(&mut self, pattern: &str, handler: H) -> &mut Self
    where
        H: TypedChannelHandler<T, Option<Member>>,
        T: 'static,
    {
        self.register(pattern, super::ChannelKind::Presence, handler)
    }

    #[track_caller]
    fn register<H, T, D>(
        &mut self,
        pattern: &str,
        kind: super::ChannelKind,
        handler: H,
    ) -> &mut Self
    where
        H: TypedChannelHandler<T, D>,
        T: 'static,
        D: ChannelDecision + Send + Sync + 'static,
    {
        let mut names = Vec::new();
        for segment in pattern.split('.') {
            if let Some(name) = segment
                .strip_prefix('{')
                .and_then(|name| name.strip_suffix('}'))
            {
                assert!(
                    !name.is_empty()
                        && name
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
                    "广播频道参数无效：`{name}`"
                );
                assert!(
                    !names.iter().any(|previous| previous == name),
                    "重复的广播频道参数：`{name}`"
                );
                names.push(name.to_owned());
            } else {
                assert!(
                    super::Channel::public(segment).is_ok(),
                    "广播频道模式无效：`{pattern}`"
                );
            }
        }
        self.registry
            .register_typed(
                pattern,
                kind,
                Handler::<H, T, D> {
                    handler,
                    names,
                    marker: std::marker::PhantomData,
                },
            )
            .expect("广播频道模式无效");
        self
    }

    pub(crate) fn into_registry(self) -> ChannelRegistry {
        self.registry
    }
}

impl crate::routing::IntoRouteHandler<(Channels,)> for Channels {
    fn into_route_handler(self) -> std::sync::Arc<dyn crate::contracts::routing::Handler> {
        std::sync::Arc::new(crate::broadcasting::BroadcastController::custom(
            self.into_registry(),
        ))
    }
}

#[doc(hidden)]
pub trait TypedChannelHandler<T, D>: Send + Sync + 'static {
    fn call<'a>(
        &'a self,
        parameters: &'a [(String, String)],
    ) -> BroadcastFuture<'a, BroadcastResult<D>>;

    fn call_request<'a>(
        &'a self,
        parameters: &'a [(String, String)],
        _models: &'a ChannelModels,
        _request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<D>> {
        self.call(parameters)
    }
}

#[doc(hidden)]
pub trait ChannelResult<D> {
    fn into_decision(self) -> BroadcastResult<D>;
}

impl<D> ChannelResult<D> for D {
    fn into_decision(self) -> BroadcastResult<D> {
        Ok(self)
    }
}

impl<D> ChannelResult<D> for crate::Result<D> {
    fn into_decision(self) -> BroadcastResult<D> {
        self.map_err(|error| BroadcastException::Binding(error.into()))
    }
}

impl<F, Fut, R, D> TypedChannelHandler<(), D> for F
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: Future<Output = R> + Send + 'static,
    R: ChannelResult<D>,
{
    fn call<'a>(&'a self, _: &'a [(String, String)]) -> BroadcastFuture<'a, BroadcastResult<D>> {
        Box::pin(async move { self().await.into_decision() })
    }

    fn call_request<'a>(
        &'a self,
        _: &'a [(String, String)],
        _: &'a ChannelModels,
        request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<D>> {
        Box::pin(async move {
            request
                .with_container(async { self().await.into_decision() })
                .await
        })
    }
}

trait ChannelArgument: Send + Sized + 'static {
    fn extract(
        _parameters: &[(String, String)],
    ) -> impl Future<Output = BroadcastResult<Self>> + Send {
        async { Err(BroadcastException::AccessDenied) }
    }

    fn extract_request(
        parameters: &[(String, String)],
        _request: &mut Request,
    ) -> impl Future<Output = BroadcastResult<Self>> + Send {
        Self::extract(parameters)
    }
}

impl<T> ChannelArgument for Params<T>
where
    T: DeserializeOwned + Send + 'static,
{
    async fn extract(parameters: &[(String, String)]) -> BroadcastResult<Self> {
        crate::routing::params::parse(parameters, |error| {
            format!("频道参数与 Params 声明不匹配：{error}")
        })
        .map(Params)
        .map_err(BroadcastException::Binding)
    }
}

impl<T: ?Sized + Send + Sync + 'static> ChannelArgument for Inject<T> {
    async fn extract(_: &[(String, String)]) -> BroadcastResult<Self> {
        resolve_channel_dependency::<Self>().await
    }

    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<T: ConfigSection> ChannelArgument for Section<T> {
    async fn extract(_: &[(String, String)]) -> BroadcastResult<Self> {
        resolve_channel_dependency::<Self>().await
    }

    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<T: FromRequestParts> ChannelArgument for T {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl ChannelArgument for Session {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<U: Authenticatable + Clone> ChannelArgument for Authenticated<U> {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<U: Authenticatable + Clone> ChannelArgument for Auth<U> {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<T: QueryInput + Send + 'static> ChannelArgument for Query<T> {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<T: RouteModel> ChannelArgument for Bound<T> {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

impl<U: MustVerifyEmail + Authenticatable> ChannelArgument for EmailVerification<U> {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

#[cfg(feature = "inertia")]
impl ChannelArgument for crate::inertia::Inertia {
    async fn extract_request(
        _: &[(String, String)],
        request: &mut Request,
    ) -> BroadcastResult<Self> {
        resolve_route_dependency(request).await
    }
}

async fn resolve_route_dependency<T: RouteDependency>(request: &mut Request) -> BroadcastResult<T> {
    T::resolve(request)
        .await
        .map_err(BroadcastException::Binding)
}

async fn resolve_channel_dependency<T: __ServiceDependency>() -> BroadcastResult<T> {
    let container = crate::support::facades::current_container()
        .ok_or(BroadcastException::NoRegistrationScope)?;
    T::resolve(&container)
        .await
        .map_err(|error| BroadcastException::Binding(error.into()))
}

macro_rules! typed_channel_handler {
    ($($argument:ident : $value:ident),+) => {
        impl<F, Fut, R, D, $($argument),+> TypedChannelHandler<($($argument,)+), D> for F
        where
            F: Fn($($argument),+) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = R> + Send + 'static,
            R: ChannelResult<D>,
            $($argument: ChannelArgument,)+
        {
            fn call<'a>(&'a self, parameters: &'a [(String, String)]) -> BroadcastFuture<'a, BroadcastResult<D>> {
                Box::pin(async move { self($($argument::extract(parameters).await?),+).await.into_decision() })
            }

            fn call_request<'a>(
                &'a self,
                parameters: &'a [(String, String)],
                _: &'a ChannelModels,
                request: &'a mut Request,
            ) -> BroadcastFuture<'a, BroadcastResult<D>> {
                Box::pin(async move {
                    $(let $value = $argument::extract_request(parameters, request).await?;)+
                    request.with_container(async { self($($value),+).await.into_decision() }).await
                })
            }
        }
    };
}

#[doc(hidden)]
pub struct ChannelBodyArguments<T>(std::marker::PhantomData<fn() -> T>);

macro_rules! typed_channel_body_handler {
    ($($argument:ident : $value:ident),*) => {
        impl<F, Fut, R, D, Body, $($argument,)*> TypedChannelHandler<ChannelBodyArguments<($($argument,)* Body,)>, D> for F
        where
            F: Fn($($argument,)* Body) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = R> + Send + 'static,
            R: ChannelResult<D>,
            $($argument: ChannelArgument,)*
            Body: FromRequest,
        {
            fn call<'a>(&'a self, _: &'a [(String, String)]) -> BroadcastFuture<'a, BroadcastResult<D>> {
                Box::pin(async { Err(BroadcastException::AccessDenied) })
            }

            fn call_request<'a>(
                &'a self,
                _parameters: &'a [(String, String)],
                _: &'a ChannelModels,
                request: &'a mut Request,
            ) -> BroadcastFuture<'a, BroadcastResult<D>> {
                Box::pin(async move {
                    $(let $value = $argument::extract_request(_parameters, request).await?;)*
                    let body = Body::from_request(request).await.map_err(BroadcastException::Binding)?;
                    request.with_container(async { self($($value,)* body).await.into_decision() }).await
                })
            }
        }
    };
}

// 与 HTTP 路由处理器保持相同的 16 个参数上限。
macro_rules! channel_handlers {
    ([$($argument:ident : $value:ident),*]; $next:ident : $next_value:ident, $($remaining:ident : $remaining_value:ident),+) => {
        typed_channel_body_handler!($($argument: $value),*);
        typed_channel_handler!($($argument: $value,)* $next: $next_value);
        channel_handlers!([$($argument: $value,)* $next: $next_value]; $($remaining: $remaining_value),+);
    };
    ([$($argument:ident : $value:ident),*]; $next:ident : $next_value:ident) => {
        typed_channel_body_handler!($($argument: $value),*);
        typed_channel_handler!($($argument: $value,)* $next: $next_value);
    };
}

channel_handlers!([]; A: a, B: b, C: c, E: e, F1: f, G: g, H: h, I: i, J: j, K: k, L: l, M: m, N: n, O: o, P: p, Q: q);

trait ChannelDecision {
    fn authorize(self, user: &dyn Authenticatable) -> ChannelAuthorization;
}

impl ChannelDecision for bool {
    fn authorize(self, _: &dyn Authenticatable) -> ChannelAuthorization {
        if self {
            ChannelAuthorization::Allowed
        } else {
            ChannelAuthorization::Denied
        }
    }
}

impl ChannelDecision for Option<Member> {
    fn authorize(self, user: &dyn Authenticatable) -> ChannelAuthorization {
        self.filter(|member| member.id() == user.get_auth_identifier().to_string())
            .map_or(
                ChannelAuthorization::Denied,
                ChannelAuthorization::PresenceMember,
            )
    }
}

struct Handler<H, T, D> {
    handler: H,
    names: Vec<String>,
    marker: std::marker::PhantomData<fn() -> (T, D)>,
}

impl<H, T, D> Handler<H, T, D> {
    fn ordered_parameters(&self, parameters: &ChannelParameters) -> Vec<(String, String)> {
        self.names
            .iter()
            .filter_map(|name| {
                parameters
                    .get(name)
                    .map(|value| (name.clone(), value.clone()))
            })
            .collect()
    }
}

impl<H, T, D> ChannelHandler for Handler<H, T, D>
where
    H: TypedChannelHandler<T, D>,
    T: 'static,
    D: ChannelDecision + Send + Sync + 'static,
{
    fn join<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        parameters: &'a ChannelParameters,
    ) -> BroadcastFuture<'a, BroadcastResult<ChannelAuthorization>> {
        Box::pin(async move {
            let parameters = self.ordered_parameters(parameters);
            Ok(self.handler.call(&parameters).await?.authorize(user))
        })
    }

    fn join_request<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        parameters: &'a ChannelParameters,
        models: &'a ChannelModels,
        request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<ChannelAuthorization>> {
        Box::pin(async move {
            let parameters = self.ordered_parameters(parameters);
            let mut route = request.channel_route(&parameters, models.route_values());
            Ok(self
                .handler
                .call_request(&parameters, models, route.request())
                .await?
                .authorize(user))
        })
    }
}
