//! 类型化事件与队列监听器。

pub(crate) mod fake;
pub use fake::{EventFake, fake};

use std::{fmt, future::Future, marker::PhantomData, ops::Deref, sync::Arc};

use crate::{
    Error, Result,
    queue::{Attempt, Job, JobOptions, MiddlewareGroup, Queueable},
    time::Moment,
};

#[doc(hidden)]
pub use inventory as __inventory;
/// 派生事件的实例派发入口。
///
/// ```compile_fail
/// #[derive(openrust::event::Event)]
/// #[event(at_dispatch)]
/// struct GenericEvent<T>(T);
/// ```
pub use openrust_routing_macros::Event;

/// 声明异步事件监听器，队列监听器可指定队列选项。
///
/// ```compile_fail
/// #[openrust::event::listener(queued, at_dispatch)]
/// async fn invalid(_: openrust::event::Event<String>) {}
/// ```
///
/// ```compile_fail
/// #[openrust::event::listener(queued)]
/// async fn invalid(_: String) {}
/// ```
///
/// ```compile_fail
/// #[openrust::event::listener(queued)]
/// async fn invalid(_: openrust::event::Event<String>, bad: i64) {}
/// ```
///
/// ```compile_fail
/// struct Invalid;
/// #[openrust::event::listener(queued)]
/// impl Invalid {
///     async fn handle(_: openrust::event::Event<String>) {}
///     fn debounce_id(_: &String) -> String { String::new() }
/// }
/// ```
pub use openrust_routing_macros::listener;

#[doc(hidden)]
pub struct __Registration {
    pub crate_name: &'static str,
    pub name: fn() -> &'static str,
    pub register: fn(&mut Dispatcher),
}
inventory::collect!(__Registration);

#[doc(hidden)]
pub struct __AtDispatch {
    pub type_id: fn() -> std::any::TypeId,
}
inventory::collect!(__AtDispatch);

fn runs_at_dispatch<E: Send + Sync + 'static>() -> bool {
    inventory::iter::<__AtDispatch>
        .into_iter()
        .any(|entry| (entry.type_id)() == std::any::TypeId::of::<E>())
}

/// 应用的类型化事件注册入口，和现有事件服务共享监听器。
#[derive(Clone, Default)]
pub struct Dispatcher(Arc<crate::events::Dispatcher>);

impl Dispatcher {
    pub(crate) fn for_application(
        app: &crate::Application,
    ) -> Result<Self, crate::contracts::container::BindingResolutionError> {
        use crate::contracts::container::Container as _;
        Ok(Self(app.container_handle().make()?))
    }

    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        if self.0.mark_typed_discovery(crate_name) {
            let mut entries: Vec<_> = inventory::iter::<__Registration>
                .into_iter()
                .filter(|entry| entry.crate_name == crate_name)
                .collect();
            entries.sort_unstable_by_key(|entry| (entry.name)());
            for entry in entries {
                (entry.register)(self);
            }
        }
        self
    }
    pub fn current() -> crate::events::EventResult<Self> {
        Ok(Self(crate::support::facades::Event::dispatcher()?))
    }

    pub fn listen<E, Args, H>(&mut self, listener: H) -> &mut Self
    where
        E: Send + Sync + 'static,
        H: Listener<E, Args>,
        Args: 'static,
    {
        self.register::<E, Args, H>(listener, false)
    }

    pub fn listen_at_dispatch<E, Args, H>(&mut self, listener: H) -> &mut Self
    where
        E: Send + Sync + 'static,
        H: Listener<E, Args>,
        Args: 'static,
    {
        self.register::<E, Args, H>(listener, true)
    }

    fn register<E, Args, H>(&mut self, listener: H, at_dispatch: bool) -> &mut Self
    where
        E: Send + Sync + 'static,
        H: Listener<E, Args>,
        Args: 'static,
    {
        use crate::contracts::events::Dispatcher as _;
        self.0
            .listen(
                std::any::type_name::<E>(),
                Arc::new(SyncRegistration::<E, Args, H> {
                    listener: Arc::new(listener),
                    at_dispatch,
                    marker: PhantomData,
                }),
                crate::events::Delivery::Sync,
            )
            .expect("类型化事件监听器注册失败");
        self
    }

    pub fn listen_queued<L: QueuedListener>(&self) -> crate::events::EventResult<()> {
        self.0.listen_queued::<L>()
    }

    #[doc(hidden)]
    pub fn __listen_queued<L: QueuedListener>(&mut self) -> &mut Self {
        self.0
            .register_queued_event::<L>()
            .expect("类型化队列监听器注册失败");
        self
    }
}

