use crate::localization::text;

use alloy::{
    network::EthereumWallet,
    providers::{DynProvider, Provider, ProviderBuilder},
};
use openrust::contracts::config::Repository;
use serde::Deserialize;
use std::sync::Arc;

use crate::{Error, PrivateKeySigner, invalid};

pub struct Web3Manager {
    config: Arc<dyn Repository>,
}

#[derive(Deserialize)]
struct Connection {
    url: String,
    chain_id: u64,
}

impl Web3Manager {
    pub fn new(config: Arc<dyn Repository>) -> Self {
        Self { config }
    }

    pub async fn connection(&self, name: Option<&str>) -> Result<DynProvider, Error> {
        self.connect(name, None).await
    }

    pub async fn wallet_connection(
        &self,
        name: Option<&str>,
        signer: PrivateKeySigner,
    ) -> Result<DynProvider, Error> {
        self.connect(name, Some(signer)).await
    }

    async fn connect(
        &self,
        name: Option<&str>,
        signer: Option<PrivateKeySigner>,
    ) -> Result<DynProvider, Error> {
        let default = self.config.get("web3.default");
        let name = name
            .or_else(|| default.as_ref().and_then(|value| value.as_str()))
            .ok_or_else(|| invalid(text("missing_default")))?;
        let settings: Connection = serde_json::from_value(
            self.config
                .get("web3.connections")
                .and_then(|connections| connections.get(name).cloned())
                .ok_or_else(|| invalid(format!("{}: {name}", text("missing_connection"))))?,
        )?;
        let url = settings
            .url
            .parse::<alloy::transports::http::reqwest::Url>()
            .map_err(|_| invalid(text("bad_url")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(invalid(text("bad_scheme")));
        }
        let provider = match signer {
            Some(signer) => ProviderBuilder::new()
                .with_chain_id(settings.chain_id)
                .wallet(EthereumWallet::from(signer))
                .connect_http(url)
                .erased(),
            None => ProviderBuilder::new().connect_http(url).erased(),
        };
        let actual = provider.get_chain_id().await?;
        if actual != settings.chain_id {
            return Err(invalid(format!(
                "{}: {} / {actual}",
                text("chain_mismatch"),
                settings.chain_id
            )));
        }
        Ok(provider)
    }
}
