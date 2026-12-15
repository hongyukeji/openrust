//! 在本应用的执行作用域内启动 Tokio 任务。

pub(crate) mod ticks;
pub use ticks::{Tick, Ticks};

use std::{
    fmt,
    future::{Future, IntoFuture},
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Duration,
};

use futures_util::{StreamExt, stream::FuturesUnordered};
use tokio::task::JoinHandle;
pub use tokio::{join, select, try_join};
use tokio_util::task::task_tracker::TaskTrackerToken;
use tracing::Instrument as _;

use crate::{
    container::{Container, ScopeLease, ScopeSnapshot},
    http::request_context::StreamRequestScope,
    localization::LocaleSnapshot,
    log::context::Origin,
    support::facades::{self, CloseContext, ContextSnapshot},
    view::{ViewValue, middleware as views},
};

/// 在当前任务中并发处理集合，按输入顺序返回结果。首个错误取消其余操作。
#[track_caller]
pub fn map<I, T, R, E, F, Fut>(
    items: I,
    limit: usize,
    mut operation: F,
) -> impl Future<Output = std::result::Result<Vec<R>, E>>
where
    I: IntoIterator<Item = T>,
    F: FnMut(T) -> Fut,
    Fut: Future<Output = std::result::Result<R, E>>,
{
    assert!(limit > 0, "task::map 的并发限制必须至少为 1");
    async move {
        async fn indexed<F: Future>(index: usize, future: F) -> (usize, F::Output) {
            (index, future.await)
        }
        let mut items = items.into_iter().enumerate();
        let mut running = FuturesUnordered::new();
        let mut results = Vec::new();
        for (index, item) in items.by_ref().take(limit) {
            results.push(None);
            running.push(indexed(index, operation(item)));
        }
        while let Some((index, outcome)) = running.next().await {
            results[index] = Some(outcome?);
            if let Some((index, item)) = items.next() {
                results.push(None);
                running.push(indexed(index, operation(item)));
            }
        }
        Ok(results
            .into_iter()
            .map(|value| value.expect("所有已启动任务均已完成"))
            .collect())
    }
}

pub(super) fn exact_duration(amount: impl Into<crate::time::ZonedDateTimeArithmetic>) -> Duration {
    let now = crate::time::Timestamp::now().to_zoned(crate::time::tz::TimeZone::UTC);
    let Ok(later) = now.checked_add(amount) else {
        return Duration::MAX;
    };
    Duration::try_from(later.timestamp().duration_since(now.timestamp())).unwrap_or(Duration::ZERO)
}

/// 在指定时间内等待任意可 await 的值，超时取消仍在运行的 Future。
pub fn timeout<F: IntoFuture>(
    limit: impl Into<crate::time::ZonedDateTimeArithmetic>,
    future: F,
) -> impl Future<Output = crate::Result<F::Output>> {
    let limit = exact_duration(limit);
    let operation = tokio::time::timeout(limit, future);
    async move {
        operation
            .await
            .map_err(|_| crate::Error::new(504, TimedOut { limit }))
    }
}

/// 非阻塞等待指定时长。
pub fn sleep(
    amount: impl Into<crate::time::ZonedDateTimeArithmetic>,
) -> impl Future<Output = ()> + Send + Sync + 'static {
    tokio::time::sleep(exact_duration(amount))
}

/// 调用超过时间限制时返回的 504 错误。
#[derive(Debug)]
pub struct TimedOut {
    limit: Duration,
}

impl TimedOut {
    pub fn limit(&self) -> crate::time::ExactDuration {
        self.limit.into()
    }
}

impl fmt::Display for TimedOut {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "操作未在 {:?} 内完成", self.limit)
    }
}

impl std::error::Error for TimedOut {}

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

/// 启动由应用关停流程等待的后台工作，并报告执行错误和 panic。
#[track_caller]
pub fn background(
    future: impl Future<Output = crate::Result<()>> + Send + 'static,
) -> crate::Result<()> {
    use crate::contracts::container::Container as _;
    let owner = facades::current_container().expect("task::background 需要活动的应用作用域");
    let scope = CapturedScope::capture()
        .expect("task::background 需要活动的应用作用域")
        .without_transactions();
    let tasks = owner.make::<crate::foundation::background::BackgroundTasks>()?;
    let runtime = tokio::runtime::Handle::try_current()
        .map_err(|_| crate::fail("后台任务需要 Tokio 运行时"))?;
    let work = tasks
        .admit(false)
        .ok_or_else(|| crate::abort_with(503, "应用正在关闭，无法启动后台任务"))?;
    run_background(
        scope,
        runtime,
        tasks,
        work,
        tracing::Span::current(),
        future,
    );
    Ok(())
}

pub(crate) fn run_background(
    scope: CapturedScope,
    runtime: tokio::runtime::Handle,
    tasks: Arc<crate::foundation::background::BackgroundTasks>,
    work: TaskTrackerToken,
    span: tracing::Span,
    future: impl Future<Output = crate::Result<()>> + Send + 'static,
) {
    runtime.spawn(
        async move {
            tasks
                .run(
                    work,
                    scope.bind(async move {
                        let debug = facades::Config::get("app.debug").ok().flatten()
                            == Some(serde_json::Value::Bool(true));
                        match crate::errors::panic::catch(debug, future).await {
                            Ok(Ok(())) => {}
                            Ok(Err(error)) => {
                                crate::foundation::exceptions::report_async(error).await
                            }
                            Err(panic) => {
                                crate::foundation::exceptions::report_async(panic.into_error())
                                    .await
                            }
                        }
                    }),
                )
                .await;
        }
        .instrument(span),
    );
}

tokio::task_local! {
    static COMMAND_SPAN: (Option<Arc<()>>, tracing::Span);
}

pub(crate) async fn with_command_span<F: Future>(span: tracing::Span, future: F) -> F::Output {
    COMMAND_SPAN
        .scope((facades::context_identity(), span), future)
        .await
}

/// 任务和流式响应持有原执行作用域，直至停止使用。
pub(crate) struct CapturedScope {
    pub(crate) command_span: tracing::Span,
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
        let command_span = COMMAND_SPAN
            .try_with(|(owner, span)| {
                let current = facades::context_identity()?;
                Arc::ptr_eq(owner.as_ref()?, &current).then(|| span.clone())
            })
            .ok()
            .flatten()
            .unwrap_or_else(tracing::Span::none);
        Some(Self {
            command_span,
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
                let command = (facades::context_identity(), self.command_span.clone());
                COMMAND_SPAN.sync_scope(command, || {
                    self.container.run(|| {
                        self.request.run(|| {
                            self.locale.clone().run(|| {
                                views::render_scope(self.errors.clone(), || match &self.origin {
                                    Some(origin) => origin.run(&self.owner, operation),
                                    None => Origin::run_without(operation),
                                })
                            })
                        })
                    })
                })
            })
        })
    }

    pub(crate) fn bind<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        Arc::new(self).bind_shared(future)
    }

    pub(crate) fn is_current_request(&self) -> bool {
        self.request.is_current_request()
    }

    pub(crate) fn is_request(&self) -> bool {
        self.request.is_request()
    }

    pub(crate) fn bind_shared<F: Future>(
        self: Arc<Self>,
        future: F,
    ) -> impl Future<Output = F::Output> {
        ScopedFuture {
            scope: self,
            future: Some(Box::pin(future)),
        }
    }
}

struct ScopedFuture<F> {
    scope: Arc<CapturedScope>,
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
