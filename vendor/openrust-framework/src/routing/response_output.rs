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
    auth::{Authenticated, EmailVerification, MustVerifyEmail, guard::Auth},
    config::{ConfigSection, Section},
    container::{__ServiceDependency, Container, Inject},
    contracts::auth::Authenticatable,
    contracts::container::BindingResolutionError,
    contracts::{routing::Handler, support::Responsable},
    http::{HttpError, HttpFuture, RedirectResponse, Request, Response},
    support::facades::current_container,
    support::{Collection, Fluent, Stringable},
    validation::{Query, QueryInput, ValidRequest, ValidatesRequest},
};

use super::{
    Bound, HandlerId, IntoRouteHandler, Params, RouteModel, bound::RouteModelLookup,
    params::MatchedParameters,
};

#[doc(hidden)]
pub struct AdaptedResponse;

#[doc(hidden)]
pub struct InjectedResponse;

#[doc(hidden)]
pub struct BodyResponse;

#[doc(hidden)]
pub struct ValidRequestResponse;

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
impl<T: Serialize + Send> DirectOutput for crate::http::Json<T> {}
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

struct InjectedOutputHandler<F, Services>(F, PhantomData<fn() -> Services>);

struct RouteDependencies {
    container: Option<Arc<Container>>,
    parameters: Option<MatchedParameters>,
    models: Option<RouteModelLookup>,
    query: Option<Value>,
}

impl RouteDependencies {
    fn capture(
        request: &Request,
        parameters: bool,
        query: bool,
        models: bool,
    ) -> Result<Self, HttpError> {
        let parameters = parameters
            .then(|| request.extensions().get::<MatchedParameters>().cloned())
            .flatten();
        let query = query.then(|| request.query(None)).transpose()?.flatten();
        Ok(Self {
            container: None,
            parameters,
            query,
            models: if models {
                Some(RouteModelLookup::from_parts(request.parts())?.clone())
            } else {
                None
            },
        })
    }
}

trait RouteDependency: Send + Sized + 'static {
    const NEEDS_CONTAINER: bool = false;
    const NEEDS_PARAMETERS: bool = false;
    const NEEDS_QUERY: bool = false;
    const NEEDS_MODELS: bool = false;

    fn resolve(
        dependencies: &RouteDependencies,
    ) -> impl Future<Output = Result<Self, HttpError>> + Send;
}

async fn resolve_service<T: __ServiceDependency>(
    dependencies: &RouteDependencies,
) -> Result<T, HttpError> {
    let container = dependencies
        .container
        .as_deref()
        .ok_or(BindingResolutionError::FacadeNotSet)?;
    Ok(T::resolve(container).await?)
}

impl<T: ?Sized + Send + Sync + 'static> RouteDependency for Inject<T> {
    const NEEDS_CONTAINER: bool = true;

    async fn resolve(dependencies: &RouteDependencies) -> Result<Self, HttpError> {
        resolve_service(dependencies).await
    }
}

impl<T: ConfigSection> RouteDependency for Section<T> {
    const NEEDS_CONTAINER: bool = true;

    async fn resolve(dependencies: &RouteDependencies) -> Result<Self, HttpError> {
        resolve_service(dependencies).await
    }
}

impl<T: DeserializeOwned + Send + 'static> RouteDependency for Params<T> {
    const NEEDS_PARAMETERS: bool = true;

    async fn resolve(dependencies: &RouteDependencies) -> Result<Self, HttpError> {
        Self::extract_matched(dependencies.parameters.as_ref())
    }
}

impl<T: RouteModel> RouteDependency for Bound<T> {
    const NEEDS_MODELS: bool = true;

    async fn resolve(dependencies: &RouteDependencies) -> Result<Self, HttpError> {
        let models = dependencies
            .models
            .as_ref()
            .ok_or_else(|| super::params::parameter_error("处理器未获得路由模型上下文"))?;
        models.find(T::PARAMETER).await.map(Self)
    }
}

impl<T: QueryInput + Send + 'static> RouteDependency for Query<T> {
    const NEEDS_QUERY: bool = true;

    async fn resolve(dependencies: &RouteDependencies) -> Result<Self, HttpError> {
        Self::resolve(dependencies.query.clone().unwrap_or_default()).await
    }
}

impl<U: Authenticatable + Clone> RouteDependency for Authenticated<U> {
    async fn resolve(_: &RouteDependencies) -> Result<Self, HttpError> {
        Self::resolve().await
    }
}

impl<U: MustVerifyEmail + Authenticatable> RouteDependency for EmailVerification<U> {
    async fn resolve(_: &RouteDependencies) -> Result<Self, HttpError> {
        Self::current()
    }
}

impl<U: Authenticatable + Clone> RouteDependency for Auth<U> {
    async fn resolve(_: &RouteDependencies) -> Result<Self, HttpError> {
        Self::current()
    }
}

