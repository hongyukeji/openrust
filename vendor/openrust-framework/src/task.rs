//! 在本应用的执行作用域内启动 Tokio 任务。

use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use tokio::task::JoinHandle;
use tracing::Instrument as _;

use crate::{
    container::{Container, ScopeLease, ScopeSnapshot},
    http::request_context::StreamRequestScope,
    localization::LocaleSnapshot,
    log::context::Origin,
    support::facades::{self, CloseContext, ContextSnapshot},
    view::{ViewValue, middleware as views},
};

/// 启动继承当前应用作用域和 tracing span 的异步任务。
///
/// 丢弃返回的句柄会分离任务。应用关停不会等待该任务。
///
/// # Panics
///
/// 当前无应用作用域或 Tokio 运行时时会 panic。
#[track_caller]
pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let scope = CapturedScope::capture().expect("task::spawn 需要活动的应用作用域");
    tokio::spawn(scope.bind(future).instrument(tracing::Span::current()))
}

/// 在 Tokio 阻塞线程池中运行继承当前应用作用域和 tracing span 的闭包。
///
/// 闭包开始后无法取消，应用关停不会等待该任务。
///
/// # Panics
///
/// 当前无应用作用域或 Tokio 运行时时会 panic。
#[track_caller]
pub fn spawn_blocking<F, T>(operation: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let scope = CapturedScope::capture().expect("task::spawn_blocking 需要活动的应用作用域");
    let span = tracing::Span::current();
    tokio::task::spawn_blocking(move || span.in_scope(|| scope.run(operation)))
}

/// 任务和流式响应持有原执行作用域，直至停止使用。
pub(crate) struct CapturedScope {
    owner: Arc<Container>,
    application: ContextSnapshot,
    container: ScopeSnapshot,
    request: StreamRequestScope,
    origin: Option<Origin>,
    locale: LocaleSnapshot,
    errors: Option<ViewValue>,
    transactions: Vec<crate::database::TransactionScope>,
    _application_lease: CloseContext,
    _container_lease: Option<ScopeLease>,
}

impl CapturedScope {
    pub(crate) fn without_transactions(mut self) -> Self {
        self.transactions.clear();
        self
    }

    pub(crate) fn capture() -> Option<Self> {
        let owner = facades::current_container()?;
        let application_lease = facades::retain_context()?;
        let container_lease = ScopeLease::capture(&owner);
        Some(Self {
            owner,
            application: facades::context_snapshot(),
            container: ScopeSnapshot::capture(),
            request: StreamRequestScope::capture(),
            origin: Origin::current(),
            locale: LocaleSnapshot::capture(),
            errors: views::shared_errors(),
            transactions: crate::database::capture_scope(),
            _application_lease: application_lease,
            _container_lease: container_lease,
        })
    }

    pub(crate) fn run<R>(&self, operation: impl FnOnce() -> R) -> R {
        crate::database::restore_scope(&self.transactions, || {
            self.application.run(|| {
                self.container.run(|| {
                    self.request.run(|| {
                        self.locale.clone().run(|| {
                            views::render_scope(self.errors.clone(), || match &self.origin {
                                Some(origin) => origin.run(&self.owner, operation),
                                None => operation(),
                            })
                        })
                    })
                })
            })
        })
    }

    pub(crate) fn bind<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        ScopedFuture {
            scope: self,
            future: Some(Box::pin(future)),
        }
    }
}

struct ScopedFuture<F> {
    scope: CapturedScope,
    future: Option<Pin<Box<F>>>,
}

impl<F: Future> Future for ScopedFuture<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let future = this.future.as_mut().expect("作用域 Future 仍在运行");
        this.scope.run(|| future.as_mut().poll(context))
    }
}

impl<F> Drop for ScopedFuture<F> {
    fn drop(&mut self) {
        self.scope.run(|| drop(self.future.take()));
    }
}