/// 事件监听函数的依赖注入与返回值契约。
pub trait Listener<E, Args>: Send + Sync + 'static {
    fn call(&self, event: Event<E>) -> impl Future<Output = Result<()>> + Send;
}

macro_rules! listener {
    ($($arg:ident),*) => {
        impl<E, H, F, R, $($arg,)*> Listener<E, ($($arg,)*)> for H
        where E: Send + Sync + 'static,
            H: Fn(Event<E>, $($arg),*) -> F + Send + Sync + 'static,
            F: Future<Output=R> + Send,
            R: crate::queue::__JobResult<Output=()>,
            $($arg: crate::container::__ServiceDependency + Send,)*
        {
            async fn call(&self, event: Event<E>) -> Result<()> {
                self(event, $(crate::queue::__resolve_dependency::<$arg>().await?),*).await.into_result()
            }
        }
    };
}
listener!();
listener!(A1);
listener!(A1, A2);
listener!(A1, A2, A3);
listener!(A1, A2, A3, A4);
listener!(A1, A2, A3, A4, A5);
listener!(A1, A2, A3, A4, A5, A6);
listener!(A1, A2, A3, A4, A5, A6, A7);
listener!(A1, A2, A3, A4, A5, A6, A7, A8);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13);
listener!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14);
listener!(
    A1, A2, A3, A4, A5, A6, A7, A8, A9, A10, A11, A12, A13, A14, A15
);

struct SyncRegistration<E, Args, H> {
    listener: Arc<H>,
    at_dispatch: bool,
    marker: PhantomData<fn() -> (E, Args)>,
}

fn wrap_payload<E: Send + Sync + 'static>(
    event: &Arc<dyn crate::contracts::events::Event>,
) -> Option<Arc<dyn crate::contracts::events::Event>> {
    if std::any::Any::type_id(event.as_ref()) != std::any::TypeId::of::<E>() {
        return None;
    }
    let raw: Arc<dyn std::any::Any + Send + Sync> = event.clone();
    Some(Arc::new(Event::__new(raw.downcast::<E>().ok()?)))
}

impl<E, Args, H> crate::contracts::events::Listener for SyncRegistration<E, Args, H>
where
    E: Send + Sync + 'static,
    H: Listener<E, Args>,
    Args: 'static,
{
    fn wrap_payload(
        &self,
        event: &Arc<dyn crate::contracts::events::Event>,
    ) -> Option<Arc<dyn crate::contracts::events::Event>> {
        wrap_payload::<E>(event)
    }

    fn handle<'a>(
        &'a self,
        event: &'a dyn crate::contracts::events::Event,
        context: &'a mut crate::events::EventContext<'_>,
    ) -> crate::events::EventFuture<
        'a,
        crate::events::EventResult<Option<crate::events::ListenerResponse>>,
    > {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Event<E>>()
                .ok_or(crate::events::EventError::InvalidPayload)?
                .clone();
            let listener = self.listener.clone();
            let call = async move { listener.call(event).await };
            invoke_listener::<E>(context, self.at_dispatch, call).await?;
            Ok(None)
        })
    }
}

async fn invoke_listener<E: Send + Sync + 'static>(
    context: &mut crate::events::EventContext<'_>,
    at_dispatch: bool,
    call: impl Future<Output = Result<()>> + Send + 'static,
) -> crate::events::EventResult<()> {
    if at_dispatch || runs_at_dispatch::<E>() {
        call.await
            .map_err(|error| crate::events::EventError::Listener {
                source: Box::from(error),
            })
    } else if let Some(held) = &mut context.held_listeners {
        held.push(Box::pin(call));
        Ok(())
    } else if let Some(transaction) = context.active_transaction() {
        crate::events::defer(transaction, async move {
            call.await
                .map_err(|error| crate::events::EventError::Listener {
                    source: Box::from(error),
                })
        })
    } else {
        after_commit(call).await
    }
}

