//! Event dispatch, listener registration, and queue adapters.

mod call_queued_listener;
mod dispatcher;
mod event_fake;
mod event_service_provider;
mod listener_registry;

use std::{any::Any, error::Error, future::Future, panic::Location, pin::Pin, time::Duration};

pub use call_queued_listener::{CallQueuedListener, QueueableEvent};
pub use dispatcher::Dispatcher;
pub(crate) use dispatcher::defer;
pub use event_fake::EventFake;
pub use event_service_provider::EventServiceProvider;
pub use listener_registry::ListenerRegistry;

/// An asynchronous event operation.
pub type EventFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The result of an event operation.
pub type EventResult<T> = Result<T, EventError>;

/// A registration, delivery, or listener failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum EventError {
    InvalidRegistration,
    QueueUnavailable,
    Unavailable(crate::contracts::container::BindingResolutionError),
    Transaction(crate::database::DatabaseError),
    InvalidPayload,
    Listener {
        source: Box<dyn Error + Send + Sync>,
    },
    Queue(crate::queue::QueueError),
    Broadcast(crate::broadcasting::BroadcastException),
}

/// How a listener is invoked.
pub enum Delivery {
    Sync,
    AfterCommit,
    Queued(QueuedListenerOptions),
}

/// Options for dispatching a registered listener to a queue.
#[derive(Default)]
pub struct QueuedListenerOptions {
    pub listener_id: String,
    pub connection: Option<String>,
    pub queue: Option<String>,
    pub delay: Option<Duration>,
    pub after_commit: Option<bool>,
    /// 事件模型已删除时将任务记为失败，默认跳过监听器并删除任务。
    pub fail_when_missing_models: bool,
}

/// A response from a listener.
pub enum ListenerResponse {
    Stop,
    Value(Box<dyn Any + Send + Sync>),
}

/// The immediate responses or deferred status of a dispatch.
pub enum DispatchResult {
    Completed(Vec<Option<ListenerResponse>>),
    Deferred,
}

/// An explicitly named event with a typed payload.
pub struct NamedEvent<T> {
    name: String,
    payload: T,
}

impl<T> NamedEvent<T> {
    pub fn new(name: impl Into<String>, payload: T) -> Self {
        Self {
            name: name.into(),
            payload,
        }
    }

    pub fn payload(&self) -> &T {
        &self.payload
    }
}

impl<T: Send + Sync + 'static> crate::contracts::events::Event for NamedEvent<T> {
    fn name(&self) -> &str {
        &self.name
    }
}

/// The transaction scope for an event dispatch.
#[derive(Default)]
pub struct EventContext<'tx> {
    pub(crate) held_listeners: Option<Vec<EventFuture<'static, crate::Result<()>>>>,
    transaction: Option<&'tx mut crate::database::Transaction>,
    socket: Option<String>,
    arguments: Option<EventArguments<'tx>>,
}

struct EventArguments<'a> {
    event: &'a dyn crate::contracts::events::Event,
    values: &'a [&'a (dyn Any + Send + Sync)],
    callers: &'a [&'static Location<'static>],
}

impl<'tx> EventContext<'tx> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn in_transaction(transaction: &'tx mut crate::database::Transaction) -> Self {
        Self {
            transaction: Some(transaction),
            ..Self::default()
        }
    }

    /// Borrows synchronous event arguments for compiled framework extensions.
    #[doc(hidden)]
    pub fn with_arguments(
        event: &'tx dyn crate::contracts::events::Event,
        values: &'tx [&'tx (dyn Any + Send + Sync)],
    ) -> Self {
        Self::with_arguments_and_callers(event, values, &[])
    }

    pub(crate) fn with_arguments_and_callers(
        event: &'tx dyn crate::contracts::events::Event,
        values: &'tx [&'tx (dyn Any + Send + Sync)],
        callers: &'tx [&'static Location<'static>],
    ) -> Self {
        Self {
            arguments: Some(EventArguments {
                event,
                values,
                callers,
            }),
            ..Self::default()
        }
    }

    /// Returns arguments only for the exact event object that owns this dispatch.
    #[doc(hidden)]
    pub fn arguments_for(
        &self,
        event: &dyn crate::contracts::events::Event,
    ) -> Option<&'tx [&'tx (dyn Any + Send + Sync)]> {
        self.arguments
            .as_ref()
            .filter(|arguments| std::ptr::addr_eq(arguments.event, event))
            .map(|arguments| arguments.values)
    }

    pub(crate) fn callers_for(
        &self,
        event: &dyn crate::contracts::events::Event,
    ) -> Option<&'tx [&'static Location<'static>]> {
        self.arguments
            .as_ref()
            .filter(|arguments| std::ptr::addr_eq(arguments.event, event))
            .map(|arguments| arguments.callers)
    }

    /// Excludes the request's originating socket from this broadcast.
    pub fn to_others(mut self, request: &crate::http::Request) -> Self {
        self.socket = crate::broadcasting::request_socket(request);
        self
    }

    pub(crate) fn active_transaction(&mut self) -> Option<&mut crate::database::Transaction> {
        self.transaction()
            .filter(|transaction| transaction.transaction_level() != 0)
    }

    pub fn transaction(&mut self) -> Option<&mut crate::database::Transaction> {
        self.transaction.as_deref_mut()
    }
}

impl std::fmt::Display for EventError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidRegistration => "invalid event registration",
            Self::InvalidPayload => "event payload has an unexpected type",
            Self::QueueUnavailable => "queued event listeners are unavailable",
            Self::Unavailable(_) => "event dispatcher is unavailable",
            Self::Transaction(_) => "event transaction failed",
            Self::Listener { .. } => "event listener failed",
            Self::Queue(_) => "event queue operation failed",
            Self::Broadcast(_) => "event broadcast failed",
        })
    }
}

impl Error for EventError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unavailable(source) => Some(source),
            Self::Transaction(source) => Some(source),
            Self::Queue(source) => Some(source),
            Self::Broadcast(source) => Some(source),
            Self::Listener { source } => Some(source.as_ref()),
            _ => None,
        }
    }
}

impl From<EventError> for crate::http::HttpError {
    fn from(source: EventError) -> Self {
        Self::Internal {
            source: Box::new(source),
        }
    }
}

impl From<crate::contracts::container::BindingResolutionError> for EventError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}