#[cfg(feature = "inertia")]
impl RouteDependency for crate::inertia::Inertia {
    async fn resolve(_: &RouteDependencies) -> Result<Self, HttpError> {
        Self::current()
    }
}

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
                    let mut dependencies = RouteDependencies::capture(
                        request, $($service::NEEDS_PARAMETERS)||+, $($service::NEEDS_QUERY)||+, $($service::NEEDS_MODELS)||+,
                    )?;
                    let output = request.with_container(async {
                        if $($service::NEEDS_CONTAINER)||+ {
                            dependencies.container = current_container();
                        }
                        let result = (self.0)($($service::resolve(&dependencies).await?),+).await;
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

struct BodyOutputHandler<F, Arguments>(F, PhantomData<fn() -> Arguments>);
struct ValidRequestOutputHandler<F, Arguments>(F, PhantomData<fn() -> Arguments>);

trait BodyArgument: Send + Sized + 'static {
    const VALIDATES: bool = false;

    fn resolve(request: &mut Request) -> impl Future<Output = Result<Self, HttpError>> + Send;
}

impl<T: DeserializeOwned + Send + 'static> BodyArgument for crate::http::Json<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        Self::from_body(request).await
    }
}

impl<T: DeserializeOwned + crate::validation::ValidatesRequest + Send + 'static> BodyArgument
    for crate::validation::Valid<T>
{
    const VALIDATES: bool = true;

    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        request.validate_input().await.map(Self)
    }
}

macro_rules! body_handlers {
    ($(($($part:ident : $arg:ident),*)),+ $(,)?) => {$(
        impl<Action, Fut, T, Body, $($part,)*>
            IntoRouteHandler<(BodyResponse, ($($part,)* Body,), Fut, T)> for Action
        where
            Action: Fn($($part,)* Body) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = T> + Send,
            T: Output,
            Body: BodyArgument,
            $($part: RouteDependency,)*
        {
            fn routing_identity(&self) -> Option<HandlerId> {
                Some(HandlerId::of_type::<Self>())
            }

            fn into_route_handler(self) -> Arc<dyn Handler> {
                Arc::new(BodyOutputHandler::<Action, ($($part,)* Body,)>(self, PhantomData))
            }
        }

        impl<Action, Fut, T, Body, $($part,)*> Handler
            for BodyOutputHandler<Action, ($($part,)* Body,)>
        where
            Action: Fn($($part,)* Body) -> Fut + Send + Sync,
            Fut: Future<Output = T> + Send,
            T: Output,
            Body: BodyArgument,
            $($part: RouteDependency,)*
        {
            fn handle<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    body_handlers!(@resolve request; $($part : $arg),*);
                    let body = Body::resolve(request).await?;
                    let output = request.with_container(async {
                        (self.0)($($arg,)* body).await
                    }).await;
                    output.respond(request).await
                })
            }

            fn handle_precognitive<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                if Body::VALIDATES {
                    self.handle(request)
                } else {
                    Box::pin(async { Ok(crate::foundation::Precognition::success()) })
                }
            }
        }

        impl<Action, Input, T, $($part,)*>
            IntoRouteHandler<(ValidRequestResponse, ($($part,)* Input,), T)> for Action
        where
            Action: for<'r> Fn($($part,)* ValidRequest<'r, Input>) -> HttpFuture<'r, T>
                + Send + Sync + 'static,
            Input: DeserializeOwned + ValidatesRequest + Send + 'static,
            T: Output,
            $($part: RouteDependency,)*
        {
            fn routing_identity(&self) -> Option<HandlerId> {
                Some(HandlerId::of_type::<Self>())
            }

            fn into_route_handler(self) -> Arc<dyn Handler> {
                Arc::new(ValidRequestOutputHandler::<Action, ($($part,)* Input,)>(self, PhantomData))
            }
        }

        impl<Action, Input, T, $($part,)*> Handler
            for ValidRequestOutputHandler<Action, ($($part,)* Input,)>
        where
            Action: for<'r> Fn($($part,)* ValidRequest<'r, Input>) -> HttpFuture<'r, T>
                + Send + Sync,
            Input: DeserializeOwned + ValidatesRequest + Send + 'static,
            T: Output,
            $($part: RouteDependency,)*
        {
            fn handle<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    body_handlers!(@resolve request; $($part : $arg),*);
                    let input = ValidRequest::from_request(request).await?;
                    let output = (self.0)($($arg,)* input).await;
                    output.respond(request).await
                })
            }

            fn handle_precognitive<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                self.handle(request)
            }
        }
    )+};
    (@resolve $request:ident;) => {};
    (@resolve $request:ident; $($part:ident : $arg:ident),+) => {
        let mut dependencies = RouteDependencies::capture(
            $request, $($part::NEEDS_PARAMETERS)||+, $($part::NEEDS_QUERY)||+, $($part::NEEDS_MODELS)||+,
        )?;
        let ($($arg,)+) = $request.with_container(async {
            if $($part::NEEDS_CONTAINER)||+ {
                dependencies.container = current_container();
            }
            Ok::<_, HttpError>(($($part::resolve(&dependencies).await?,)+))
        }).await?;
    };
}

body_handlers!(
    (),
    (A: a),
    (A: a, B: b),
    (A: a, B: b, C: c),
    (A: a, B: b, C: c, D: d),
    (A: a, B: b, C: c, D: d, E: e),
    (A: a, B: b, C: c, D: d, E: e, F: f),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l, M: m),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l, M: m, N: n),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l, M: m, N: n, O: o),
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
