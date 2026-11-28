#![forbid(unsafe_code)]

#[cfg(feature = "framework")]
mod command;
#[cfg(feature = "framework")]
#[path = "../config/web3.rs"]
mod configuration;
#[cfg(feature = "framework")]
mod connection;
#[cfg(feature = "mini")]
pub mod mini;
mod search;
mod storage;
pub mod vanity;
mod vanity_command;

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
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            if !app.configuration_is_cached() {
                let env = app.make::<openrust::config::Environment>().await?;
                self.merge_config_from(app, configuration::load(&env)?, "web3")?;
            }
            app.container().singleton::<Web3Manager, _>(|container| {
                Ok(Arc::new(Web3Manager::new(container.get("config")?)))
            })?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[("config/web3.rs", include_bytes!("../config/web3.rs"))],
                "web3-config",
            )?;
            self.commands(app, command::register);
            Ok(())
        })
    }
}

#[cfg(feature = "framework")]
pub fn openrust_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(Web3ServiceProvider)]
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("文件操作失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("钱包任务数据库操作失败：{0}")]
    Database(#[from] sqlx::Error),
    #[error("钱包任务数据格式错误：{0}")]
    Json(#[from] serde_json::Error),
    #[error("无法处理加密钱包或解锁任务")]
    Crypto,
    #[cfg(feature = "framework")]
    #[error("链上请求失败：{0}")]
    Rpc(#[from] alloy::transports::TransportError),
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
