use super::StoreManager;
use crate::{
    config::{ConfigSection, Environment, workflow::Workflow},
    contracts::container::Container as _,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

/// 初始化并验证工作流配置，不提前连接存储。
pub(crate) struct WorkflowServiceProvider;

impl ServiceProvider for WorkflowServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            let owner = std::sync::Arc::downgrade(&container);
            container.singleton::<StoreManager, _>(move |_| {
                Ok(std::sync::Arc::new(StoreManager::new(owner.clone())))
            })?;
            container.singleton::<super::Manager, _>(|services| {
                Ok(std::sync::Arc::new(super::Manager::registered(
                    services.make::<StoreManager>()?,
                )))
            })?;
            container.singleton::<super::fake::Fakes, _>(|_| Ok(std::sync::Arc::default()))?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            let config = container.config()?;
            if !config.has(Workflow::KEY) {
                let env = container.make::<Environment>()?;
                let workflow = Workflow::from_env(&env);
                config.set(Workflow::KEY, serde_json::to_value(workflow)?)?;
            }
            super::__Registration::validate()
                .map_err(|error| crate::foundation::BootstrapError::Workflow(error.to_string()))?;
            container.make::<crate::queue::QueueManager>()?.register(
                super::advance::AdvanceJob::NAME,
                std::sync::Arc::new(super::advance::AdvanceJob),
            )?;
            Ok(())
        })
    }
}
