#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#[path = "../database/migrations/2026_11_25_000011_create_webhook_attachment_staging_table.rs"]
mod attachment_migration;
#[path = "../database/migrations/2026_11_25_000006_create_webhook_processing_attempts_table.rs"]
mod attempt_migration;
#[path = "../config/webhook_client.rs"]
mod configuration;
mod console;
mod contracts;
#[path = "../database/migrations/2026_11_25_000016_add_webhook_deferred_key.rs"]
mod deferred_key_migration;
#[path = "../database/migrations/2026_11_25_000013_create_webhook_dispatch_intents_table.rs"]
mod dispatch_intents_migration;
mod error;
mod factories;
pub mod hints;
#[path = "../database/migrations/2026_11_25_000009_create_webhook_hints_table.rs"]
mod hints_migration;
pub mod http;
#[path = "../database/migrations/2026_11_25_000004_create_webhook_event_receipts_table.rs"]
mod identity_migration;
pub mod jobs;
pub mod replay;
#[path = "../database/migrations/2026_11_25_000015_create_webhook_replays_table.rs"]
mod replay_migration;
mod retention;
mod routes;
#[path = "../database/migrations/2026_12_26_000001_add_webhook_terminal_replay_source.rs"]
mod terminal_replay_migration;
pub use routes::{WebhookRouteOptions, WebhookRouter, WebhookRoutes};
pub mod events;
#[path = "../database/migrations/2026_11_25_000001_create_webhook_calls_table.rs"]
mod migration;
pub mod models;
mod payload;
mod processor;
mod signature_validator;
mod storage;
pub mod verification;
#[path = "../database/migrations/2026_11_25_000010_create_webhook_verification_audits_table.rs"]
mod verification_migration;
mod webhook_config;

use openrust::database::{
    DatabaseFuture, DatabaseResult,
    migrations::{Migration, MigrationContext},
};

/// 创建接收记录表的独立迁移入口。
pub struct CreateWebhookCallsTable;

impl Migration for CreateWebhookCallsTable {
    fn __uses_transaction_callback(&self) -> bool {
        migration::MIGRATION.__uses_transaction_callback()
    }

    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        migration::MIGRATION.up(context)
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        migration::MIGRATION.down(context)
    }
}

pub use processor::{VerifiedWebhook, WebhookJobDispatcher, WebhookProcessor, WebhookRuntime};
pub use storage::{
    AttachmentCleanupReport, DatabaseWebhookStore, DispatchBacklog, HintDiagnostics,
    ProcessingAttempt, ProcessingAttemptsPage, ReceiptDiagnostics, ReceiptDispatchMode,
    ReceiptPersistence, ReceiptState, WebhookStore, WebhookVersionTable, advance_version,
};

pub use contracts::{
    DefaultRespondsTo, ProcessEverythingWebhookProfile, RespondsToWebhook, SignatureValidator,
    WebhookProfile, WebhookRequest,
};
pub use error::{Error, Result};
pub use signature_validator::{DefaultSignatureValidator, StandardSignatureValidator};
pub use webhook_config::{WebhookConfig, WebhookConfigRepository};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;

pub struct WebhookClientServiceProvider;
impl ServiceProvider for WebhookClientServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(env)?, "webhook-client")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            factories::defaults(app.container())?;
            app.container()
                .scoped::<WebhookConfigRepository, _>(|container| {
                    let config =
                        container.get::<dyn openrust::contracts::config::Repository>("config")?;
                    let env = container.make::<openrust::config::Environment>()?;
                    let value = config.get("webhook-client").ok_or_else(|| {
                        openrust::contracts::container::BindingResolutionError::FactoryFailed {
                            service: "webhook-client",
                            source: Box::new(Error::InvalidConfig("webhook-client")),
                        }
                    })?;
                    WebhookConfigRepository::from_configuration(&value, env)
                        .map(Arc::new)
                        .map_err(|source| {
                            openrust::contracts::container::BindingResolutionError::FactoryFailed {
                                service: "webhook-client",
                                source: Box::new(source),
                            }
                        })
                })?;
            app.container().bind::<WebhookConfig, _>(|container| {
                let name = openrust::support::facades::Route::current_route_name()?;
                let config =
                    container.get::<dyn openrust::contracts::config::Repository>("config")?;
                let unique = routes::unique_token(config.as_ref()).map_err(|source| {
                    openrust::contracts::container::BindingResolutionError::FactoryFailed {
                        service: "webhook-client",
                        source: Box::new(source),
                    }
                })?;
                container
                    .make::<WebhookConfigRepository>()?
                    .get_config_for_route(name.as_deref(), unique)
                    .map_err(|source| {
                        openrust::contracts::container::BindingResolutionError::FactoryFailed {
                            service: "webhook-client",
                            source: Box::new(source),
                        }
                    })
            })?;
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.load_migrations_with_application_overrides(app, Self::migrations())
                .await?;
            self.publishes(app, MIGRATION_SOURCES, "webhook-client-migrations")?;
            self.commands(app, console::register);
            app.make::<openrust::database::eloquent::ModelPruners>()
                .await?
                .register(
                    retention::MODEL,
                    "vendor/openrust-webhook-client/src/models.rs",
                    &retention::PruneWebhookCalls,
                )?;
            self.publishes(
                app,
                &[(
                    "config/webhook_client.rs",
                    include_bytes!("../config/webhook_client.rs"),
                )],
                "webhook-client-config",
            )?;
            Ok(())
        })
    }
}
openrust::compiled_migration_assets!("webhook-client";
    "2026_11_25_000001_create_webhook_calls_table.rs" => migration,
    "2026_11_25_000004_create_webhook_event_receipts_table.rs" => identity_migration,
    "2026_11_25_000006_create_webhook_processing_attempts_table.rs" => attempt_migration,
    "2026_11_25_000009_create_webhook_hints_table.rs" => hints_migration,
    "2026_11_25_000010_create_webhook_verification_audits_table.rs" => verification_migration,
    "2026_11_25_000011_create_webhook_attachment_staging_table.rs" => attachment_migration,
    "2026_11_25_000013_create_webhook_dispatch_intents_table.rs" => dispatch_intents_migration,
    "2026_11_25_000015_create_webhook_replays_table.rs" => replay_migration,
    "2026_11_25_000016_add_webhook_deferred_key.rs" => deferred_key_migration,
    "2026_12_26_000001_add_webhook_terminal_replay_source.rs" => terminal_replay_migration,
);

impl WebhookClientServiceProvider {
    pub fn migrations() -> &'static [openrust::database::migrations::MigrationEntry] {
        MIGRATION_ENTRIES
    }
}
pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(WebhookClientServiceProvider)]
}
