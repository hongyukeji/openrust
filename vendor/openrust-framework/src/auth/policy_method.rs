use std::{any::Any, future::Future, marker::PhantomData, sync::Arc};

use crate::{
    contracts::auth::Authenticatable,
    http::{HttpError, Request, StatusCode},
    routing::RouteModel,
};

use super::access::{AuthorizationError, Response};

/// 类型化策略的结论，可附带拒绝原因或状态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access(Response);

impl Access {
    pub fn allow() -> Self {
        Self(Response::allow())
    }

    pub fn deny(message: impl Into<String>) -> Self {
        Self(Response::deny(message))
    }

    pub fn deny_with_status(status: StatusCode) -> Self {
        Self(Response::deny_with_status(status, ""))
    }

    pub fn deny_as_not_found() -> Self {
        Self::deny_with_status(StatusCode::NOT_FOUND)
    }

    pub fn allowed(&self) -> bool {
        self.0.allowed()
    }

    pub fn authorize(self) -> Result<(), HttpError> {
        if self.allowed() {
            Ok(())
        } else {
            Err(AuthorizationError::Denied(self.0).into())
        }
    }
}

impl From<bool> for Access {
    fn from(allowed: bool) -> Self {
        Self(Response::from(allowed))
    }
}

impl From<Response> for Access {
    fn from(response: Response) -> Self {
        Self(response)
    }
}

/// 策略可直接返回结论，也可传播实际执行错误。
pub trait Decision: Send {
    fn into_access(self) -> Result<Access, HttpError>;
}

impl Decision for bool {
    fn into_access(self) -> Result<Access, HttpError> {
        Ok(self.into())
    }
}

impl Decision for Access {
    fn into_access(self) -> Result<Access, HttpError> {
        Ok(self)
    }
}

impl Decision for Response {
    fn into_access(self) -> Result<Access, HttpError> {
        Ok(self.into())
    }
}

impl<D: Decision, E: Into<HttpError> + Send> Decision for Result<D, E> {
    fn into_access(self) -> Result<Access, HttpError> {
        self.map_err(Into::into)?.into_access()
    }
}

/// 将 before 的决定转换为能力方法的原返回类型。
#[doc(hidden)]
pub trait PolicyBeforeResult {
    fn from_before(allowed: bool) -> Self;
}

impl PolicyBeforeResult for bool {
    fn from_before(allowed: bool) -> Self {
        allowed
    }
}

impl PolicyBeforeResult for Access {
    fn from_before(allowed: bool) -> Self {
        allowed.into()
    }
}

impl PolicyBeforeResult for Response {
    fn from_before(allowed: bool) -> Self {
        allowed.into()
    }
}

impl<D: PolicyBeforeResult, E> PolicyBeforeResult for Result<D, E> {
    fn from_before(allowed: bool) -> Self {
        Ok(D::from_before(allowed))
    }
}

/// 检查指定类型的用户和策略参数，支持同步及异步方法。
pub trait Ability<U, Args, Mode>: Copy + Send + Sync {
    fn check(
        self,
        user: Option<&U>,
        args: Args,
    ) -> impl Future<Output = Result<Access, HttpError>> + Send;
}

pub struct SignedIn<const N: usize>;
pub struct GuestAllowed<const N: usize>;
pub struct AsyncSignedIn<const N: usize>;
pub struct AsyncGuestAllowed<const N: usize>;

pub trait StartPolicy<Args> {
    fn start_policy(&self, args: Args) -> impl Future<Output = Result<Access, HttpError>> + Send;
}

macro_rules! abilities {
    ($count:literal; $(($argument:ident, $value:ident)),*; $args:ty; $values:pat) => {
        impl<UserArg, $($argument,)* F, Fut> StartPolicy<(UserArg, $($argument,)*)> for F
        where
            F: Fn(UserArg, $($argument),*) -> Fut,
            Fut: Future + Send,
            Fut::Output: Decision,
        {
            fn start_policy(&self, (user, $($value,)*): (UserArg, $($argument,)*))
                -> impl Future<Output = Result<Access, HttpError>> + Send
            {
                let result = self(user, $($value),*);
                async move { result.await.into_access() }
            }
        }

        impl<U: Sync, $($argument: Send,)* F, D: Decision> Ability<U, $args, SignedIn<$count>> for F
        where F: Fn(&U, $($argument),*) -> D + Copy + Send + Sync
        {
            async fn check(self, user: Option<&U>, $values: $args) -> Result<Access, HttpError> {
                match user {
                    Some(user) => self(user, $($value),*).into_access(),
                    None => Ok(false.into()),
                }
            }
        }

        impl<U: Sync, $($argument: Send,)* F, D: Decision> Ability<U, $args, GuestAllowed<$count>> for F
        where F: Fn(Option<&U>, $($argument),*) -> D + Copy + Send + Sync
        {
            async fn check(self, user: Option<&U>, $values: $args) -> Result<Access, HttpError> {
                self(user, $($value),*).into_access()
            }
        }

        impl<U: Sync, $($argument: Send,)* F> Ability<U, $args, AsyncSignedIn<$count>> for F
        where F: for<'user> StartPolicy<(&'user U, $($argument,)*)> + Copy + Send + Sync
        {
            async fn check(self, user: Option<&U>, $values: $args) -> Result<Access, HttpError> {
                match user {
                    Some(user) => self.start_policy((user, $($value,)* )).await,
                    None => Ok(false.into()),
                }
            }
        }

        impl<U: Sync, $($argument: Send,)* F> Ability<U, $args, AsyncGuestAllowed<$count>> for F
        where F: for<'user> StartPolicy<(Option<&'user U>, $($argument,)*)> + Copy + Send + Sync
        {
            async fn check(self, user: Option<&U>, $values: $args) -> Result<Access, HttpError> {
                self.start_policy((user, $($value,)* )).await
            }
        }
    };
}

