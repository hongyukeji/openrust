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

#[path = "../database/migrations/2026_11_26_000010_add_ai_gateway_account_budgets.rs"]
mod account_budget_migration;
mod accounts;
mod aggregate_costs;
#[path = "../database/migrations/2026_11_26_000011_create_ai_gateway_cost_totals_table.rs"]
mod aggregate_costs_migration;
#[path = "../database/migrations/2026_11_28_000036_create_ai_gateway_ark_video_tasks_table.rs"]
mod ark_video_tasks_migration;
#[path = "../database/migrations/2026_11_27_000023_add_audio_duration_to_ai_gateway_usage.rs"]
mod audio_duration_migration;
#[path = "../database/migrations/2026_11_28_000028_add_background_recovery_to_ai_gateway_usage.rs"]
mod background_recovery_migration;
mod billing;
#[path = "../database/migrations/2026_11_26_000013_create_ai_gateway_charge_adjustments_table.rs"]
mod billing_adjustments_migration;
#[path = "../database/migrations/2026_11_26_000006_create_ai_gateway_charges_table.rs"]
mod billing_migration;
mod budget;
#[path = "../database/migrations/2026_11_26_000009_create_ai_gateway_budgets_table.rs"]
mod budget_migration;
#[path = "../database/migrations/2026_11_26_000014_create_ai_gateway_budget_settlements_table.rs"]
mod budget_settlements_migration;
mod codex_catalog;
mod commands;
mod compatibility;
#[path = "../config/ai_gateway.rs"]
mod configuration;
#[path = "../database/migrations/2026_11_26_000012_create_ai_gateway_cost_pages_tables.rs"]
mod cost_pages_migration;
#[path = "../database/migrations/2026_11_28_000037_create_ai_gateway_cost_pull_checkpoints_table.rs"]
mod cost_pull_checkpoints_migration;
mod gateway;
#[path = "../database/migrations/2026_11_27_000019_add_expiry_to_ai_gateway_gemini_batch_files.rs"]
mod gemini_batch_file_expiry_migration;
#[path = "../database/migrations/2026_11_27_000020_add_parts_to_ai_gateway_gemini_batch_files.rs"]
mod gemini_batch_file_parts_migration;
#[path = "../database/migrations/2026_11_27_000018_create_ai_gateway_gemini_batch_files_table.rs"]
mod gemini_batch_files_migration;
mod gemini_batch_input;
#[path = "../database/migrations/2026_11_26_000017_create_ai_gateway_gemini_batches_table.rs"]
mod gemini_batches_migration;
#[path = "../database/migrations/2026_11_27_000021_create_ai_gateway_gemini_caches_table.rs"]
mod gemini_caches_migration;
#[path = "../database/migrations/2026_11_28_000032_add_downloaded_at_to_ai_gateway_gemini_batches.rs"]
mod image_batch_download_migration;
#[path = "../database/migrations/2026_11_28_000031_add_idempotency_to_ai_gateway_gemini_batches.rs"]
mod image_batch_idempotency_migration;
#[path = "../database/migrations/2026_11_28_000033_add_output_deleted_at_to_ai_gateway_gemini_batches.rs"]
mod image_batch_output_migration;
#[path = "../database/migrations/2026_11_28_000034_add_parent_id_to_ai_gateway_gemini_batches.rs"]
mod image_batch_parent_migration;
#[path = "../database/migrations/2026_11_28_000030_add_claim_deadline_to_ai_gateway_image_tasks.rs"]
mod image_claim_migration;
#[path = "../database/migrations/2026_11_29_000038_add_budget_hold_to_ai_gateway_image_tasks.rs"]
mod image_task_budget_migration;
#[path = "../database/migrations/2026_11_28_000029_create_ai_gateway_image_tasks_table.rs"]
mod image_tasks_migration;
#[path = "../database/migrations/2026_11_27_000024_add_input_characters_to_ai_gateway_usage.rs"]
mod input_characters_migration;
mod invocation;
#[path = "../database/migrations/2026_11_26_000008_add_invocation_to_ai_gateway_usage.rs"]
mod invocation_migration;
#[path = "../database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs"]
mod key_migration;
#[path = "../database/migrations/2026_11_27_000026_create_ai_gateway_live_calls_table.rs"]
mod live_calls_migration;
#[path = "../database/migrations/2026_11_27_000027_add_lifecycle_to_ai_gateway_live_calls.rs"]
mod live_lifecycle_migration;
mod localization;
mod managed_keys;
#[path = "../database/migrations/2026_11_26_000016_add_output_images_to_ai_gateway_usage.rs"]
mod output_images_migration;
mod output_quota;
#[path = "../database/migrations/2026_11_26_000003_create_ai_gateway_output_quota_table.rs"]
mod output_quota_migration;
mod protocol;
mod reconciliation;
#[path = "../database/migrations/2026_11_26_000007_create_ai_gateway_cost_evidence_tables.rs"]
mod reconciliation_migration;
#[path = "../database/migrations/2026_11_26_000015_add_reported_cost_to_ai_gateway_charges.rs"]
mod reported_cost_migration;
mod session_affinity;
mod usage;
#[path = "../database/migrations/2026_11_26_000002_create_ai_gateway_usage_table.rs"]
mod usage_migration;
#[path = "../database/migrations/2026_11_26_000005_add_observation_to_ai_gateway_usage.rs"]
mod usage_observation_migration;
#[path = "../database/migrations/2026_11_27_000022_add_resource_evidence_to_ai_gateway_usage.rs"]
mod usage_resource_evidence_migration;
#[path = "../database/migrations/2026_11_26_000004_add_key_scope_to_ai_gateway_usage.rs"]
mod usage_scope_migration;
#[path = "../database/migrations/2026_11_27_000025_create_ai_gateway_xai_custom_voices_table.rs"]
mod xai_custom_voices_migration;
#[path = "../database/migrations/2026_11_28_000035_create_ai_gateway_xai_video_tasks_table.rs"]
mod xai_video_tasks_migration;

