use std::{borrow::Cow, error::Error as StdError, fmt, sync::Arc};

use crate::{
    Error,
    container::Container,
    contracts::{
        container::{BindingResolutionError, Container as _},
        debug::{Exception, ExceptionHandler},
    },
    foundation::configuration::{Exceptions, ReportDecision},
    http::{HttpError, IntoResponse, IntoStatusCode, Request, Response, StatusCode},
};

#[derive(Clone, Copy)]
pub(crate) enum ErrorOrigin {
    Package,
    Application,
}

/// 声明应用和服务提供者的原生异常回调。
#[derive(Clone, Default)]
pub struct Errors(Exceptions);

impl Errors {
    /// 配置错误类型的默认 HTTP 状态。创建错误时显式设置的状态优先。
    #[track_caller]
    pub fn status<E: StdError + Send + Sync + 'static>(
        &mut self,
        status: impl IntoStatusCode,
    ) -> &mut Self {
        self.0.status::<E>(status);
        self
    }

    /// 较晚登记的渲染器优先尝试。返回 None 时继续尝试其他渲染器。
    pub fn render<E, R>(
        &mut self,
        render: impl Fn(&E, &Request, StatusCode) -> Option<R> + Send + Sync + 'static,
    ) -> &mut Self
    where
        E: StdError + Send + Sync + 'static,
        R: IntoResponse,
    {
        self.0
            .add_native_renderer(Arc::new(move |exception, request| {
                let error = exception.downcast_ref::<E>()?;
                render(error, request, status(exception)).map(IntoResponse::into_response)
            }));
        self
    }

    /// 报告匹配类型的服务端错误，并保留默认报告。
    pub fn report<E: StdError + Send + Sync + 'static>(
        &mut self,
        report: impl Fn(&E) + Send + Sync + 'static,
    ) -> &mut Self {
        self.0.add_native_reporter(Arc::new(move |exception| {
            if status(exception).is_server_error()
                && let Some(error) = exception.downcast_ref::<E>()
            {
                report(error);
            }
            ReportDecision::Continue
        }));
        self
    }

    /// 读取应用异常的原始类型、状态与上下文。
    pub fn report_all(&mut self, report: impl Fn(&Error) + Send + Sync + 'static) -> &mut Self {
        self.0.add_native_reporter(Arc::new(move |exception| {
            if status(exception).is_server_error()
                && let Some(error) = native_error(exception)
            {
                report(&error);
            }
            ReportDecision::Continue
        }));
        self
    }

    pub fn dont_report<E: StdError + Send + Sync + 'static>(&mut self) -> &mut Self {
        self.0.dont_report::<E>();
        self
    }

    pub fn dont_flash<I, S>(&mut self, fields: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.0.dont_flash(fields);
        self
    }

    /// 每个回调按注册顺序接收上一个回调返回的响应。
    pub fn respond(
        &mut self,
        respond: impl Fn(Response, &Error, &Request) -> Response + Send + Sync + 'static,
    ) -> &mut Self {
        self.0.add_native_responder(Arc::new(
            move |response, exception, request| match native_error(exception) {
                Some(error) => respond(response, &error, request),
                None => response,
            },
        ));
        self
    }

    pub(crate) fn install(
        self,
        container: &Container,
        origin: ErrorOrigin,
    ) -> Result<(), BindingResolutionError> {
        let handler = container.make::<dyn ExceptionHandler>()?;
        let mut additions = Some(self.0);
        handler.configure(&mut |errors| {
            if let Some(additions) = additions.take() {
                errors.extend_native(additions, origin);
            }
        })
    }
}

impl fmt::Debug for Errors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Errors").finish_non_exhaustive()
    }
}

fn status(exception: &Exception<'_>) -> StatusCode {
    match exception.downcast_ref::<HttpError>() {
        Some(HttpError::Internal { .. }) | None => {
            crate::errors::derived_status(exception).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
        }
        Some(error) => error.status(),
    }
}

fn native_error<'a>(exception: &'a Exception<'_>) -> Option<Cow<'a, Error>> {
    if let Some(HttpError::Application(error)) = exception.downcast_ref::<HttpError>() {
        return Some(Cow::Borrowed(error));
    }
    let shared = crate::foundation::exceptions::view_exception::shared_owner(exception)?;
    Some(Cow::Owned(Error::from_shared(
        shared,
        status(exception),
        exception.type_name(),
    )))
}
