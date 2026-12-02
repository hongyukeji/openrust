use std::{future::Future, marker::PhantomData, sync::Arc};

use crate::{
    container::{__ServiceDependency as _, Inject},
    contracts::container::BindingResolutionError,
    contracts::{routing::Handler, support::Responsable},
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::current_container,
};

use super::{HandlerId, IntoRouteHandler};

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
    fn routing_identity(&self) -> Option<HandlerId> {
        Some(HandlerId::of_type::<Self>())
    }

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

struct InjectedFormRequestHandler<H, Arguments> {
    action: H,
    arguments: PhantomData<fn() -> Arguments>,
}

macro_rules! form_with_services {
    (@positions [$($before:ident: $left:ident),*] [$($after:ident: $right:ident),*]) => {
        impl<H, F, Fut, T, $($before,)* $($after,)*>
            IntoRouteHandler<($(Inject<$before>,)* ValidatedFormRequest<F>, $(Inject<$after>,)* Fut)> for H
        where
            H: Fn($(Inject<$before>,)* ValidatedFormRequest<F>, $(Inject<$after>),*)
                -> Fut + Send + Sync + 'static,
            F: FormRequest + Default + 'static,
            Fut: Future<Output = Result<T, HttpError>> + Send,
            T: Responsable,
            $($before: ?Sized + Send + Sync + 'static,)*
            $($after: ?Sized + Send + Sync + 'static,)*
        {
            fn routing_identity(&self) -> Option<HandlerId> {
                Some(HandlerId::of_type::<Self>())
            }

            fn into_route_handler(self) -> Arc<dyn Handler> {
                Arc::new(InjectedFormRequestHandler {
                    action: move |form, $($left,)* $($right,)*| self($($left,)* form, $($right),*),
                    arguments: PhantomData,
                })
            }
        }
    };
    (@split [$($before:ident: $left:ident),*] [$next:ident: $name:ident $(, $after:ident: $right:ident)*]) => {
        form_with_services!(@positions [$($before: $left),*] [$next: $name $(, $after: $right)*]);
        form_with_services!(@split [$($before: $left,)* $next: $name] [$($after: $right),*]);
    };
    (@split [$($before:ident: $left:ident),*] []) => {
        form_with_services!(@positions [$($before: $left),*] []);
    };
    ($(($($service:ident: $name:ident),+)),+ $(,)?) => {$(
        form_with_services!(@split [] [$($service: $name),+]);

        impl<H, F, Fut, T, $($service),+> Handler
            for InjectedFormRequestHandler<H, (ValidatedFormRequest<F>, $(Inject<$service>,)+)>
        where
            H: Fn(ValidatedFormRequest<F>, $(Inject<$service>),+) -> Fut + Send + Sync,
            F: FormRequest + Default + 'static,
            Fut: Future<Output = Result<T, HttpError>> + Send,
            T: Responsable,
            $($service: ?Sized + Send + Sync + 'static),+
        {
            fn handle<'a>(
                &'a self,
                request: &'a mut Request,
            ) -> HttpFuture<'a, Result<Response, HttpError>> {
                Box::pin(async {
                    let form = ValidatedFormRequest::resolve(request).await?;
                    crate::foundation::Precognition::abort(request)?;
                    let output = request.with_container(async {
                        let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
                        $(let $name = Inject::<$service>::resolve(&container).await?;)+
                        (self.action)(form, $($name),+).await
                    }).await?;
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
    )+};
}

form_with_services!(
    (S1: service1),
    (S1: service1, S2: service2),
    (S1: service1, S2: service2, S3: service3),
    (S1: service1, S2: service2, S3: service3, S4: service4),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10, S11: service11),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10, S11: service11, S12: service12),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10, S11: service11, S12: service12, S13: service13),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10, S11: service11, S12: service12, S13: service13, S14: service14),
    (S1: service1, S2: service2, S3: service3, S4: service4, S5: service5, S6: service6, S7: service7, S8: service8, S9: service9, S10: service10, S11: service11, S12: service12, S13: service13, S14: service14, S15: service15),
);
