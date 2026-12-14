use crate::{
    console::{ConsoleError, ConsoleFuture},
    queue::{DispatchOptions, Job, Payload},
    support::facades::Queue,
};

use super::{error, event::console_error};

type TypedDispatch =
    dyn Fn(DispatchOptions) -> ConsoleFuture<'static, Result<(), ConsoleError>> + Send + Sync;

pub(super) enum ScheduledJob {
    Typed {
        name: &'static str,
        dispatch: Box<TypedDispatch>,
    },
    Payload(Box<Payload>),
}

impl ScheduledJob {
    #[track_caller]
    pub(super) fn typed<J: Job>(job: J) -> Self {
        let caller = std::panic::Location::caller();
        Self::Typed {
            name: J::NAME,
            dispatch: Box::new(move |options| {
                let pending = crate::queue::dispatch_borrowed(
                    &job,
                    options.connection.as_deref(),
                    options.queue.as_deref(),
                    caller,
                );
                Box::pin(async move { pending.await.map(drop).map_err(console_error) })
            }),
        }
    }

    pub(super) fn name(&self) -> &str {
        match self {
            Self::Payload(payload) => payload.name(),
            Self::Typed { name, .. } => name,
        }
    }

    pub(super) fn display_name(&self) -> &str {
        match self {
            Self::Payload(payload) => payload.display_name(),
            Self::Typed { name, .. } => name,
        }
    }

    pub(super) async fn dispatch(&self, options: DispatchOptions) -> Result<(), ConsoleError> {
        match self {
            Self::Typed { dispatch, .. } => dispatch(options).await,
            Self::Payload(payload) => Queue::dispatch(
                payload.for_scheduled_dispatch().map_err(error)?,
                options,
                None,
            )
            .await
            .map(drop)
            .map_err(error),
        }
    }
}
