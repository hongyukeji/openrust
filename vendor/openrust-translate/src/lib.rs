#![doc = include_str!("../README.md")]

#[path = "../config/translate.rs"]
mod configuration;
mod contract;
mod drivers;
mod error;
mod facade;
mod manager;

pub use contract::{Translation, TranslationFuture, TranslationRequest, Translator};
pub use error::{TranslationError, TranslationResult};
pub use facade::Translate;
pub use manager::TranslateManager;

use std::sync::Arc;

use openrust::{
    container::ServiceKey,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

pub struct TranslateServiceProvider;

impl ServiceProvider for TranslateServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(env)?, "translate")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            container.singleton_named("translator", |container| {
                let manager = TranslateManager::new(container.get("config")?);
                drivers::register(&manager, container.make()?, container.make()?);
                Ok(Arc::new(manager))
            })?;
            container.alias("translator", ServiceKey::typed::<TranslateManager>())?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[(
                    "config/translate.rs",
                    include_bytes!("../config/translate.rs"),
                )],
                "translate-config",
            )
        })
    }
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(TranslateServiceProvider)]
}
