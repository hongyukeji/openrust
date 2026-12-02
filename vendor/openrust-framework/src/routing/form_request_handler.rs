use std::{future::Future, marker::PhantomData, sync::Arc};

use crate::{
    container::{__ServiceDependency as _, Inject},
    contracts::container::BindingResolutionError,
    contracts::{routing::Handler, support::Responsable},
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::current_container,
};

use super::IntoRouteHandler;

struct FormRequestHandler<H, F> {
    action: H,
    form: PhantomData<fn() -> F>,
}

impl<H, F, Fut, T> IntoRouteHandler<(ValidatedFormRequest<F>, Fut)> for H
where
    H: Fn(ValidatedFormRequest<F>) -> Fut + Send + Sync + 'static,
    F: FormRequest + Default + 'static,
    Fut: Future<Output = Result<T, HttpError>> + Send,
    T: Responsable,
{
    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(FormRequestHandler {
            action: self,
            form: PhantomData,
        })
    }
}

impl<H, F, Fut, T> Handler for FormRequestHandler<H, F>
where
    H: Fn(ValidatedFormRequest<F>) -> Fut + Send + Sync,
    F: FormRequest + Default + 'static,
    Fut: Future<Output = Result<T, HttpError>> + Send,
    T: Responsable,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async {
            let form = ValidatedFormRequest::resolve(request).await?;
            crate::foundation::Precognition::abort(request)?;
            (self.action)(form).await?.to_response(request).await
        })
    }

    fn handle_precognitive<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        self.handle(request)
    }
}

struct InjectedFormRequestHandler<H, F, S: ?Sized> {
    action: H,
    arguments: PhantomData<fn() -> (ValidatedFormRequest<F>, Inject<S>)>,
}

impl<H, F, S, Fut, T> IntoRouteHandler<(ValidatedFormRequest<F>, Inject<S>, Fut)> for H
where
    H: Fn(ValidatedFormRequest<F>, Inject<S>) -> Fut + Send + Sync + 'static,
    F: FormRequest + Default + 'static,
    S: ?Sized + Send + Sync + 'static,
    Fut: Future<Output = Result<T, HttpError>> + Send,
    T: Responsable,
{
    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(InjectedFormRequestHandler {
            action: self,
            arguments: PhantomData,
        })
    }
}

impl<H, F, S, Fut, T> IntoRouteHandler<(Inject<S>, ValidatedFormRequest<F>, Fut)> for H
where
    H: Fn(Inject<S>, ValidatedFormRequest<F>) -> Fut + Send + Sync + 'static,
    F: FormRequest + Default + 'static,
    S: ?Sized + Send + Sync + 'static,
    Fut: Future<Output = Result<T, HttpError>> + Send,
    T: Responsable,
{
    fn into_route_handler(self) -> Arc<dyn Handler> {
        Arc::new(InjectedFormRequestHandler {
            action: move |form, service| self(service, form),
            arguments: PhantomData,
        })
    }
}

impl<H, F, S, Fut, T> Handler for InjectedFormRequestHandler<H, F, S>
where
    H: Fn(ValidatedFormRequest<F>, Inject<S>) -> Fut + Send + Sync,
    F: FormRequest + Default + 'static,
    S: ?Sized + Send + Sync + 'static,
    Fut: Future<Output = Result<T, HttpError>> + Send,
    T: Responsable,
{
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async {
            let form = ValidatedFormRequest::resolve(request).await?;
            crate::foundation::Precognition::abort(request)?;
            let output = request
                .with_container(async {
                    let container =
                        current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
                    let service = Inject::resolve(&container).await?;
                    (self.action)(form, service).await
                })
                .await?;
            output.to_response(request).await
        })
    }

    fn handle_precognitive<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        self.handle(request)
    }
}
