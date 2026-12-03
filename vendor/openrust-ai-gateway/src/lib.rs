//! 可独立启用的 AI 协议网关。
#![forbid(unsafe_code)]

use std::sync::Arc;

use openrust::{
    config::Environment,
    contracts::{container::Container as _, foundation::Application as _},
    database::{DatabaseManager, migrations::MigrationEntry},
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
mod protocol;
mod reconciliation;
mod session_affinity;
mod usage;

#[path = "../database/migrations/2026_11_26_000021_create_ai_gateway_ark_video_tasks_table.rs"]
mod ai_gateway_ark_video_tasks_migration;
#[path = "../database/migrations/2026_11_26_000012_create_ai_gateway_budget_settlements_table.rs"]
mod ai_gateway_budget_settlements_migration;
#[path = "../database/migrations/2026_11_26_000007_create_ai_gateway_budgets_table.rs"]
mod ai_gateway_budgets_migration;
#[path = "../database/migrations/2026_11_26_000011_create_ai_gateway_charge_adjustments_table.rs"]
mod ai_gateway_charge_adjustments_migration;
#[path = "../database/migrations/2026_11_26_000004_create_ai_gateway_charges_table.rs"]
mod ai_gateway_charges_migration;
#[path = "../database/migrations/2026_11_26_000006_create_ai_gateway_cost_evidence_table.rs"]
mod ai_gateway_cost_evidence_migration;
#[path = "../database/migrations/2026_11_26_000010_create_ai_gateway_cost_pages_table.rs"]
mod ai_gateway_cost_pages_migration;
#[path = "../database/migrations/2026_11_26_000013_create_ai_gateway_cost_pull_checkpoints_table.rs"]
mod ai_gateway_cost_pull_checkpoints_migration;
#[path = "../database/migrations/2026_11_26_000005_create_ai_gateway_cost_reports_table.rs"]
mod ai_gateway_cost_reports_migration;
#[path = "../database/migrations/2026_11_26_000008_create_ai_gateway_cost_totals_table.rs"]
mod ai_gateway_cost_totals_migration;
#[path = "../database/migrations/2026_11_26_000009_create_ai_gateway_cost_uploads_table.rs"]
mod ai_gateway_cost_uploads_migration;
#[path = "../database/migrations/2026_11_26_000015_create_ai_gateway_gemini_batch_files_table.rs"]
mod ai_gateway_gemini_batch_files_migration;
#[path = "../database/migrations/2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs"]
mod ai_gateway_gemini_batches_migration;
#[path = "../database/migrations/2026_11_26_000016_create_ai_gateway_gemini_caches_table.rs"]
mod ai_gateway_gemini_caches_migration;
#[path = "../database/migrations/2026_11_26_000019_create_ai_gateway_image_tasks_table.rs"]
mod ai_gateway_image_tasks_migration;
#[path = "../database/migrations/2026_11_26_000018_create_ai_gateway_live_calls_table.rs"]
mod ai_gateway_live_calls_migration;
#[path = "../database/migrations/2026_11_26_000003_create_ai_gateway_output_quota_table.rs"]
mod ai_gateway_output_quota_migration;
#[path = "../database/migrations/2026_11_26_000002_create_ai_gateway_usage_table.rs"]
mod ai_gateway_usage_migration;
#[path = "../database/migrations/2026_11_26_000017_create_ai_gateway_xai_custom_voices_table.rs"]
mod ai_gateway_xai_custom_voices_migration;
#[path = "../database/migrations/2026_11_26_000020_create_ai_gateway_xai_video_tasks_table.rs"]
mod ai_gateway_xai_video_tasks_migration;
#[path = "../database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs"]
mod key_migration;

pub use configuration::load as default_config;
use gateway::Gateway;
use managed_keys::KeyStore;
use serde::Deserialize;
use usage::UsageStore;

static KEY_MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs",
    &key_migration::Definition,
)];

