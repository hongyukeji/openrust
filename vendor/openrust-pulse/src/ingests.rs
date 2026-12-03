use crate::{Item, PulseFuture, storage::Storage};
use std::sync::Arc;

use openrust::{
    contracts::{container::Container as _, foundation::Application as _, queue::JobHandler},
    queue::{DispatchOptions, JobContext, Payload, QueueError, QueueFuture, QueueResult},
    support::facades::{App, Facade as _},
};
pub trait Ingest: Send + Sync {
    fn ingest<'a>(&'a self, items: &'a [Item]) -> PulseFuture<'a, ()>;
    fn trim(&self) -> PulseFuture<'_, ()>;
    fn digest<'a>(&'a self, storage: &'a dyn Storage) -> PulseFuture<'a, usize>;
}
pub struct StorageIngest(pub Arc<dyn Storage>);
impl Ingest for StorageIngest {
    fn ingest<'a>(&'a self, items: &'a [Item]) -> PulseFuture<'a, ()> {
        self.0.store(items)
    }
    fn trim(&self) -> PulseFuture<'_, ()> {
        self.0.trim()
    }
    fn digest<'a>(&'a self, _: &'a dyn Storage) -> PulseFuture<'a, usize> {
        Box::pin(async { Ok(0) })
    }
}
pub struct NullIngest;
impl Ingest for NullIngest {
    fn ingest<'a>(&'a self, _: &'a [Item]) -> PulseFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn trim(&self) -> PulseFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }
    fn digest<'a>(&'a self, _: &'a dyn Storage) -> PulseFuture<'a, usize> {
        Box::pin(async { Ok(0) })
    }
}
pub(crate) const STORE_BATCH_JOB: &str = "pulse.store-batch";
const BATCH_LIFETIME: i64 = 7 * 24 * 60 * 60;

#[derive(serde::Serialize, serde::Deserialize)]
struct Batch {
    expires_at: i64,
    items: Vec<Item>,
}

pub(crate) struct QueueIngest {
    pub queue: Arc<openrust::queue::QueueManager>,
    pub storage: Arc<dyn Storage>,
    pub connection: String,
    pub queue_name: String,
}

impl Ingest for QueueIngest {
    fn ingest<'a>(&'a self, items: &'a [Item]) -> PulseFuture<'a, ()> {
        Box::pin(async move {
            if !items.is_empty() {
                let payload = Payload::new(
                    STORE_BATCH_JOB,
                    Batch {
                        expires_at: crate::Pulse::now() + BATCH_LIFETIME,
                        items: items.to_vec(),
                    },
                )?;
                self.queue
                    .dispatch(
                        payload,
                        DispatchOptions {
                            connection: Some(self.connection.clone()),
                            queue: Some(self.queue_name.clone()),
                            after_commit: Some(false),
                            ..Default::default()
                        },
                        None,
                    )
                    .await?;
            }
            Ok(())
        })
    }

    fn trim(&self) -> PulseFuture<'_, ()> {
        self.storage.trim()
    }

    fn digest<'a>(&'a self, _: &'a dyn Storage) -> PulseFuture<'a, usize> {
        Box::pin(async { Ok(0) })
    }
}

pub(crate) struct StoreBatch;

impl JobHandler for StoreBatch {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let batch: Batch = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            if batch.expires_at <= crate::Pulse::now() {
                return Ok(());
            }
            let result = async {
                let app = App::get_facade_root().map_err(|_| crate::Error::StateUnavailable)?;
                let pulse = app.container().make::<crate::Pulse>()?;
                let storage = app.container().make::<dyn Storage>()?;
                pulse
                    .ignore(storage.store_batch(payload.uuid(), batch.expires_at, &batch.items))
                    .await
            }
            .await;
            result.map_err(|source| QueueError::Execution {
                source: Arc::new(source),
            })
        })
    }
}
