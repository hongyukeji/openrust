//! 可独立启用的 AI 协议网关。
#![forbid(unsafe_code)]

use std::sync::Arc;

use openrust::{
    config::Environment,
    contracts::{container::Container as _, foundation::Application as _},
    database::DatabaseManager,
    foundation::Application,
    http::HttpFuture,
    log::LogManager,
    support::{ProviderResult, ServiceProvider},
};

mod accounts;
mod aggregate_costs;
mod billing;
mod budget;
mod codex_catalog;
mod commands;
mod compatibility;
#[path = "../config/ai_gateway.rs"]
mod configuration;
mod gateway;
mod gemini_batch_input;
mod invocation;
mod localization;
mod managed_keys;
mod output_quota;
mod poll_queue;
mod protocol;
mod reconciliation;
mod session_affinity;
mod usage;

mod migrations;
mod storage;

pub use configuration::load as default_config;
use gateway::Gateway;
use managed_keys::KeyStore;
use serde::Deserialize;
use usage::UsageStore;

#[derive(Default, Deserialize)]
struct DatabaseSettings {
    #[serde(default)]
    enabled: bool,
    connection: Option<String>,
}

pub struct AiGatewayServiceProvider;

impl ServiceProvider for AiGatewayServiceProvider {
    fn runners(&self, app: &Application) -> Vec<Arc<dyn openrust::foundation::Runner>> {
        let Ok(gateway) = app.container().make::<Gateway>() else {
            return Vec::new();
        };
        if gateway.store_for(storage::StorageFeature::Live).is_none()
            || !gateway
                .models
                .values()
                .any(|model| model.live_targets().next().is_some())
        {
            return Vec::new();
        }
        vec![Arc::new(protocol::LiveObserver(gateway))]
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            if !app.configuration_is_cached() && app.config()?.get("ai_gateway").is_none() {
                let env = app.make::<Environment>().await?;
                self.merge_config_from(app, default_config(&env)?, "ai_gateway")?;
            }
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let config = &[(
                "config/ai_gateway.rs",
                include_bytes!("../config/ai_gateway.rs").as_slice(),
            )];
            self.publishes(app, config, "ai-gateway-config")?;
            self.load_bundled_translations_from(
                app,
                localization::RESOURCES,
                localization::NAMESPACE,
            )
            .await?;
            self.commands(app, commands::register);
            let repository = app.config()?;
            let config = repository.get("ai_gateway");
            let managed = repository
                .get("ai_gateway.managed_keys")
                .filter(|value| !value.is_null())
                .map(serde_json::from_value::<DatabaseSettings>)
                .transpose()?
                .unwrap_or_default();
            let usage = repository
                .get("ai_gateway.usage")
                .filter(|value| !value.is_null())
                .map(serde_json::from_value::<DatabaseSettings>)
                .transpose()?
                .unwrap_or_default();
            let features = storage::StorageFeatures::new(
                config.as_ref().unwrap_or(&serde_json::Value::Null),
                managed.enabled,
                usage.enabled,
            );
            migrations::register(self, app, &features).await?;
            if config
                .as_ref()
                .and_then(|config| config.get("enabled"))
                .is_some_and(|enabled| enabled != &serde_json::Value::Bool(false))
            {
                let environment = app.make::<Environment>().await?;
                let ai = app.make::<openrust_ai::AiManager>().await?;
                let logger = app.make::<LogManager>().await?.channel(
                    config
                        .as_ref()
                        .and_then(|config| config.get("usage_channel"))
                        .and_then(serde_json::Value::as_str),
                )?;
                let store = if managed.enabled {
                    let connection = app
                        .make::<DatabaseManager>()
                        .await?
                        .connection(managed.connection.as_deref())?;
                    Some(KeyStore::new(connection))
                } else {
                    None
                };
                let usage_store = if usage.enabled {
                    let connection = app
                        .make::<DatabaseManager>()
                        .await?
                        .connection(usage.connection.as_deref())?;
                    Some(UsageStore::new(connection, features))
                } else {
                    None
                };
                if let Some(gateway) = Gateway::configure(
                    config,
                    &environment,
                    &ai,
                    logger,
                    store,
                    usage_store,
                    app.storage_path("framework"),
                )? {
                    let unversioned_paths = gateway.unversioned_paths;
                    let antigravity = gateway.has_antigravity_accounts();
                    let gateway = Arc::new(gateway);
                    if gateway.store_for(storage::StorageFeature::Usage).is_some() {
                        let queue = app.container().make::<openrust::queue::QueueManager>()?;
                        poll_queue::register(&queue, gateway.clone())?;
                        if gateway
                            .store_for(storage::StorageFeature::ImageTasks)
                            .is_some()
                        {
                            protocol::image_tasks::register(&queue, gateway.clone())?;
                        }
                    }
                    app.container().instance(gateway)?;
                    self.load_routes_from(app, protocol::routes)?;
                    if unversioned_paths {
                        self.load_routes_from(app, protocol::unversioned_routes)?;
                    }
                    if antigravity {
                        self.load_routes_from(app, protocol::antigravity::routes)?;
                    }
                }
            }
            Ok(())
        })
    }
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(AiGatewayServiceProvider)]
}
