use std::{
    collections::HashMap,
    sync::{Arc, RwLock, Weak},
};

use tracing::Instrument as _;

use crate::{
    container::Container,
    contracts::{container::Container as _, queue::JobHandler},
    log::context::Origin,
    support::facades::application_scope,
};

use super::{JobContext, Payload, QueueError, QueueManager, QueueResult, events::JobQueued};

pub type Deduplicator = fn(&str, &str) -> QueueResult<Option<String>>;

/// The application-scoped registry shared by queue drivers.
pub struct Queue {
    owner: Weak<Container>,
    handlers: RwLock<HashMap<String, Arc<dyn JobHandler>>>,
    deduplicators: RwLock<HashMap<String, Deduplicator>>,
}

impl Queue {
    pub(super) async fn observe_queued(
        &self,
        connection: &str,
        queue: &str,
        id: &str,
        payload: &Payload,
    ) {
        let Ok(manager) = self.manager() else { return };
        match manager.observes_worker_event(JobQueued::NAME) {
            Ok(true) => {
                manager
                    .observe_confirmed_event(JobQueued {
                        connection_name: connection.into(),
                        queue: queue.into(),
                        id: id.into(),
                        job: payload.clone(),
                    })
                    .await
            }
            Ok(false) => {}
            Err(error) => manager.report_confirmed_event_error(&error).await,
        }
    }

    pub(super) fn new(owner: Weak<Container>) -> Self {
        Self {
            owner,
            handlers: RwLock::default(),
            deduplicators: RwLock::default(),
        }
    }

    pub fn register_deduplicator(&self, name: &str, callback: Deduplicator) -> QueueResult<()> {
        use std::collections::hash_map::Entry;
        if name.trim().is_empty() {
            return Err(QueueError::InvalidConfiguration);
        }
        let mut callbacks = self
            .deduplicators
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Entry::Vacant(entry) = callbacks.entry(name.into()) else {
            return Err(QueueError::InvalidConfiguration);
        };
        entry.insert(callback);
        Ok(())
    }

    #[cfg(feature = "sqs")]
    pub(super) fn deduplicator(&self, name: &str) -> QueueResult<Deduplicator> {
        self.deduplicators
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .copied()
            .ok_or_else(|| QueueError::UnknownDeduplicator(name.into()))
    }

    pub fn register(&self, name: &str, handler: Arc<dyn JobHandler>) -> QueueResult<()> {
        if name.trim().is_empty() || name.starts_with("events.listener:") {
            return Err(QueueError::InvalidPayload);
        }
        let previous = self
            .handlers
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(name.to_owned(), handler);
        drop(previous);
        Ok(())
    }

    pub(super) fn register_listeners(
        &self,
        registrations: Vec<(String, Arc<dyn JobHandler>)>,
    ) -> QueueResult<()> {
        let mut handlers = self
            .handlers
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut names = std::collections::HashSet::new();
        if registrations
            .iter()
            .any(|(name, _)| handlers.contains_key(name) || !names.insert(name))
        {
            return Err(QueueError::InvalidConfiguration);
        }
        handlers.extend(registrations);
        Ok(())
    }

    pub(super) fn manager(&self) -> QueueResult<Arc<QueueManager>> {
        self.owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?
            .make::<QueueManager>()
            .map_err(Into::into)
    }

    #[cfg(feature = "redis")]
    pub(super) fn background_tasks(
        &self,
    ) -> Option<Arc<crate::foundation::background::BackgroundTasks>> {
        self.owner.upgrade()?.make().ok()
    }

    pub(super) async fn run_chain_catches(
        &self,
        job: &Payload,
        cause: &QueueError,
    ) -> QueueResult<()> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let manager = owner.make::<QueueManager>()?;
        application_scope(owner, manager.run_chain_catches(job, cause)).await;
        Ok(())
    }

    pub(super) fn handler(&self, name: &str) -> Option<Arc<dyn JobHandler>> {
        self.handlers
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .cloned()
    }

    pub(super) async fn refresh_retry_deadline(&self, payload: &mut Payload) -> QueueResult<()> {
        let Some(handler) = self.handler(payload.name()) else {
            return Ok(());
        };
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        payload.options.retry_until =
            application_scope(owner, async { handler.retry_until(payload) }).await?;
        Ok(())
    }

    pub(super) async fn run_failed_handler(
        &self,
        context: &mut JobContext<'_>,
        payload: &Payload,
        error: &QueueError,
    ) -> QueueResult<()> {
        let Some(handler) = self.handler(payload.name()) else {
            return Ok(());
        };
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let origin = Origin::job(&context.queue, payload.name());
        Origin::scope(
            owner.clone(),
            origin,
            Box::pin(application_scope(owner, async {
                handler.failed(context, payload, error).await
            })),
        )
        .await
    }

    pub(super) async fn fire(
        &self,
        context: &mut JobContext<'_>,
        payload: &Payload,
    ) -> QueueResult<()> {
        let job = payload.name();
        let span = tracing::info_span!(
            target: "queue",
            "job",
            job,
            connection = context.connection(),
            queue = context.queue(),
            attempt = context.attempts(),
            otel.name = job,
            otel.kind = "consumer",
            messaging.system = tracing::field::Empty,
            messaging.operation.name = "process",
            messaging.operation.type = "process",
            messaging.destination.name = context.queue(),
            messaging.message.id = payload.uuid(),
            otel.status_code = tracing::field::Empty,
            error.type = tracing::field::Empty,
            sentry.name = job,
            sentry.op = "queue.process",
        );
        #[cfg(feature = "opentelemetry")]
        if !span.is_disabled() {
            if let Some(trace) = &payload.trace {
                crate::foundation::observability::continue_http_trace(
                    &span,
                    &trace.headers(),
                    false,
                );
            }
            if let Some(system) = self
                .manager()
                .ok()
                .and_then(|m| m.messaging_system(context.connection()))
            {
                span.record("messaging.system", system.as_str());
            }
        }
        let result = self
            .run_handler(context, payload)
            .instrument(span.clone())
            .await;
        if result.is_err() {
            span.record("otel.status_code", "ERROR");
            #[cfg(feature = "opentelemetry")]
            if let Err(error) = &result {
                crate::foundation::observability::failure::error(&span, error, "job failed");
            }
        }
        result
    }

    async fn run_handler(
        &self,
        context: &mut JobContext<'_>,
        payload: &Payload,
    ) -> QueueResult<()> {
        context.chain_edits = Default::default();
        context.chain_update = None;
        context.batch_additions.clear();
        context.cancel_batch = false;
        let handler = self
            .handler(payload.name())
            .ok_or_else(|| QueueError::UnknownJob(payload.name().into()))?;
        let owner = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let origin = Origin::job(&context.queue, payload.name());
        Origin::scope(
            owner.clone(),
            origin,
            Box::pin(application_scope(owner.clone(), async {
                let middleware = handler.middleware();
                let running = context
                    .running_handler
                    .filter(|_| handler.interruptible().is_some());
                if let Some(running) = running {
                    *running
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handler.clone());
                }
                let result = super::middleware::JobNext::new(handler.as_ref(), &middleware, &owner)
                    .run(context, payload)
                    .await;
                if let Some(running) = running {
                    *running
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                }
                result?;
                if context.release_after.is_none() {
                    context.finish_chain_edit(payload)?;
                }
                Ok(())
            })),
        )
        .await
    }
}
