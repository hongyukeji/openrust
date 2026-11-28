#![forbid(unsafe_code)]

mod localization;

#[cfg(feature = "framework")]
mod command;
#[cfg(feature = "framework")]
#[path = "../config/evm_wallet_vanity.rs"]
mod configuration;
mod search;
#[cfg(feature = "standalone")]
pub mod standalone;
mod storage;
pub mod vanity;
mod vanity_command;

use openrust_web3::{PrivateKeySigner, alloy};

#[cfg(feature = "framework")]
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

#[cfg(feature = "framework")]
pub struct EvmWalletVanityServiceProvider;

#[cfg(feature = "framework")]
impl ServiceProvider for EvmWalletVanityServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            if !app.configuration_is_cached() {
                let env = app.make::<openrust::config::Environment>().await?;
                self.merge_config_from(app, configuration::load(&env)?, "evm_wallet_vanity")?;
            }
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_bundled_translations_from(app, localization::RESOURCES, "evm-wallet-vanity")
                .await?;
            self.publishes(
                app,
                &[(
                    "config/evm_wallet_vanity.rs",
                    include_bytes!("../config/evm_wallet_vanity.rs"),
                )],
                "evm-wallet-vanity-config",
            )?;
            self.commands(app, command::register);
            Ok(())
        })
    }
}

#[cfg(feature = "framework")]
pub fn openrust_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(EvmWalletVanityServiceProvider)]
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{}: {source}", localization::text("io_error"), source = .0)]
    Io(#[from] std::io::Error),
    #[error("{}: {source}", localization::text("database_error"), source = .0)]
    Database(#[from] sqlx::Error),
    #[error("{}: {source}", localization::text("json_error"), source = .0)]
    Json(#[from] serde_json::Error),
    #[error("{}", localization::text("crypto_error"))]
    Crypto,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