abilities!(0; ; (); ());
abilities!(1; (A, a); A; a);
abilities!(2; (A, a), (B, b); (A, B); (a, b));
abilities!(3; (A, a), (B, b), (C, c); (A, B, C); (a, b, c));

/// 可以直接执行类型化授权方法的应用对象。
pub trait Authorizable: Sized + Sync {
    fn can<Args: Send, Mode>(
        &self,
        method: impl Ability<Self, Args, Mode>,
        args: Args,
    ) -> impl Future<Output = Result<bool, HttpError>> + Send {
        async move { Ok(method.check(Some(self), args).await?.allowed()) }
    }

    fn authorize<Args: Send, Mode>(
        &self,
        method: impl Ability<Self, Args, Mode>,
        args: Args,
    ) -> impl Future<Output = Result<(), HttpError>> + Send {
        async move { method.check(Some(self), args).await?.authorize() }
    }
}

impl<U: Authenticatable> Authorizable for U {}

impl Request {
    /// 使用请求的认证用户核对类型化策略。
    pub async fn can<U: Authenticatable, Args: Send, Mode>(
        &mut self,
        method: impl Ability<U, Args, Mode>,
        args: Args,
    ) -> Result<bool, HttpError> {
        Ok(self.policy_decision(method, args).await?.allowed())
    }

    /// 执行策略并保留拒绝原因及响应状态。
    pub async fn authorize<U: Authenticatable, Args: Send, Mode>(
        &mut self,
        method: impl Ability<U, Args, Mode>,
        args: Args,
    ) -> Result<(), HttpError> {
        self.policy_decision(method, args).await?.authorize()
    }

    async fn policy_decision<U: Authenticatable, Args: Send, Mode>(
        &mut self,
        method: impl Ability<U, Args, Mode>,
        args: Args,
    ) -> Result<Access, HttpError> {
        let user = self.user(None).await?;
        let user = user
            .as_deref()
            .map(|value| {
                (value as &dyn Any)
                    .downcast_ref::<U>()
                    .ok_or_else(|| HttpError::Internal {
                        source: std::io::Error::other("认证用户类型与策略声明不一致").into(),
                    })
            })
            .transpose()?;
        method.check(user, args).await
    }
}

/// 复用请求中已绑定的模型，策略与处理器持有同一个实例。
pub fn route_record<T: Send + Sync + 'static>(
    request: &Request,
    name: &str,
) -> Result<Arc<T>, HttpError> {
    let model = request
        .route_binding_value(name)
        .ok_or_else(|| HttpError::Internal {
            source: std::io::Error::other(format!("路由参数 {name} 未绑定模型")).into(),
        })?;
    model.downcast().map_err(|source| HttpError::Internal {
        source: Box::new(source),
    })
}

#[doc(hidden)]
pub struct RouteRecord<T>(PhantomData<fn() -> T>);

// 从策略签名固定记录类型，再选择相应的查找方式。
#[doc(hidden)]
pub fn policy_route_record<U, M, Mode>(
    _: impl for<'record> Ability<U, &'record M, Mode>,
) -> RouteRecord<M> {
    RouteRecord(PhantomData)
}

#[doc(hidden)]
pub fn policy_route_records_2<U, A, B, Mode>(
    _: impl for<'record> Ability<U, (&'record A, &'record B), Mode>,
) -> (RouteRecord<A>, RouteRecord<B>) {
    (RouteRecord(PhantomData), RouteRecord(PhantomData))
}

#[doc(hidden)]
pub fn policy_route_records_3<U, A, B, C, Mode>(
    _: impl for<'record> Ability<U, (&'record A, &'record B, &'record C), Mode>,
) -> (RouteRecord<A>, RouteRecord<B>, RouteRecord<C>) {
    (
        RouteRecord(PhantomData),
        RouteRecord(PhantomData),
        RouteRecord(PhantomData),
    )
}

#[doc(hidden)]
pub trait ResolveRouteRecord<T> {
    fn resolve(
        &self,
        request: &mut Request,
        name: &str,
    ) -> impl Future<Output = Result<Arc<T>, HttpError>> + Send;
}

impl<T: RouteModel> ResolveRouteRecord<T> for RouteRecord<T> {
    async fn resolve(&self, request: &mut Request, name: &str) -> Result<Arc<T>, HttpError> {
        let record = request.resolve_route_record::<T>(name).await?;
        let model = record
            .downcast::<T>()
            .map_err(|source| HttpError::Internal {
                source: Box::new(source),
            })?;
        if request.route_binding_value(name).is_none() {
            request.set_route_model(name.to_owned(), record);
        }
        Ok(model)
    }
}

impl<T: Send + Sync + 'static> ResolveRouteRecord<T> for &RouteRecord<T> {
    async fn resolve(&self, request: &mut Request, name: &str) -> Result<Arc<T>, HttpError> {
        route_record(request, name)
    }
}
