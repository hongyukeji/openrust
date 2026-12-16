use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;
pub struct ScoutServiceProvider;
impl ServiceProvider for ScoutServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        let defaults = crate::configuration::load(env)?;
        for driver in ["meilisearch", "typesense", "turbopuffer"] {
            self.replace_startup_config_recursively(
                config,
                defaults[driver].clone(),
                &format!("scout.{driver}"),
            )?;
        }
        self.merge_startup_config(config, defaults, "scout")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().singleton::<crate::EngineManager, _>(|c| {
                Ok(Arc::new(crate::EngineManager::new(
                    c.get::<dyn openrust::contracts::config::Repository>("config")?,
                    c.make::<openrust::queue::QueueManager>()?,
                )))
            })?;
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[("config/scout.rs", include_bytes!("../config/scout.rs"))],
                "scout-config",
            )?;
            self.commands(app, crate::commands::register);
            Ok(())
        })
    }
}
