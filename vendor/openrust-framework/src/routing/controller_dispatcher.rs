use std::{any::type_name, io, sync::Arc};

use crate::{
    container::Container,
    contracts::{container::Container as _, routing::Handler, support::Responsable},
    foundation::http::{FormRequest, ValidatedFormRequest},
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::current_container,
};

pub(super) type Action<C, T = Response> =
    for<'a> fn(&'a C, &'a mut Request) -> HttpFuture<'a, Result<T, HttpError>>;

/// 可仅通过控制器类型注册的单动作控制器。
pub trait InvokableController {
    type Output: Responsable + 'static;

    fn invoke<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Self::Output, HttpError>>;
}

type Dispatch<C, T> =
    dyn for<'a> Fn(&'a C, &'a mut Request) -> HttpFuture<'a, Result<T, HttpError>> + Send + Sync;

type DependencyAction<C, D, T> =
    for<'a> fn(&'a C, &'a mut Request, Arc<D>) -> HttpFuture<'a, Result<T, HttpError>>;
pub(super) type DependenciesAction<C, D, T> =
    for<'a> fn(&'a C, &'a mut Request, D) -> HttpFuture<'a, Result<T, HttpError>>;

/// 控制器动作从应用容器解析的服务，可组合为元组。
pub trait ControllerDependencies: Sized + Send + 'static {
    fn resolve(container: &Container) -> HttpFuture<'_, Result<Self, HttpError>>;
}

impl<D: ?Sized + Send + Sync + 'static> ControllerDependencies for Arc<D> {
    fn resolve(container: &Container) -> HttpFuture<'_, Result<Self, HttpError>> {
        Box::pin(async move { Ok(container.make_async::<D>().await?) })
    }
}

macro_rules! impl_controller_dependencies {
    ($($service:ident),+ $(,)?) => {
        impl<$($service: ControllerDependencies),+> ControllerDependencies for ($($service,)+) {
            fn resolve(container: &Container) -> HttpFuture<'_, Result<Self, HttpError>> {
                Box::pin(async move { Ok(($($service::resolve(container).await?,)+)) })
            }
        }
    };
}

impl_controller_dependencies!(A, B);
impl_controller_dependencies!(A, B, C);
impl_controller_dependencies!(A, B, C, D);
impl_controller_dependencies!(A, B, C, D, E);
impl_controller_dependencies!(A, B, C, D, E, F);
impl_controller_dependencies!(A, B, C, D, E, F, G);
impl_controller_dependencies!(A, B, C, D, E, F, G, H);

use super::{
    HasMiddleware, MiddlewareEntry,
    controller_middleware::{ActionMiddleware, for_action},
};

/// Dispatches a typed controller action through the current application's container.
pub struct ControllerDispatcher<C, T = Response> {
    action: Box<Dispatch<C, T>>,
    form_request: bool,
    middleware: ActionMiddleware,
    action_name: Option<&'static str>,
}

impl<C: 'static, T: 'static> ControllerDispatcher<C, T> {
    pub fn new(action: Action<C, T>) -> Self {
        Self {
            action: Box::new(action),
            form_request: false,
            middleware: ActionMiddleware::default(),
            action_name: None,
        }
    }

    /// 为指定动作加载控制器的静态中间件声明。
    pub fn with_middleware(mut self, action: &str) -> Self
    where
        C: HasMiddleware,
    {
        self.middleware = for_action(C::middleware(), action);
        self
    }
}

impl<C: InvokableController + 'static> ControllerDispatcher<C> {
    pub fn invokable() -> ControllerDispatcher<C, C::Output> {
        let mut dispatcher = ControllerDispatcher::new(C::invoke);
        dispatcher.action_name = Some(type_name::<C>());
        dispatcher
    }
}

pub(super) type FormAction<C, F, T = Response> = for<'a> fn(
    &'a C,
    &'a mut Request,
    ValidatedFormRequest<F>,
)
    -> HttpFuture<'a, Result<T, HttpError>>;

impl<C: Sync + 'static, T: Send + 'static> ControllerDispatcher<C, T> {
    /// 在请求作用域解析动作声明的依赖。
    pub fn with_dependency<D: ?Sized + Send + Sync + 'static>(
        action: DependencyAction<C, D, T>,
    ) -> Self {
        Self::resolve_dependencies(action)
    }

    /// 按元组顺序在当前请求作用域解析服务，首个解析错误终止动作调用。
    pub fn with_dependencies<D: ControllerDependencies>(
        action: DependenciesAction<C, D, T>,
    ) -> Self {
        Self::resolve_dependencies(action)
    }

    fn resolve_dependencies<D: ControllerDependencies>(
        action: DependenciesAction<C, D, T>,
    ) -> Self {
        Self {
            action: Box::new(move |controller, request| {
                Box::pin(async move {
                    let container = controller_container()?;
                    let dependency = request.with_container(D::resolve(&container)).await?;
                    action(controller, request, dependency).await
                })
            }),
            form_request: false,
            middleware: ActionMiddleware::default(),
            action_name: None,
        }
    }

    /// 不注入可变请求的控制器动作自动借出当前请求，供门面与服务使用。
    pub fn without_request(
        action: for<'a> fn(&'a C) -> HttpFuture<'a, Result<T, HttpError>>,
    ) -> Self {
        Self {
            action: Box::new(move |controller, request| {
                Box::pin(async move {
                    request
                        .with_container(async { action(controller).await })
                        .await
                })
            }),
            form_request: false,
            middleware: ActionMiddleware::default(),
            action_name: None,
        }
    }

    pub fn with_form_request<F: FormRequest + Default + 'static>(
        action: FormAction<C, F, T>,
    ) -> Self {
        Self {
            action: Box::new(move |controller, request| {
                Box::pin(async move {
                    let form = ValidatedFormRequest::resolve(request).await?;
                    crate::foundation::Precognition::abort(request)?;
                    action(controller, request, form).await
                })
            }),
            form_request: true,
            middleware: ActionMiddleware::default(),
            action_name: None,
        }
    }
}

impl<C: Send + Sync + 'static, T: Responsable + 'static> Handler for ControllerDispatcher<C, T> {
    fn controller_action(&self) -> Option<&str> {
        self.action_name
    }

    fn controller_middleware(&self) -> &[MiddlewareEntry] {
        &self.middleware.entries
    }

    fn controller_middleware_exclusions(&self) -> &[String] {
        &self.middleware.exclusions
    }

    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let container = controller_container()?;
            let controller = request.with_container(container.make_async::<C>()).await?;
            if !self.form_request {
                crate::foundation::Precognition::abort(request)?;
            }
            (self.action)(&controller, request)
                .await?
                .to_response(request)
                .await
        })
    }

    fn handle_precognitive<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        self.handle(request)
    }
}

fn controller_container() -> Result<Arc<Container>, HttpError> {
    current_container().ok_or_else(|| HttpError::Internal {
        source: Box::new(io::Error::other(
            "Controller dispatch requires an application scope.",
        )),
    })
}
