//! 类型化事件与队列监听器。

use std::{fmt, future::Future, marker::PhantomData, ops::Deref, sync::Arc};

use crate::{
    Error, Result,
    queue::{Attempt, Job, JobOptions, MiddlewareGroup, Queueable},
    time::Moment,
};

pub use crate::events::Dispatcher;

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

pub async fn dispatch<T: Send + Sync + 'static>(event: T) -> Result<()> {
    crate::support::facades::Event::dispatch(Event::__new(Arc::new(event))).await?;
    Ok(())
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
    fn handle<'a>(
        &'a self,
        event: &'a dyn crate::contracts::events::Event,
        _: &'a mut crate::events::EventContext<'_>,
    ) -> crate::events::EventFuture<
        'a,
        crate::events::EventResult<Option<crate::events::ListenerResponse>>,
    > {
        Box::pin(async move {
            let event = event
                .downcast_ref::<Event<L::Event>>()
                .ok_or(crate::events::EventError::InvalidPayload)?
                .clone();
            if crate::database::Db::has_active_transaction()
                .map_err(crate::events::EventError::Transaction)?
            {
                crate::database::Db::after_commit(move || async move {
                    push::<L>(event).await.map_err(|error| {
                        crate::database::DatabaseError::AfterCommit {
                            source: Box::from(error),
                        }
                    })
                })
                .await
                .map_err(crate::events::EventError::Transaction)?;
            } else {
                push::<L>(event)
                    .await
                    .map_err(|error| crate::events::EventError::Listener {
                        source: Box::from(error),
                    })?;
            }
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

impl Dispatcher {
    /// 注册类型化队列监听器，应用启动时注册以便独立 Worker 发现。
    pub fn listen_queued<L: QueuedListener>(&self) -> crate::events::EventResult<()> {
        use crate::contracts::events::Dispatcher as _;
        let manager =
            crate::queue::QueueFacade::manager().map_err(crate::events::EventError::Queue)?;
        crate::queue::register_typed_listener::<Queued<L>>(&manager)
            .map_err(crate::events::EventError::Queue)?;
        self.listen(
            std::any::type_name::<L::Event>(),
            Arc::new(QueuedRegistration::<L>(PhantomData)),
            crate::events::Delivery::Sync,
        )
    }
}