async fn after_commit(
    call: impl Future<Output = Result<()>> + Send + 'static,
) -> crate::events::EventResult<()> {
    if crate::database::Db::has_active_transaction()
        .map_err(crate::events::EventError::Transaction)?
    {
        crate::database::Db::after_commit(move || async move {
            call.await
                .map_err(|error| crate::database::DatabaseError::AfterCommit {
                    source: Box::from(error),
                })
        })
        .await
        .map_err(crate::events::EventError::Transaction)
    } else {
        call.await
            .map_err(|error| crate::events::EventError::Listener {
                source: Box::from(error),
            })
    }
}

pub struct Event<T>(Arc<T>);

impl<T> Event<T> {
    #[doc(hidden)]
    pub const fn __new(event: Arc<T>) -> Self {
        Self(event)
    }
}

impl<T> Clone for Event<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Deref for Event<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: fmt::Debug> fmt::Debug for Event<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: Send + Sync + 'static> crate::contracts::events::Event for Event<T> {
    fn name(&self) -> &str {
        std::any::type_name::<T>()
    }
    fn type_name(&self) -> &'static str {
        std::any::type_name::<T>()
    }
}

#[track_caller]
pub fn dispatch<T: Send + Sync + 'static>(
    event: T,
) -> impl Future<Output = Result<()>> + Send + 'static {
    let caller = std::panic::Location::caller();
    async move {
        assert!(
            crate::support::facades::current_container().is_some(),
            "事件派发需要活动的应用作用域（调用位置 {caller}）"
        );
        dispatch_with_options(event, crate::broadcast::Options::default())
            .await
            .map_err(|error| error.at(caller))
    }
}

pub(crate) async fn dispatch_with_options<T: Send + Sync + 'static>(
    event: T,
    options: crate::broadcast::Options,
) -> Result<()> {
    let event = Arc::new(event);
    let dispatcher = crate::support::facades::Event::dispatcher()?;
    if !runs_at_dispatch::<T>()
        && crate::database::Db::has_active_transaction()?
        && dispatcher.typed_fakes.matching::<T>().is_some()
    {
        after_commit(Box::pin(dispatch_ready(event, options))).await?;
        return Ok(());
    }
    Box::pin(dispatch_ready(event, options)).await
}

async fn dispatch_ready<T: Send + Sync + 'static>(
    event: Arc<T>,
    options: crate::broadcast::Options,
) -> Result<()> {
    let dispatcher = crate::support::facades::Event::dispatcher()?;
    if let Some(recording) = dispatcher.typed_fakes.matching::<T>() {
        recording.record(event);
        return Ok(());
    }
    let wrapped = Event::__new(event.clone());
    if dispatcher.record_matching_fake(Arc::new(wrapped)) {
        return Ok(());
    }
    Box::pin(deliver(event, options)).await
}

async fn deliver<T: Send + Sync + 'static>(
    event: Arc<T>,
    options: crate::broadcast::Options,
) -> Result<()> {
    if !runs_at_dispatch::<T>() && crate::database::Db::has_active_transaction()? {
        use crate::contracts::events::Dispatcher as _;
        // 即时监听器全部成功后才登记提交回调，避免被调用方捕获的失败留下部分投递。
        let mut context = crate::events::EventContext::new();
        context.held_listeners = Some(Vec::new());
        crate::support::facades::Event::dispatcher()?
            .dispatch(Arc::new(Event::__new(event.clone())), &mut context)
            .await?;
        let listeners = context.held_listeners.take().unwrap_or_default();
        let registration = crate::broadcast::registration::<T>();
        if registration.is_some() || !listeners.is_empty() {
            after_commit(Box::pin(async move {
                if let Some(registration) = registration {
                    registration.dispatch(event.as_ref(), options).await?;
                }
                for listener in listeners {
                    listener.await?;
                }
                Ok(())
            }))
            .await?;
        }
        return Ok(());
    }
    if let Some(registration) = crate::broadcast::registration::<T>() {
        Box::pin(registration.dispatch(event.as_ref(), options)).await?;
    }
    Box::pin(crate::support::facades::Event::dispatch(Event::__new(
        event,
    )))
    .await?;
    Ok(())
}

