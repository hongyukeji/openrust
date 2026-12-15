use std::{
    future::{Future, Ready, ready},
    marker::PhantomData,
    sync::Arc,
};

use serde::de::DeserializeOwned;

use crate::{
    auth::{Authenticated, EmailVerification, MustVerifyEmail, guard::Auth},
    config::{ConfigSection, Section},
    container::{__ServiceDependency, Inject},
    contracts::container::BindingResolutionError,
    contracts::{routing::Handler, support::Responsable},
    http::{FromRequest, FromRequestParts, HttpError, HttpFuture, Request, Response},
    session::Session,
    support::facades::current_container,
    validation::{BorrowedValidRequest, Query, QueryInput, ValidatesRequest},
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

#[doc(hidden)]
pub trait RouteDependency: Send + Sized + 'static {
    fn resolve(request: &mut Request) -> impl Future<Output = Result<Self, HttpError>> + Send;
}

impl<T: FromRequestParts> RouteDependency for T {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        Self::from_request_parts(request.parts_mut()).await
    }
}

async fn resolve_service<T: __ServiceDependency>(request: &mut Request) -> Result<T, HttpError> {
    request
        .with_container(async {
            let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
            Ok(T::resolve(&container).await?)
        })
        .await
}

impl<T: ?Sized + Send + Sync + 'static> RouteDependency for Inject<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        resolve_service(request).await
    }
}

impl<T: ConfigSection> RouteDependency for Section<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        resolve_service(request).await
    }
}

impl RouteDependency for Session {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        Self::extract(request).await
    }
}

impl<T: DeserializeOwned + Send + 'static> RouteDependency for Params<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        Self::extract_matched(request.extensions().get::<MatchedParameters>())
    }
}

impl<T: RouteModel> RouteDependency for Bound<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        let lookup = RouteModelLookup::from_parts(request.parts())?.clone();
        lookup.find(T::PARAMETER).await.map(Self)
    }
}

impl<T: QueryInput + Send + 'static> RouteDependency for Query<T> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        request.query_as().await.map(Self)
    }
}

impl<U: Clone + Send + Sync + 'static> RouteDependency for Authenticated<U> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        request.with_container(Self::resolve()).await
    }
}

impl<U: crate::auth::Authenticatable> RouteDependency for crate::auth::Passwords<U> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        request.with_container(Self::current()).await
    }
}

impl<U: MustVerifyEmail> RouteDependency for EmailVerification<U> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        request.with_container(async { Self::current() }).await
    }
}

impl<U: Clone + Send + Sync + 'static> RouteDependency for Auth<U> {
    async fn resolve(request: &mut Request) -> Result<Self, HttpError> {
        if request
            .extensions()
            .get::<crate::auth::AuthCache>()
            .is_some()
        {
            return Self::of(request.parts()).await;
        }
        request.with_container(async { Self::current() }).await
    }
}

#[cfg(feature = "inertia")]
impl RouteDependency for crate::inertia::Inertia {
    async fn resolve(_: &mut Request) -> Result<Self, HttpError> {
        Self::current()
    }
}

macro_rules! injected_handlers {
    ($(($($service:ident : $arg:ident),+)),+ $(,)?) => {$(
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
                    $(let $arg = $service::resolve(request).await?;)+
                    let output = request.with_container(async {
                        (self.0)($($arg),+).await
                    }).await;
                    output.respond(request).await
                })
            }
        }
    )+};
}

injected_handlers!(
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
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l, M: m, N: n, O: o, P: p),
);

struct BodyOutputHandler<F, Arguments>(F, PhantomData<fn() -> Arguments>);
struct ValidRequestOutputHandler<F, Arguments>(F, PhantomData<fn() -> Arguments>);

impl<T: DeserializeOwned + Send + 'static> FromRequest for crate::http::Json<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        Self::from_body(request).await
    }
}

impl<T: DeserializeOwned + crate::validation::ValidatesRequest + Send + 'static> FromRequest
    for crate::validation::Valid<T>
{
    const VALIDATES: bool = true;

    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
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
            Body: FromRequest,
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
            Body: FromRequest,
            $($part: RouteDependency,)*
        {
            fn handle<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    body_handlers!(@resolve request; $($part : $arg),*);
                    let body = Body::from_request(request).await?;
                    let output = request.with_container(async {
                        (self.0)($($arg,)* body).await
                    }).await;
                    request.restore_handler_session()?;
                    output.respond(request).await
                })
            }

            fn handle_precognitive<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    if Body::VALIDATES {
                        body_handlers!(@resolve request; $($part : $arg),*);
                        $(let _ = $arg;)*
                        Body::from_request(request).await?;
                    }
                    Ok(crate::foundation::Precognition::success())
                })
            }
        }

        impl<Action, Input, T, $($part,)*>
            IntoRouteHandler<(ValidRequestResponse, ($($part,)* Input,), T)> for Action
        where
            Action: for<'r> Fn($($part,)* BorrowedValidRequest<'r, Input>) -> HttpFuture<'r, T>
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
            Action: for<'r> Fn($($part,)* BorrowedValidRequest<'r, Input>) -> HttpFuture<'r, T>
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
                    let input = BorrowedValidRequest::from_request(request).await?;
                    let output = (self.0)($($arg,)* input).await;
                    output.respond(request).await
                })
            }

            fn handle_precognitive<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    body_handlers!(@resolve request; $($part : $arg),*);
                    $(let _ = $arg;)*
                    request.validate_input::<Input>().await?;
                    Ok(crate::foundation::Precognition::success())
                })
            }
        }
    )+};
    (@resolve $request:ident;) => {};
    (@resolve $request:ident; $($part:ident : $arg:ident),+) => {
        $(let $arg = $part::resolve($request).await?;)+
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

impl<F, T> Handler for F
where
    F: for<'a> Fn(&'a mut Request) -> HttpFuture<'a, T> + Send + Sync,
    T: Output,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async {
            let output = self(request).await;
            output.respond(request).await
        })
    }
}
