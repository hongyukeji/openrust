use std::sync::Arc;

use crate::{
    container::ServiceKey,
    contracts::{config::Repository, container::Container as _},
    foundation::Application,
    support::{ProviderResult, ServiceProvider},
};

use super::{
    QueueFuture, QueueManager,
    failed::{DatabaseUuidFailedJobProvider, FailedJobProviderInterface, NullFailedJobProvider},
    validation::FailedJobSettings,
};

/// Registers the queue manager in the application container.
pub struct QueueServiceProvider;

impl ServiceProvider for QueueServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> QueueFuture<'a, ProviderResult> {
        Box::pin(async move {
            use crate::foundation::console::QueuedCommand;

            let container = app.container_handle();
            super::validation::validate_names()
                .map_err(crate::foundation::BootstrapError::Queue)?;
            let manager = container.make::<QueueManager>()?;
            manager.register(QueuedCommand::NAME, Arc::new(QueuedCommand))?;
            super::typed_job::register(&manager)?;
            let registry = app
                .container_handle()
                .make::<crate::concurrency::Registry>()?;
            registry.register(
                super::lifecycle_queue::BACKGROUND_TASK,
                |(name, queue, payload): (String, String, super::Payload)| async move {
                    let manager = super::QueueFacade::manager()?;
                    manager.run_background(name, queue, payload).await
                },
            )?;
            Ok(())
        })
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> QueueFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            let owner = Arc::downgrade(&container);
            container.singleton_named("queue", move |container| {
                let config = container.get::<dyn Repository>("config")?;
                Ok(Arc::new(QueueManager::new(config, owner.clone())))
            })?;
            container.alias("queue", ServiceKey::typed::<QueueManager>())?;
            container.singleton_named::<dyn FailedJobProviderInterface, _>(
                "queue.failer",
                |container| {
                    let config = container.get::<dyn Repository>("config")?;
                    let failed = config.get("queue.failed");
                    match FailedJobSettings::parse(failed.as_ref()).map_err(|reason| {
                        failer_error(crate::foundation::BootstrapError::Queue(reason))
                    })? {
                        FailedJobSettings::Discard => Ok(Arc::new(NullFailedJobProvider)),
                        FailedJobSettings::Database { connection, table } => {
                            let manager = container.make::<crate::database::DatabaseManager>()?;
                            let connection =
                                manager.connection(connection).map_err(failer_error)?;
                            Ok(Arc::new(
                                DatabaseUuidFailedJobProvider::new(connection, table.to_owned())
                                    .map_err(failer_error)?,
                            ))
                        }
                        FailedJobSettings::Other(driver) => Err(failer_error(
                            super::QueueError::UnsupportedDriver(driver.into()),
                        )),
                    }
                },
            )?;
            Ok(())
        })
    }
}

fn failer_error(
    source: impl std::error::Error + Send + Sync + 'static,
) -> crate::contracts::container::BindingResolutionError {
    crate::contracts::container::BindingResolutionError::FactoryFailed {
        service: "queue.failer",
        source: Box::new(source),
    }
}
