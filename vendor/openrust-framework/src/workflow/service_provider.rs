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
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            let config = container.config()?;
            if !config.has(Workflow::KEY) {
                let env = container.make::<Environment>()?;
                let workflow = Workflow::from_env(&env);
                config.set(Workflow::KEY, serde_json::to_value(workflow)?)?;
            }
            config.section::<Workflow>()?.validate()?;
            Ok(())
        })
    }
}