// 用同一清单生成编译注册和可发布源码，保留具名用量连接。
macro_rules! usage_migrations {
    ($($file:literal => $module:ident),+ $(,)?) => {
        static USAGE_MIGRATIONS: &[MigrationEntry] = &[
            $(MigrationEntry::new(
                concat!("vendor/openrust-ai-gateway/database/migrations/", $file),
                &$module::Definition,
            ),)+
        ];
        static PUBLISHED_MIGRATIONS: &[(&str, &[u8])] = &[
            (
                "database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs",
                include_bytes!("../database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs"),
            ),
            $((
                concat!("database/migrations/", $file),
                include_bytes!(concat!("../database/migrations/", $file)),
            ),)+
        ];
    };
}

usage_migrations!(
    "2026_11_26_000002_create_ai_gateway_usage_table.rs" => ai_gateway_usage_migration,
    "2026_11_26_000003_create_ai_gateway_output_quota_table.rs" => ai_gateway_output_quota_migration,
    "2026_11_26_000004_create_ai_gateway_charges_table.rs" => ai_gateway_charges_migration,
    "2026_11_26_000005_create_ai_gateway_cost_reports_table.rs" => ai_gateway_cost_reports_migration,
    "2026_11_26_000006_create_ai_gateway_cost_evidence_table.rs" => ai_gateway_cost_evidence_migration,
    "2026_11_26_000007_create_ai_gateway_budgets_table.rs" => ai_gateway_budgets_migration,
    "2026_11_26_000008_create_ai_gateway_cost_totals_table.rs" => ai_gateway_cost_totals_migration,
    "2026_11_26_000009_create_ai_gateway_cost_uploads_table.rs" => ai_gateway_cost_uploads_migration,
    "2026_11_26_000010_create_ai_gateway_cost_pages_table.rs" => ai_gateway_cost_pages_migration,
    "2026_11_26_000011_create_ai_gateway_charge_adjustments_table.rs" => ai_gateway_charge_adjustments_migration,
    "2026_11_26_000012_create_ai_gateway_budget_settlements_table.rs" => ai_gateway_budget_settlements_migration,
    "2026_11_26_000013_create_ai_gateway_cost_pull_checkpoints_table.rs" => ai_gateway_cost_pull_checkpoints_migration,
    "2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs" => ai_gateway_gemini_batches_migration,
    "2026_11_26_000015_create_ai_gateway_gemini_batch_files_table.rs" => ai_gateway_gemini_batch_files_migration,
    "2026_11_26_000016_create_ai_gateway_gemini_caches_table.rs" => ai_gateway_gemini_caches_migration,
    "2026_11_26_000017_create_ai_gateway_xai_custom_voices_table.rs" => ai_gateway_xai_custom_voices_migration,
    "2026_11_26_000018_create_ai_gateway_live_calls_table.rs" => ai_gateway_live_calls_migration,
    "2026_11_26_000019_create_ai_gateway_image_tasks_table.rs" => ai_gateway_image_tasks_migration,
    "2026_11_26_000020_create_ai_gateway_xai_video_tasks_table.rs" => ai_gateway_xai_video_tasks_migration,
    "2026_11_26_000021_create_ai_gateway_ark_video_tasks_table.rs" => ai_gateway_ark_video_tasks_migration,
);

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
        if gateway.usage_store.is_none()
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
            // 应用按文件名覆盖包迁移，发布时保留原始文件名。
            self.publishes(app, PUBLISHED_MIGRATIONS, "ai-gateway-migrations")?;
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
            if managed.enabled {
                self.load_migrations_with_application_overrides(app, KEY_MIGRATIONS)
                    .await?;
            }
            let usage = repository
                .get("ai_gateway.usage")
                .filter(|value| !value.is_null())
                .map(serde_json::from_value::<DatabaseSettings>)
                .transpose()?
                .unwrap_or_default();
            if usage.enabled {
                self.load_migrations_with_application_overrides(app, USAGE_MIGRATIONS)
                    .await?;
            }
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
                    Some(UsageStore::new(connection))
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
                    app.container().instance(Arc::new(gateway))?;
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