pub use configuration::load as default_config;
use gateway::Gateway;
use managed_keys::KeyStore;
use serde::Deserialize;
use usage::UsageStore;

const KEY_MIGRATION: &str = "database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs";
static KEY_MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs",
    &key_migration::Definition,
)];

const USAGE_MIGRATION: &str =
    "database/migrations/2026_11_26_000002_create_ai_gateway_usage_table.rs";
const OUTPUT_QUOTA_MIGRATION: &str =
    "database/migrations/2026_11_26_000003_create_ai_gateway_output_quota_table.rs";
const USAGE_SCOPE_MIGRATION: &str =
    "database/migrations/2026_11_26_000004_add_key_scope_to_ai_gateway_usage.rs";
const USAGE_OBSERVATION_MIGRATION: &str =
    "database/migrations/2026_11_26_000005_add_observation_to_ai_gateway_usage.rs";
const BILLING_MIGRATION: &str =
    "database/migrations/2026_11_26_000006_create_ai_gateway_charges_table.rs";
const RECONCILIATION_MIGRATION: &str =
    "database/migrations/2026_11_26_000007_create_ai_gateway_cost_evidence_tables.rs";
const INVOCATION_MIGRATION: &str =
    "database/migrations/2026_11_26_000008_add_invocation_to_ai_gateway_usage.rs";
const BUDGET_MIGRATION: &str =
    "database/migrations/2026_11_26_000009_create_ai_gateway_budgets_table.rs";
const ACCOUNT_BUDGET_MIGRATION: &str =
    "database/migrations/2026_11_26_000010_add_ai_gateway_account_budgets.rs";
const AGGREGATE_COSTS_MIGRATION: &str =
    "database/migrations/2026_11_26_000011_create_ai_gateway_cost_totals_table.rs";
const COST_PAGES_MIGRATION: &str =
    "database/migrations/2026_11_26_000012_create_ai_gateway_cost_pages_tables.rs";
const BILLING_ADJUSTMENTS_MIGRATION: &str =
    "database/migrations/2026_11_26_000013_create_ai_gateway_charge_adjustments_table.rs";
const BUDGET_SETTLEMENTS_MIGRATION: &str =
    "database/migrations/2026_11_26_000014_create_ai_gateway_budget_settlements_table.rs";
