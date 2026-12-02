use std::{
    future::{Future, Ready, ready},
    marker::PhantomData,
    sync::Arc,
};

use axum::body::Bytes;
use http::Response as NativeResponse;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    config::{ConfigSection, Section},
    container::{__ServiceDependency, Inject},
    contracts::container::BindingResolutionError,
    contracts::{routing::Handler, support::Responsable},
    http::{HttpError, HttpFuture, RedirectResponse, Request, Response},
    support::facades::current_container,
    support::{Collection, Fluent, Stringable},
};

use super::{HandlerId, IntoRouteHandler, Params};

#[doc(hidden)]
pub struct AdaptedResponse;

#[doc(hidden)]
pub struct InjectedResponse;

#[doc(hidden)]
pub struct ParameterResponse;

// Keeps fallible borrowed handlers returning Response on their original path.
trait DirectOutput: Responsable {}

impl<B> DirectOutput for NativeResponse<B>
where
    B: http_body::Body<Data = Bytes> + Send + 'static,
    B::Error: Into<axum::BoxError>,
{
}

impl DirectOutput for &'static str {}
impl DirectOutput for String {}
impl DirectOutput for Stringable {}
impl DirectOutput for Value {}
impl DirectOutput for Map<String, Value> {}
impl<T: Serialize + Send> DirectOutput for Vec<T> {}
impl<T: Serialize + Send, const N: usize> DirectOutput for [T; N] {}
impl<T: Serialize + Send> DirectOutput for Collection<T> {}
impl DirectOutput for Fluent {}
impl DirectOutput for RedirectResponse {}
impl DirectOutput for crate::image::Image {}
impl DirectOutput for crate::view::View {}

trait Output {
    fn respond(
        self,
        request: &mut Request,
    ) -> impl Future<Output = Result<Response, HttpError>> + Send;
}

impl<T: Responsable> Output for T {
    async fn respond(self, request: &mut Request) -> Result<Response, HttpError> {
        self.to_response(request).await
    }
}

impl<T: Responsable> Output for Result<T, HttpError> {
    async fn respond(self, request: &mut Request) -> Result<Response, HttpError> {
        self?.to_response(request).await
    }
}

struct OutputHandler<F>(F);

impl<F, Fut, T> Handler for OutputHandler<F>
where
    F: Fn() -> Fut + Send + Sync,
    Fut: Future<Output = T> + Send,
    T: Output,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async {
            let output = request.with_container(async { (self.0)().await }).await;
            output.respond(request).await
        })
    }
}

impl<F, T> IntoRouteHandler<(AdaptedResponse, T)> for F
where
    F: Fn() -> T + Send + Sync + 'static,
    T: Output + Send,
{
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        let action = move || -> Ready<T> { ready(self()) };
        Arc::new(OutputHandler(action))
    }
}

impl<F, Fut, T> IntoRouteHandler<(AdaptedResponse, Fut, T)> for F
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: Future<Output = T> + Send,
    T: Output,
{
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(OutputHandler(self))
    }
}

struct ParameterOutputHandler<F, T>(F, PhantomData<fn() -> T>);

impl<F, Fut, T, P> IntoRouteHandler<(ParameterResponse, P, Fut, T)> for F
where
    F: Fn(Params<P>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = T> + Send,
    T: Output,
    P: DeserializeOwned + Send + 'static,
{
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(ParameterOutputHandler(self, PhantomData))
    }
}

impl<F, Fut, T, P> Handler for ParameterOutputHandler<F, P>
where
    F: Fn(Params<P>) -> Fut + Send + Sync,
    Fut: Future<Output = T> + Send,
    T: Output,
    P: DeserializeOwned + Send,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async {
            let parameters = Params::<P>::extract(request.parts())?;
            let output = request
                .with_container(async { (self.0)(parameters).await })
                .await;
            output.respond(request).await
        })
    }
}

struct InjectedOutputHandler<F, Services>(F, PhantomData<fn() -> Services>);

trait RouteDependency: __ServiceDependency + Send + 'static {}

impl<T: ?Sized + Send + Sync + 'static> RouteDependency for Inject<T> {}
impl<T: ConfigSection> RouteDependency for Section<T> {}

macro_rules! injected_handlers {
    ($(($($service:ident),+)),+ $(,)?) => {$(
        impl<Action, Fut, T, $($service),+> IntoRouteHandler<(InjectedResponse, ($($service,)+), Fut, T)> for Action
        where
            Action: Fn($($service),+) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = T> + Send,
            T: Output,
            $($service: RouteDependency),+
        {
            fn routing_identity(&self) -> Option<HandlerId> {
                Some(HandlerId::of_type::<Self>())
            }

            fn into_route_handler(self) -> Arc<dyn Handler> {
                Arc::new(InjectedOutputHandler::<Action, ($($service,)+)>(self, PhantomData))
            }
        }

        impl<Action, Fut, T, $($service),+> Handler for InjectedOutputHandler<Action, ($($service,)+)>
        where
            Action: Fn($($service),+) -> Fut + Send + Sync,
            Fut: Future<Output = T> + Send,
            T: Output,
            $($service: RouteDependency),+
        {
            fn handle<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    let output = request.with_container(async {
                        let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
                        let result = (self.0)($($service::resolve(&container).await?),+).await;
                        Ok::<_, HttpError>(result)
                    }).await?;
                    output.respond(request).await
                })
            }
        }
    )+};
}

injected_handlers!(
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

struct BorrowedOutputHandler<F>(F);

impl<F, T> Handler for BorrowedOutputHandler<F>
where
    F: for<'a> Fn(&'a mut Request) -> HttpFuture<'a, T> + Send + Sync,
    T: Output,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async { (self.0)(request).await.respond(request).await })
    }
}

impl<F, T> IntoRouteHandler<(Request, AdaptedResponse, T)> for F
where
    F: for<'a> Fn(&'a mut Request) -> HttpFuture<'a, T> + Send + Sync + 'static,
    T: Responsable,
{
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(BorrowedOutputHandler(self))
    }
}

impl<F, T> IntoRouteHandler<(Request, AdaptedResponse, Result<T, HttpError>)> for F
where
    F: for<'a> Fn(&'a mut Request) -> HttpFuture<'a, Result<T, HttpError>> + Send + Sync + 'static,
    T: DirectOutput,
{
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(BorrowedOutputHandler(self))
    }
}
