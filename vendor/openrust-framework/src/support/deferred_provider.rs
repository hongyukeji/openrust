use super::{ProviderFactory, ProviderResult, ServiceProvider};
use crate::{
    config::Environment,
    container::ServiceKey,
    contracts::{config::Repository, support::DeferrableProvider},
};
use std::{any::TypeId, sync::Arc};

type Configure = dyn Fn(&dyn Repository, &Environment) -> ProviderResult + Send + Sync;

/// Adapts a compiled provider factory to the application's existing provider list.
pub struct DeferredProvider<P> {
    factory: Arc<dyn Fn() -> P + Send + Sync>,
    configure: Option<Box<Configure>>,
}
impl<P: ServiceProvider + DeferrableProvider> DeferredProvider<P> {
    pub fn new(factory: impl Fn() -> P + Send + Sync + 'static) -> Self {
        Self {
            factory: Arc::new(factory),
            configure: None,
        }
    }

    /// 注册启动配置，服务工厂仍在首次加载时调用。
    pub fn with_config(
        mut self,
        configure: impl Fn(&dyn Repository, &Environment) -> ProviderResult + Send + Sync + 'static,
    ) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }
}
impl<P: ServiceProvider + DeferrableProvider> ServiceProvider for DeferredProvider<P> {
    fn name(&self) -> &'static str {
        self.provider_class()
    }
    fn provider_class(&self) -> &'static str {
        std::any::type_name::<P>()
    }
    fn is_deferred(&self) -> bool {
        true
    }
    fn config(&self, config: &dyn Repository, env: &Environment) -> ProviderResult {
        if let Some(configure) = &self.configure {
            configure(config, env)?;
        }
        Ok(())
    }
    fn provides(&self) -> Vec<ServiceKey> {
        <P as DeferrableProvider>::provides()
    }
    fn when(&self) -> Vec<&'static str> {
        <P as DeferrableProvider>::when()
    }
    fn provider_type(&self) -> TypeId {
        TypeId::of::<P>()
    }
    fn deferred_factory(&self) -> Option<Arc<ProviderFactory>> {
        let factory = self.factory.clone();
        Some(Arc::new(move || Box::new(factory())))
    }
}
