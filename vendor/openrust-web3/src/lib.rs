#![forbid(unsafe_code)]

mod localization;

#[cfg(feature = "framework")]
#[path = "../config/web3.rs"]
mod configuration;
#[cfg(feature = "framework")]
mod connection;
pub use alloy;
pub use alloy::signers::local::PrivateKeySigner;
#[cfg(feature = "framework")]
pub use connection::Web3Manager;

#[cfg(feature = "framework")]
use openrust::{
    contracts::container::Container as _,
    contracts::foundation::Application as _,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
#[cfg(feature = "framework")]
use std::sync::Arc;

#[cfg(feature = "framework")]
pub struct Web3ServiceProvider;

#[cfg(feature = "framework")]
impl ServiceProvider for Web3ServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(env)?, "web3")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().singleton::<Web3Manager, _>(|container| {
                Ok(Arc::new(Web3Manager::new(container.get("config")?)))
            })?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_bundled_translations_from(app, localization::RESOURCES, "web3")
                .await?;
            self.publishes(
                app,
                &[("config/web3.rs", include_bytes!("../config/web3.rs"))],
                "web3-config",
            )?;
            Ok(())
        })
    }
}

#[cfg(feature = "framework")]
pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(Web3ServiceProvider)]
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{}: {source}", localization::text("web3_config"), source = .0)]
    Json(#[from] serde_json::Error),
    #[cfg(feature = "framework")]
    #[error("{}: {source}", localization::text("rpc_failed"), source = .0)]
    Rpc(#[from] alloy::transports::TransportError),
}

#[cfg(feature = "framework")]
fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