/// 在当前应用作用域中异步派发事件，活动事务回滚时丢弃事件。
#[track_caller]
pub fn dispatch_background<T: Send + Sync + 'static>(event: T) -> Result<()> {
    use crate::contracts::container::Container as _;
    let owner = crate::support::facades::current_container()
        .expect("dispatch_background 需要活动的应用作用域");
    let scope = crate::task::CapturedScope::capture()
        .expect("dispatch_background 需要活动的应用作用域")
        .without_transactions();
    let tasks = owner.make::<crate::foundation::background::BackgroundTasks>()?;
    let dispatcher = crate::support::facades::Event::dispatcher()?;
    let span = tracing::Span::current();
    let committed = crate::database::Db::has_active_transaction()?;
    let launch = move || -> Result<()> {
        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|_| crate::fail("后台事件派发需要 Tokio 运行时"))?;
        let work = tasks
            .admit(committed)
            .ok_or_else(|| crate::abort_with(503, "应用正在关闭，无法派发后台事件"))?;
        if let Some(recording) = dispatcher.typed_fakes.matching::<T>() {
            recording.record(Arc::new(event));
            return Ok(());
        }
        let event = Arc::new(event);
        if dispatcher.record_matching_fake(Arc::new(Event::__new(event.clone()))) {
            return Ok(());
        }
        crate::task::run_background(
            scope,
            runtime,
            tasks,
            work,
            span,
            deliver(event, crate::broadcast::Options::default()),
        );
        Ok(())
    };
    if committed {
        let callback = move || -> crate::database::DatabaseFuture<'static, crate::database::DatabaseResult<()>> {
            Box::pin(async move { launch().map_err(|error| crate::database::DatabaseError::AfterCommit { source: Box::from(error) }) })
        };
        if let Some(callback) = crate::database::Db::defer_after_commit(callback)? {
            // 无事务的同步派发由上面的活动事务检查保证，此处仅防御状态变化。
            drop(callback);
            return Err(crate::fail("活动事务已关闭"));
        }
        Ok(())
    } else {
        launch()
    }
}

pub trait QueuedListener: Send + Sync + 'static {
    type Event: Queueable;
    const NAME: &'static str;
    fn options() -> JobOptions {
        JobOptions::new()
    }
    fn connection() -> Option<&'static str> {
        None
    }
    fn delay() -> Option<Moment> {
        None
    }
    fn should_queue(_event: &Self::Event) -> bool {
        true
    }
    fn middleware(_event: &Self::Event) -> MiddlewareGroup {
        MiddlewareGroup::new()
    }
    fn debounce_id(_event: &Self::Event) -> String {
        String::new()
    }
    fn handle(
        event: Event<Self::Event>,
        attempt: &Attempt,
    ) -> impl Future<Output = Result<()>> + Send;
    fn failed(
        _event: Event<Self::Event>,
        _error: &Error,
        _attempt: &Attempt,
    ) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
}

pub struct Queued<L: QueuedListener> {
    event: Event<L::Event>,
}

impl<L: QueuedListener> Queued<L> {
    pub fn new(event: L::Event) -> Self {
        Self {
            event: Event::__new(Arc::new(event)),
        }
    }
}

impl<L: QueuedListener> Clone for Queued<L> {
    fn clone(&self) -> Self {
        Self {
            event: self.event.clone(),
        }
    }
}

impl<L: QueuedListener> Deref for Queued<L> {
    type Target = L::Event;
    fn deref(&self) -> &Self::Target {
        &self.event
    }
}

impl<L: QueuedListener> fmt::Debug for Queued<L>
where
    L::Event: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Queued").field(&*self.event).finish()
    }
}

