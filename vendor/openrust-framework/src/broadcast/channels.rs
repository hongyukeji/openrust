use std::future::Future;

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    broadcasting::{
        BroadcastException, BroadcastFuture, BroadcastResult, ChannelAuthorization,
        ChannelBindings, ChannelOptions, ChannelParameters, ChannelRegistry,
    },
    contracts::{auth::Authenticatable, broadcasting::ChannelHandler},
    routing::Params,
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
        T: Send + Sync + 'static,
    {
        self.register(pattern, handler)
    }

    /// 注册在线频道的异步成员授权处理器。
    #[track_caller]
    pub fn presence<H, T>(&mut self, pattern: &str, handler: H) -> &mut Self
    where
        H: TypedChannelHandler<T, Option<Member>>,
        T: Send + Sync + 'static,
    {
        self.register(pattern, handler)
    }

    fn register<H, T, D>(&mut self, pattern: &str, handler: H) -> &mut Self
    where
        H: TypedChannelHandler<T, D>,
        T: Send + Sync + 'static,
        D: ChannelDecision + Send + Sync + 'static,
    {
        assert!(
            !self.registry.patterns().any(|item| item == pattern),
            "重复的广播频道模式 `{pattern}`"
        );
        let names = pattern
            .split('.')
            .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
            .map(str::to_owned)
            .collect();
        self.registry
            .register(
                pattern,
                Handler::<H, T, D> {
                    handler,
                    names,
                    marker: std::marker::PhantomData,
                },
                ChannelOptions::default(),
                ChannelBindings::default(),
            )
            .expect("广播频道模式无效");
        self
    }

    pub(crate) fn into_registry(self) -> ChannelRegistry {
        self.registry
    }
}

#[doc(hidden)]
pub trait TypedChannelHandler<T, D>: Send + Sync + 'static {
    fn call<'a>(
        &'a self,
        parameters: &'a [(String, String)],
    ) -> BroadcastFuture<'a, BroadcastResult<D>>;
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
}

impl<F, Fut, T, R, D> TypedChannelHandler<(Params<T>,), D> for F
where
    F: Fn(Params<T>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = R> + Send + 'static,
    R: ChannelResult<D>,
    T: DeserializeOwned + Send + Sync + 'static,
{
    fn call<'a>(
        &'a self,
        parameters: &'a [(String, String)],
    ) -> BroadcastFuture<'a, BroadcastResult<D>> {
        Box::pin(async move {
            let parameters = crate::routing::params::parse(parameters, |error| {
                format!("频道参数与 Params 声明不匹配：{error}")
            })
            .map_err(BroadcastException::Binding)?;
            self(Params(parameters)).await.into_decision()
        })
    }
}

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
    marker: std::marker::PhantomData<(T, D)>,
}

impl<H, T, D> ChannelHandler for Handler<H, T, D>
where
    H: TypedChannelHandler<T, D>,
    T: Send + Sync + 'static,
    D: ChannelDecision + Send + Sync + 'static,
{
    fn join<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        parameters: &'a ChannelParameters,
    ) -> BroadcastFuture<'a, BroadcastResult<ChannelAuthorization>> {
        Box::pin(async move {
            let parameters = self
                .names
                .iter()
                .filter_map(|name| {
                    parameters
                        .get(name)
                        .map(|value| (name.clone(), value.clone()))
                })
                .collect::<Vec<_>>();
            Ok(self.handler.call(&parameters).await?.authorize(user))
        })
    }
}
