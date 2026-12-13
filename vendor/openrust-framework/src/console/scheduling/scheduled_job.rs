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
    pub(super) fn typed<J: Job>(job: J) -> Self {
        let job = std::sync::Arc::new(job);
        Self::Typed {
            name: J::NAME,
            dispatch: Box::new(move |options| {
                let job = job.clone();
                Box::pin(async move {
                    crate::queue::dispatch_scheduled_job(job.as_ref(), options)
                        .await
                        .map_err(console_error)
                })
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