impl<L: QueuedListener> Queueable for Queued<L> {
    fn __store(
        &self,
        rows: &mut crate::queue::__queueable::ModelRows,
    ) -> Result<serde_json::Value> {
        self.event.__store(rows)
    }
    fn __assemble(
        stored: serde_json::Value,
        rows: &crate::queue::__queueable::ModelRows,
    ) -> Result<Self> {
        L::Event::__assemble(stored, rows).map(Self::new)
    }
    async fn __restore(stored: serde_json::Value) -> Result<Self> {
        L::Event::__restore(stored).await.map(Self::new)
    }
}

impl<L: QueuedListener> Job for Queued<L> {
    const NAME: &'static str = L::NAME;
    fn options() -> JobOptions {
        L::options()
    }
    fn middleware(&self) -> MiddlewareGroup {
        L::middleware(&self.event)
    }
    fn debounce_id(&self) -> String {
        L::debounce_id(&self.event)
    }
    fn handle(self, attempt: &Attempt) -> impl Future<Output = Result<()>> + Send {
        L::handle(self.event, attempt)
    }
    fn failed(self, error: &Error, attempt: &Attempt) -> impl Future<Output = Result<()>> + Send {
        L::failed(self.event, error, attempt)
    }
}

struct QueuedRegistration<L>(PhantomData<fn() -> L>);

impl<L: QueuedListener> crate::contracts::events::Listener for QueuedRegistration<L> {
    fn wrap_payload(
        &self,
        event: &Arc<dyn crate::contracts::events::Event>,
    ) -> Option<Arc<dyn crate::contracts::events::Event>> {
        wrap_payload::<L::Event>(event)
    }

    fn handle<'a>(
        &'a self,
        event: &'a dyn crate::contracts::events::Event,
        context: &'a mut crate::events::EventContext<'_>,
    ) -> crate::events::EventFuture<
        'a,
        crate::events::EventResult<Option<crate::events::ListenerResponse>>,
    > {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Event<L::Event>>()
                .ok_or(crate::events::EventError::InvalidPayload)?
                .clone();
            // 事件决定何时调用 should_queue；连接仍可独立推迟实际入队。
            invoke_listener::<L::Event>(context, false, push::<L>(event)).await?;
            Ok(None)
        })
    }
}

async fn push<L: QueuedListener>(event: Event<L::Event>) -> Result<()> {
    if !L::should_queue(&event) {
        return Ok(());
    }
    let mut job = Queued::<L> { event }.dispatch();
    if let Some(connection) = L::connection() {
        job = job.on_connection(connection);
    }
    if let Some(delay) = L::delay() {
        job = job.delay(delay);
    }
    job.await?;
    Ok(())
}

impl crate::events::Dispatcher {
    pub(crate) fn observes_model<E: crate::contracts::events::Event>(&self) -> bool {
        self.typed_fakes.matching::<E>().is_some() || self.observes(std::any::type_name::<E>())
    }

    pub(crate) async fn dispatch_model<E: crate::contracts::events::Event>(
        &self,
        event: E,
        context: &mut crate::events::EventContext<'_>,
    ) -> crate::events::EventResult<()> {
        use crate::contracts::events::Dispatcher as _;
        let event = Arc::new(event);
        if let Some(recording) = self.typed_fakes.matching::<E>() {
            if let Some(transaction) = context.active_transaction() {
                return crate::events::defer(transaction, async move {
                    recording.record(event);
                    Ok(())
                });
            }
            return after_commit(async move {
                recording.record(event);
                Ok(())
            })
            .await;
        }
        self.dispatch(event, context).await.map(drop)
    }

    /// 注册类型化队列监听器，应用启动时注册以便独立 Worker 发现。
    pub fn listen_queued<L: QueuedListener>(&self) -> crate::events::EventResult<()> {
        let manager =
            crate::queue::QueueFacade::manager().map_err(crate::events::EventError::Queue)?;
        crate::queue::register_typed_listener::<Queued<L>>(&manager)
            .map_err(crate::events::EventError::Queue)?;
        self.register_queued_event::<L>()
    }

    fn register_queued_event<L: QueuedListener>(&self) -> crate::events::EventResult<()> {
        use crate::contracts::events::Dispatcher as _;
        self.listen(
            std::any::type_name::<L::Event>(),
            Arc::new(QueuedRegistration::<L>(PhantomData)),
            crate::events::Delivery::Sync,
        )
    }
}
