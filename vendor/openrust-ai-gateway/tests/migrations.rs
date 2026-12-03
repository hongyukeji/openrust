use std::{error::Error, fs};

use openrust::{
    database::{DatabaseManager, migrations::MigrationEntry},
    testing::TestApp,
};
use serde_json::json;

#[path = "../database/migrations/2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs"]
mod batch_migration;
#[path = "../../openrust-ai/database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs"]
mod sdk_migration;

static APPLICATION_MIGRATIONS: &[MigrationEntry] = &[
    MigrationEntry::new(
        "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
        &sdk_migration::Definition,
    ),
    MigrationEntry::new(
        "database/migrations/2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs",
        &batch_migration::Definition,
    ),
];

#[tokio::test]
async fn initial_migrations_publish_apply_and_rollback() -> Result<(), Box<dyn Error + Send + Sync>>
{
    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder
            .with_providers(providers)
            .with_migrations(APPLICATION_MIGRATIONS)
            .with_config(|root, env| {
                let connections = ["keys", "usage", "sdk"].map(|name| {
                    let config = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                        (Some(url), _) => json!({"driver":"pgsql","url":url,
                            "search_path":format!("ai_migration_{name}")}),
                        (_, Some(url)) => json!({"driver":"mysql","url":url,
                            "prefix":format!("{name}_")}),
                        _ => json!({"driver":"sqlite","database":root.join(format!("{name}.sqlite"))}),
                    };
                    (name.to_owned(), config)
                });
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    ("ai_gateway".into(), json!({"enabled":false,"managed_keys":{"enabled":true,"connection":"keys"},"usage":{"enabled":true,"connection":"usage"}})),
                    ("ai".into(), json!({"conversations":{"connection":"sdk","tables":{"conversations":"fixture_conversations","messages":"fixture_messages"}}})),
                    ("database".into(), json!({"default":"usage",
                        "connections":serde_json::Map::from_iter(connections)})),
                ].into())
            })
    })?;
    for file in ["keys.sqlite", "usage.sqlite", "sdk.sqlite"] {
        fs::File::create(app.root().join(file))?;
    }
    app.boot().await?;
    let manager = app.app().make::<DatabaseManager>().await?;
    let keys = manager.connection(Some("keys"))?;
    let usage = manager.connection(Some("usage"))?;
    let sdk = manager.connection(Some("sdk"))?;
    if usage.get_driver_name() == "pgsql" {
        for name in ["keys", "usage", "sdk"] {
            usage
                .statement(&format!("create schema ai_migration_{name}"), &[])
                .await?;
        }
    }
    for tag in ["ai-migrations", "ai-gateway-migrations"] {
        app.artisan(["vendor:publish", "--tag", tag])
            .await
            .assert_successful();
    }
    let published =
        fs::read_dir(app.root().join("database/migrations"))?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(published.len(), 22);
    assert!(published.iter().any(|file| {
        file.file_name() == "2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs"
    }));
    for file in published {
        assert!(fs::read_to_string(file.path())?.contains("pub struct Definition;"));
    }

    for _ in 0..2 {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    }
    let mut keys = keys.get_schema_builder();
    let mut usage = usage.get_schema_builder();
    let mut sdk = sdk.get_schema_builder();
    assert!(keys.has_table("ai_gateway_keys").await?);
    assert!(!usage.has_table("ai_gateway_keys").await?);
    assert!(
        usage
            .has_columns(
                "ai_gateway_usage",
                &[
                    "static_key_scope",
                    "account_budget_id",
                    "background_poll_at"
                ]
            )
            .await?
    );
    assert!(
        usage
            .has_columns("ai_gateway_charges", &["reported_cost_usd"])
            .await?
    );
    assert!(usage.has_table("ai_gateway_cost_pull_checkpoints").await?);
    assert!(
        usage
            .has_columns(
                "ai_gateway_gemini_batches",
                &[
                    "idempotency_scope",
                    "downloaded_at",
                    "output_deleted_at",
                    "parent_id",
                    "result_keys"
                ]
            )
            .await?
    );
    assert!(
        usage
            .has_columns("ai_gateway_image_tasks", &["claim_deadline", "budget_hold"])
            .await?
    );
    assert!(sdk.has_table("fixture_conversations").await?);
    assert!(sdk.has_table("fixture_messages").await?);
    assert!(sdk.has_table("agent_tool_approvals").await?);

    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    assert!(!keys.has_table("ai_gateway_keys").await?);
    assert!(!usage.has_table("ai_gateway_usage").await?);
    assert!(!usage.has_table("ai_gateway_cost_pull_checkpoints").await?);
    assert!(!usage.has_table("ai_gateway_image_tasks").await?);
    assert!(!sdk.has_table("fixture_conversations").await?);
    assert!(!sdk.has_table("fixture_messages").await?);
    assert!(!sdk.has_table("agent_tool_approvals").await?);
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert!(keys.has_table("ai_gateway_keys").await?);
    assert!(usage.has_table("ai_gateway_image_tasks").await?);
    assert!(sdk.has_table("fixture_messages").await?);
    Ok(())
}
