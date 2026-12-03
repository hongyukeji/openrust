use openrust::{
    database::migrations::{MigrationDefinition, MigrationEntry},
    foundation::Application,
    support::{ProviderResult, ServiceProvider},
};

use crate::storage::{StorageFeature, StorageFeatures};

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

#[path = "../database/migrations/2026_12_03_000001_complete_gateway_vertex_batch_result_keys.rs"]
mod vertex_upgrade;

const LEGACY_USAGE: &str = "2026_11_26_000002_create_ai_gateway_usage_tables";
const LEGACY_BILLING: &str = "2026_11_26_000003_create_ai_gateway_billing_tables";
const LEGACY_RESOURCES: &str = "2026_11_26_000004_create_ai_gateway_resource_tables";
const LEGACY_VERTEX: &str = "2026_11_30_000001_add_vertex_batch_result_keys";

static HISTORICAL: MigrationDefinition = MigrationDefinition::new(|_| {
    Box::pin(async {
        Err(openrust::database::DatabaseError::InvalidMigration(
            "请保留已执行的历史网关迁移",
        ))
    })
});

// 历史合并文件在应用中可能仍可编译。只保留账本识别，以免它们绕过当前的功能选择。
const LEGACY: &[MigrationEntry] = &[
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000002_create_ai_gateway_usage_tables.rs",
        &HISTORICAL,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000003_create_ai_gateway_billing_tables.rs",
        &HISTORICAL,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_26_000004_create_ai_gateway_resource_tables.rs",
        &HISTORICAL,
    ),
    MigrationEntry::new(
        "vendor/openrust-ai-gateway/database/migrations/2026_11_30_000001_add_vertex_batch_result_keys.rs",
        &HISTORICAL,
    ),
];
const VERTEX_UPGRADE: &[MigrationEntry] = &[MigrationEntry::new(
    "vendor/openrust-ai-gateway/database/migrations/2026_12_03_000001_complete_gateway_vertex_batch_result_keys.rs",
    &vertex_upgrade::Definition,
)
.requires_history(LEGACY_RESOURCES)
.covered_by(LEGACY_VERTEX)];

type Sources = &'static [(&'static str, &'static [u8])];

macro_rules! migration_groups {
    ($($group:ident { $($file:literal => $module:ident $(, $legacy:ident)?;)+ })+) => {
        const GROUPS: &[(StorageFeature, &[MigrationEntry], Sources)] = &[
            $((StorageFeature::$group, &[
                $(MigrationEntry::new(
                    concat!("vendor/openrust-ai-gateway/database/migrations/", $file),
                    &$module::Definition,
                )$(.covered_by($legacy))?,)+
            ], &[
                $((
                    concat!("database/migrations/", $file),
                    include_bytes!(concat!("../database/migrations/", $file)),
                ),)+
            ]),)+
        ];
    };
}

migration_groups! {
    Keys {
        "2026_11_26_000001_create_ai_gateway_keys_table.rs" => key_migration;
    }
    Usage {
        "2026_11_26_000002_create_ai_gateway_usage_table.rs" => ai_gateway_usage_migration, LEGACY_USAGE;
    }
    OutputQuota {
        "2026_11_26_000003_create_ai_gateway_output_quota_table.rs" => ai_gateway_output_quota_migration, LEGACY_USAGE;
    }
    Billing {
        "2026_11_26_000004_create_ai_gateway_charges_table.rs" => ai_gateway_charges_migration, LEGACY_BILLING;
        "2026_11_26_000011_create_ai_gateway_charge_adjustments_table.rs" => ai_gateway_charge_adjustments_migration, LEGACY_BILLING;
    }
    Budgets {
        "2026_11_26_000007_create_ai_gateway_budgets_table.rs" => ai_gateway_budgets_migration, LEGACY_BILLING;
        "2026_11_26_000012_create_ai_gateway_budget_settlements_table.rs" => ai_gateway_budget_settlements_migration, LEGACY_BILLING;
    }
    Reconciliation {
        "2026_11_26_000005_create_ai_gateway_cost_reports_table.rs" => ai_gateway_cost_reports_migration, LEGACY_BILLING;
        "2026_11_26_000006_create_ai_gateway_cost_evidence_table.rs" => ai_gateway_cost_evidence_migration, LEGACY_BILLING;
        "2026_11_26_000008_create_ai_gateway_cost_totals_table.rs" => ai_gateway_cost_totals_migration, LEGACY_BILLING;
        "2026_11_26_000009_create_ai_gateway_cost_uploads_table.rs" => ai_gateway_cost_uploads_migration, LEGACY_BILLING;
        "2026_11_26_000010_create_ai_gateway_cost_pages_table.rs" => ai_gateway_cost_pages_migration, LEGACY_BILLING;
        "2026_11_26_000013_create_ai_gateway_cost_pull_checkpoints_table.rs" => ai_gateway_cost_pull_checkpoints_migration, LEGACY_BILLING;
    }
    GeminiBatches {
        "2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs" => ai_gateway_gemini_batches_migration, LEGACY_RESOURCES;
        "2026_11_26_000015_create_ai_gateway_gemini_batch_files_table.rs" => ai_gateway_gemini_batch_files_migration, LEGACY_RESOURCES;
    }
    GeminiCaches {
        "2026_11_26_000016_create_ai_gateway_gemini_caches_table.rs" => ai_gateway_gemini_caches_migration, LEGACY_RESOURCES;
    }
    CustomVoices {
        "2026_11_26_000017_create_ai_gateway_xai_custom_voices_table.rs" => ai_gateway_xai_custom_voices_migration, LEGACY_RESOURCES;
    }
    Live {
        "2026_11_26_000018_create_ai_gateway_live_calls_table.rs" => ai_gateway_live_calls_migration, LEGACY_RESOURCES;
    }
    ImageTasks {
        "2026_11_26_000019_create_ai_gateway_image_tasks_table.rs" => ai_gateway_image_tasks_migration, LEGACY_RESOURCES;
    }
    XaiVideos {
        "2026_11_26_000020_create_ai_gateway_xai_video_tasks_table.rs" => ai_gateway_xai_video_tasks_migration, LEGACY_RESOURCES;
    }
    ArkVideos {
        "2026_11_26_000021_create_ai_gateway_ark_video_tasks_table.rs" => ai_gateway_ark_video_tasks_migration, LEGACY_RESOURCES;
    }

}

pub(crate) async fn register(
    provider: &impl ServiceProvider,
    app: &Application,
    features: &StorageFeatures,
) -> ProviderResult {
    provider
        .load_conditional_package_migrations(app, LEGACY, false)
        .await?;
    provider
        .load_conditional_package_migrations(
            app,
            VERTEX_UPGRADE,
            features.contains(StorageFeature::GeminiBatches),
        )
        .await?;
    for (feature, entries, sources) in GROUPS {
        let enabled = features.contains(*feature);
        provider
            .load_conditional_package_migrations(app, entries, enabled)
            .await?;
        if enabled {
            provider.publishes(app, sources, "ai-gateway-migrations")?;
        }
    }
    Ok(())
}
