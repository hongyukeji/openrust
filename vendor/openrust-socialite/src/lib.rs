//! Third-party login through the application's HTTP client and Session.
#![forbid(unsafe_code)]
pub mod contracts;
mod error;
pub mod facades;
mod manager;
pub mod one;
mod provider;
pub mod two;
pub mod wechat;
pub use error::{Error, Result};
pub use manager::SocialiteManager;
use openrust::{
    config::{ConfigSection, Environment, social::Social},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
pub use provider::Provider;
use std::sync::Arc;
pub struct SocialiteServiceProvider;
impl ServiceProvider for SocialiteServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            let config = container.config()?;
            if !config.has(Social::KEY) {
                let environment = container.make::<Environment>()?;
                config.set(
                    Social::KEY,
                    serde_json::to_value(Social::from_env(&environment))?,
                )?;
            }
            container.singleton::<SocialiteManager, _>(|container| {
                Ok(Arc::new(SocialiteManager::new(
                    container.get("config")?,
                    container.make::<openrust::http::client::Factory>()?,
                )))
            })?;
            Ok(())
        })
    }
}
pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(SocialiteServiceProvider)]
}