static USAGE_MIGRATIONS: &[MigrationEntry] = &[
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000002_create_ai_gateway_usage_table.rs",
        &usage_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000003_create_ai_gateway_output_quota_table.rs",
        &output_quota_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000004_add_key_scope_to_ai_gateway_usage.rs",
        &usage_scope_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000005_add_observation_to_ai_gateway_usage.rs",
        &usage_observation_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000006_create_ai_gateway_charges_table.rs",
        &billing_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000007_create_ai_gateway_cost_evidence_tables.rs",
        &reconciliation_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000008_add_invocation_to_ai_gateway_usage.rs",
        &invocation_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000009_create_ai_gateway_budgets_table.rs",
        &budget_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000010_add_ai_gateway_account_budgets.rs",
        &account_budget_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000011_create_ai_gateway_cost_totals_table.rs",
        &aggregate_costs_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000012_create_ai_gateway_cost_pages_tables.rs",
        &cost_pages_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000013_create_ai_gateway_charge_adjustments_table.rs",
        &billing_adjustments_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000014_create_ai_gateway_budget_settlements_table.rs",
        &budget_settlements_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000015_add_reported_cost_to_ai_gateway_charges.rs",
        &reported_cost_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000016_add_output_images_to_ai_gateway_usage.rs",
        &output_images_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000017_create_ai_gateway_gemini_batches_table.rs",
        &gemini_batches_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000018_create_ai_gateway_gemini_batch_files_table.rs",
        &gemini_batch_files_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000019_add_expiry_to_ai_gateway_gemini_batch_files.rs",
        &gemini_batch_file_expiry_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000020_add_parts_to_ai_gateway_gemini_batch_files.rs",
        &gemini_batch_file_parts_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000021_create_ai_gateway_gemini_caches_table.rs",
        &gemini_caches_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000022_add_resource_evidence_to_ai_gateway_usage.rs",
        &usage_resource_evidence_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000023_add_audio_duration_to_ai_gateway_usage.rs",
        &audio_duration_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000024_add_input_characters_to_ai_gateway_usage.rs",
        &input_characters_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000025_create_ai_gateway_xai_custom_voices_table.rs",
        &xai_custom_voices_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000026_create_ai_gateway_live_calls_table.rs",
        &live_calls_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_27_000027_add_lifecycle_to_ai_gateway_live_calls.rs",
        &live_lifecycle_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000028_add_background_recovery_to_ai_gateway_usage.rs",
        &background_recovery_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000029_create_ai_gateway_image_tasks_table.rs",
        &image_tasks_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000030_add_claim_deadline_to_ai_gateway_image_tasks.rs",
        &image_claim_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000031_add_idempotency_to_ai_gateway_gemini_batches.rs",
        &image_batch_idempotency_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000032_add_downloaded_at_to_ai_gateway_gemini_batches.rs",
        &image_batch_download_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000033_add_output_deleted_at_to_ai_gateway_gemini_batches.rs",
        &image_batch_output_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000034_add_parent_id_to_ai_gateway_gemini_batches.rs",
        &image_batch_parent_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000035_create_ai_gateway_xai_video_tasks_table.rs",
        &xai_video_tasks_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000036_create_ai_gateway_ark_video_tasks_table.rs",
        &ark_video_tasks_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_28_000037_create_ai_gateway_cost_pull_checkpoints_table.rs",
        &cost_pull_checkpoints_migration::Definition,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_29_000038_add_budget_hold_to_ai_gateway_image_tasks.rs",
        &image_task_budget_migration::Definition,
    ),
];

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
            self.publishes(
                app,
                &[
                    (
                        KEY_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000001_create_ai_gateway_keys_table.rs"),
                    ),
                    (
                        USAGE_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000002_create_ai_gateway_usage_table.rs"),
                    ),
                    (
                        OUTPUT_QUOTA_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000003_create_ai_gateway_output_quota_table.rs"),
                    ),
                    (
                        USAGE_SCOPE_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000004_add_key_scope_to_ai_gateway_usage.rs"),
                    ),
                    (
                        USAGE_OBSERVATION_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000005_add_observation_to_ai_gateway_usage.rs"),
                    ),
                    (
                        BILLING_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000006_create_ai_gateway_charges_table.rs"),
                    ),
                    (
                        RECONCILIATION_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000007_create_ai_gateway_cost_evidence_tables.rs"),
                    ),
                    (
                        INVOCATION_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000008_add_invocation_to_ai_gateway_usage.rs"),
                    ),
                    (
                        BUDGET_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000009_create_ai_gateway_budgets_table.rs"),
                    ),
                    (
                        ACCOUNT_BUDGET_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000010_add_ai_gateway_account_budgets.rs"),
                    ),
                    (
                        AGGREGATE_COSTS_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000011_create_ai_gateway_cost_totals_table.rs"),
                    ),
                    (
                        COST_PAGES_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000012_create_ai_gateway_cost_pages_tables.rs"),
                    ),
                    (
                        BILLING_ADJUSTMENTS_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000013_create_ai_gateway_charge_adjustments_table.rs"),
                    ),
                    (
                        BUDGET_SETTLEMENTS_MIGRATION,
                        include_bytes!("../database/migrations/2026_11_26_000014_create_ai_gateway_budget_settlements_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_26_000015_add_reported_cost_to_ai_gateway_charges.rs",
                        include_bytes!("../database/migrations/2026_11_26_000015_add_reported_cost_to_ai_gateway_charges.rs"),
                    ),
                    (
                        "database/migrations/2026_11_26_000016_add_output_images_to_ai_gateway_usage.rs",
                        include_bytes!("../database/migrations/2026_11_26_000016_add_output_images_to_ai_gateway_usage.rs"),
                    ),
                    (
                        "database/migrations/2026_11_26_000017_create_ai_gateway_gemini_batches_table.rs",
                        include_bytes!("../database/migrations/2026_11_26_000017_create_ai_gateway_gemini_batches_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000018_create_ai_gateway_gemini_batch_files_table.rs",
                        include_bytes!("../database/migrations/2026_11_27_000018_create_ai_gateway_gemini_batch_files_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000019_add_expiry_to_ai_gateway_gemini_batch_files.rs",
                        include_bytes!("../database/migrations/2026_11_27_000019_add_expiry_to_ai_gateway_gemini_batch_files.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000020_add_parts_to_ai_gateway_gemini_batch_files.rs",
                        include_bytes!("../database/migrations/2026_11_27_000020_add_parts_to_ai_gateway_gemini_batch_files.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000021_create_ai_gateway_gemini_caches_table.rs",
                        include_bytes!("../database/migrations/2026_11_27_000021_create_ai_gateway_gemini_caches_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000022_add_resource_evidence_to_ai_gateway_usage.rs",
                        include_bytes!("../database/migrations/2026_11_27_000022_add_resource_evidence_to_ai_gateway_usage.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000023_add_audio_duration_to_ai_gateway_usage.rs",
                        include_bytes!("../database/migrations/2026_11_27_000023_add_audio_duration_to_ai_gateway_usage.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000024_add_input_characters_to_ai_gateway_usage.rs",
                        include_bytes!("../database/migrations/2026_11_27_000024_add_input_characters_to_ai_gateway_usage.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000025_create_ai_gateway_xai_custom_voices_table.rs",
                        include_bytes!("../database/migrations/2026_11_27_000025_create_ai_gateway_xai_custom_voices_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000026_create_ai_gateway_live_calls_table.rs",
                        include_bytes!("../database/migrations/2026_11_27_000026_create_ai_gateway_live_calls_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_27_000027_add_lifecycle_to_ai_gateway_live_calls.rs",
                        include_bytes!("../database/migrations/2026_11_27_000027_add_lifecycle_to_ai_gateway_live_calls.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000028_add_background_recovery_to_ai_gateway_usage.rs",
                        include_bytes!("../database/migrations/2026_11_28_000028_add_background_recovery_to_ai_gateway_usage.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000029_create_ai_gateway_image_tasks_table.rs",
                        include_bytes!("../database/migrations/2026_11_28_000029_create_ai_gateway_image_tasks_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000030_add_claim_deadline_to_ai_gateway_image_tasks.rs",
                        include_bytes!("../database/migrations/2026_11_28_000030_add_claim_deadline_to_ai_gateway_image_tasks.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000031_add_idempotency_to_ai_gateway_gemini_batches.rs",
                        include_bytes!("../database/migrations/2026_11_28_000031_add_idempotency_to_ai_gateway_gemini_batches.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000032_add_downloaded_at_to_ai_gateway_gemini_batches.rs",
                        include_bytes!("../database/migrations/2026_11_28_000032_add_downloaded_at_to_ai_gateway_gemini_batches.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000033_add_output_deleted_at_to_ai_gateway_gemini_batches.rs",
                        include_bytes!("../database/migrations/2026_11_28_000033_add_output_deleted_at_to_ai_gateway_gemini_batches.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000034_add_parent_id_to_ai_gateway_gemini_batches.rs",
                        include_bytes!("../database/migrations/2026_11_28_000034_add_parent_id_to_ai_gateway_gemini_batches.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000035_create_ai_gateway_xai_video_tasks_table.rs",
                        include_bytes!("../database/migrations/2026_11_28_000035_create_ai_gateway_xai_video_tasks_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000036_create_ai_gateway_ark_video_tasks_table.rs",
                        include_bytes!("../database/migrations/2026_11_28_000036_create_ai_gateway_ark_video_tasks_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_28_000037_create_ai_gateway_cost_pull_checkpoints_table.rs",
                        include_bytes!("../database/migrations/2026_11_28_000037_create_ai_gateway_cost_pull_checkpoints_table.rs"),
                    ),
                    (
                        "database/migrations/2026_11_29_000038_add_budget_hold_to_ai_gateway_image_tasks.rs",
                        include_bytes!("../database/migrations/2026_11_29_000038_add_budget_hold_to_ai_gateway_image_tasks.rs"),
                    ),
                ],
                "ai-gateway-migrations",
            )?;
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
