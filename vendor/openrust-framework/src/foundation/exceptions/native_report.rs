use std::{
    convert::Infallible,
    io::{self, Write as _},
    task::{Context, Waker},
};

use crate::{
    Error,
    concurrency::DeferredCallbacks,
    contracts::debug::{Exception, ExceptionHandler, SharedException},
    http::HttpFuture,
    log::context::Context as LogContext,
    support::facades::{Facade as _, current_container},
    testing::ExceptionHandlerFake,
};

use super::{Exceptions, Handler};
use std::sync::Arc;

tokio::task_local! {
    static STARTING_REPORT: ();
}

pub(super) fn starting_report() -> bool {
    STARTING_REPORT.try_with(|_| ()).is_ok()
}

/// 报告可恢复的错误，并继续当前调用流程。
#[track_caller]
pub fn report(error: impl Into<Error>) {
    let error = error.into();
    let (Ok(handler), Some(container)) = (Exceptions::get_facade_root(), current_container())
    else {
        fallback(&error);
        return;
    };

    let service = handler.as_ref() as &dyn std::any::Any;
    let immediate = service.is::<Handler>()
        || service
            .downcast_ref::<ExceptionHandlerFake>()
            .is_some_and(|fake| (fake.handler().as_ref() as &dyn std::any::Any).is::<Handler>());
    let mut future: HttpFuture<'static, ()> = Box::pin(report_with(handler, error.clone()));
    // 标准报告在当前调用中完成。异步限流挂起后交给应用已有的生命周期继续执行。
    if immediate
        && STARTING_REPORT.sync_scope((), || {
            future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_ready()
        })
    {
        return;
    }
    let context = LogContext::repository()
        .ok()
        .map(|context| (context.all(), context.all_hidden()));
    let future = async move {
        match (context, LogContext::repository()) {
            (Some((data, hidden)), Ok(repository)) => repository.scope(future, data, hidden).await,
            _ => future.await,
        }
        Ok::<_, Infallible>(())
    };
    if DeferredCallbacks::is_active() {
        if let Ok(deferred) = crate::concurrency::enqueue_deferred(Box::pin(future)) {
            let _ = deferred.always();
        }
    } else if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(crate::support::facades::scope(container, future));
    } else {
        fallback(&error);
    }
}

pub(crate) async fn report_async(error: Error) {
    match Exceptions::get_facade_root() {
        Ok(handler) => report_with(handler, error).await,
        Err(_) => fallback(&error),
    }
}

async fn report_with(handler: Arc<dyn ExceptionHandler>, error: Error) {
    let exception = SharedException::application(error.clone());
    let handler = if let Some(fake) =
        (handler.as_ref() as &dyn std::any::Any).downcast_ref::<ExceptionHandlerFake>()
    {
        if fake.capture_application_report(&exception).await {
            return;
        }
        fake.handler()
    } else {
        handler
    };
    let result = match (handler.as_ref() as &dyn std::any::Any).downcast_ref::<Handler>() {
        Some(standard) => standard.report_application(&exception).await,
        None => handler.report(&Exception::Error(&exception)).await,
    };
    if result.is_err() {
        fallback(&error);
    }
}

fn fallback(error: &Error) {
    let _ = writeln!(io::stderr().lock(), "异常报告 {error}");
}
