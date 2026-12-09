use std::future::Future;

use serde::de::DeserializeOwned;

use crate::{
    broadcasting::{
        BroadcastException, BroadcastFuture, BroadcastResult, ChannelAuthorization,
        ChannelBindings, ChannelOptions, ChannelParameters, ChannelRegistry,
    },
    contracts::{auth::Authenticatable, broadcasting::ChannelHandler},
    routing::Params,
};

/// 应用的私有频道注册表。
#[derive(Default)]
pub struct Channels {
    registry: ChannelRegistry,
}

impl Channels {
    /// 注册私有频道的异步授权处理器。
    #[track_caller]
    pub fn private<H, T>(&mut self, pattern: &str, handler: H) -> &mut Self
    where
        H: PrivateChannelHandler<T>,
        T: Send + Sync + 'static,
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
                Handler::<H, T> {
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
pub trait PrivateChannelHandler<T>: Send + Sync + 'static {
    fn call<'a>(
        &'a self,
        parameters: &'a [(String, String)],
    ) -> BroadcastFuture<'a, BroadcastResult<bool>>;
}

impl<F, Fut> PrivateChannelHandler<()> for F
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: Future<Output = bool> + Send + 'static,
{
    fn call<'a>(&'a self, _: &'a [(String, String)]) -> BroadcastFuture<'a, BroadcastResult<bool>> {
        Box::pin(async move { Ok(self().await) })
    }
}

impl<F, Fut, T> PrivateChannelHandler<(Params<T>,)> for F
where
    F: Fn(Params<T>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = bool> + Send + 'static,
    T: DeserializeOwned + Send + Sync + 'static,
{
    fn call<'a>(
        &'a self,
        parameters: &'a [(String, String)],
    ) -> BroadcastFuture<'a, BroadcastResult<bool>> {
        Box::pin(async move {
            let parameters = crate::routing::params::parse(parameters, |error| {
                format!("频道参数与 Params 声明不匹配：{error}")
            })
            .map_err(BroadcastException::Binding)?;
            Ok(self(Params(parameters)).await)
        })
    }
}

struct Handler<H, T> {
    handler: H,
    names: Vec<String>,
    marker: std::marker::PhantomData<T>,
}

impl<H, T> ChannelHandler for Handler<H, T>
where
    H: PrivateChannelHandler<T>,
    T: Send + Sync + 'static,
{
    fn join<'a>(
        &'a self,
        _: &'a dyn Authenticatable,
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
            Ok(if self.handler.call(&parameters).await? {
                ChannelAuthorization::Allowed
            } else {
                ChannelAuthorization::Denied
            })
        })
    }
}
