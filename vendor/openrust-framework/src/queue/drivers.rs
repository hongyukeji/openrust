use std::{
    collections::BTreeMap,
    future::Future,
    panic::AssertUnwindSafe,
    sync::{Arc, Weak},
    time::Duration,
};

use crate::container::DriverCell;
use futures_util::FutureExt;

use super::{
    ConnectionDefinition, Delay, Payload, QueueError, QueueFuture, QueueManager, QueueResult,
};
use crate::{
    container::Container,
    contracts::{
        container::Container as _,
        queue::{Job, Queue, QueueMetrics},
    },
    database::Transaction,
};

type Factory = Arc<
    dyn Fn(
            Arc<Container>,
            ConnectionDefinition,
        ) -> QueueFuture<'static, QueueResult<Arc<dyn Queue>>>
        + Send
        + Sync,
>;

#[derive(Default)]
pub struct Drivers {
    factories: BTreeMap<String, Factory>,
    config: Option<crate::config::queue::Queue>,
}

impl std::fmt::Debug for Drivers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drivers")
            .field("drivers", &self.factories.keys())
            .finish()
    }
}

impl Drivers {
    /// 在解析连接之前替换当前应用的队列配置。
    pub fn configure(&mut self, config: crate::config::queue::Queue) -> &mut Self {
        self.config = Some(config);
        self
    }

    pub fn extend<D, F, Fut>(&mut self, name: &str, factory: F) -> &mut Self
    where
        D: Queue + 'static,
        F: Fn(Arc<Container>, ConnectionDefinition) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = crate::Result<D>> + Send + 'static,
    {
        self.factories.insert(
            name.to_ascii_lowercase(),
            Arc::new(move |app, definition| {
                let pending = factory(app, definition);
                Box::pin(async move {
                    let driver = pending.await.map_err(|error| QueueError::Backend {
                        source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(error)),
                    })?;
                    Ok(Arc::new(driver) as Arc<dyn Queue>)
                })
            }),
        );
        self
    }

    pub(crate) fn install(self, app: Arc<Container>) -> QueueResult<()> {
        let manager = app.make::<QueueManager>()?;
        if let Some(config) = self.config {
            manager.configure(config)?;
        }
        for (driver, factory) in self.factories {
            let owner = Arc::downgrade(&app);
            manager.extend_typed(driver, move |_, definition| {
                Ok(Arc::new(LazyQueue {
                    definition,
                    owner: owner.clone(),
                    factory: factory.clone(),
                    connection: DriverCell::default(),
                }))
            });
        }
        Ok(())
    }
}

// 解析连接名和路由时不执行异步工厂。首次实际操作才创建连接，失败时允许重试。
struct LazyQueue {
    definition: ConnectionDefinition,
    owner: Weak<Container>,
    factory: Factory,
    connection: DriverCell<Arc<dyn Queue>, QueueError>,
}

impl LazyQueue {
    async fn resolve(&self) -> QueueResult<&Arc<dyn Queue>> {
        if let Some(queue) = self.connection.get() {
            return Ok(queue);
        }
        let app = self
            .owner
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let factory = self.factory.clone();
        let definition = self.definition.clone();
        let owner = app.clone();
        self.connection
            .resolve(
                &app,
                || format!("队列连接 {}", self.definition.name()),
                move || async move {
                    let create = async { factory(owner, definition.clone()).await };
                    let queue = AssertUnwindSafe(create)
                        .catch_unwind()
                        .await
                        .map_err(|_| QueueError::InvalidConfiguration)??;
                    if queue.get_connection_name() != definition.name()
                        || queue.default_queue() != definition.config().queue()
                    {
                        return Err(QueueError::InvalidConfiguration);
                    }
                    Ok(queue)
                },
            )
            .await
    }
}

macro_rules! forward {
    ($method:ident($($arg:ident: $ty:ty),* $(,)?) -> $result:ty) => {
        fn $method<'a>(&'a self, $($arg: $ty),*) -> QueueFuture<'a, QueueResult<$result>> {
            Box::pin(async move { self.resolve().await?.$method($($arg),*).await })
        }
    };
}

impl Queue for LazyQueue {
    fn resolve_driver(&self) -> Option<QueueFuture<'_, QueueResult<Arc<dyn Queue>>>> {
        Some(Box::pin(async move { self.resolve().await.cloned() }))
    }

    fn clearable(&self) -> Option<&dyn crate::contracts::queue::ClearableQueue> {
        self.connection.get()?.clearable()
    }

    fn into_any(self: Arc<Self>) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        self.connection.get()?.clone().into_any()
    }

    fn get_connection_name(&self) -> String {
        self.definition.name().into()
    }

    fn default_queue(&self) -> &str {
        self.definition.config().queue()
    }

    forward!(size(queue: Option<&'a str>) -> u64);
    forward!(metrics(queue: Option<&'a str>) -> QueueMetrics);
    forward!(pending_size(queue: Option<&'a str>) -> Option<u64>);
    forward!(delayed_size(queue: Option<&'a str>) -> Option<u64>);
    forward!(reserved_size(queue: Option<&'a str>) -> Option<u64>);
    forward!(creation_time_of_oldest_pending_job(queue: Option<&'a str>) -> Option<u64>);
    forward!(bulk(queue: &'a str, jobs: &'a [Payload]) -> ());
    forward!(push(payload: &'a Payload, queue: Option<&'a str>) -> Option<String>);
    forward!(later(delay: Delay, payload: &'a Payload, queue: Option<&'a str>) -> Option<String>);
    forward!(
        push_in_transaction(
            payload: &'a Payload,
            queue: Option<&'a str>,
            delay: Option<Delay>,
            transaction: &'a mut Transaction,
        ) -> Option<String>
    );
    forward!(pop(queue: Option<&'a str>) -> Option<Box<dyn Job>>);
    forward!(pop_now(queue: Option<&'a str>) -> Option<Box<dyn Job>>);
    forward!(pop_within(queue: Option<&'a str>, wait: Duration) -> Option<Box<dyn Job>>);
}
