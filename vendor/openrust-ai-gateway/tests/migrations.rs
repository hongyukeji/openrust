use std::{error::Error, fs};

use openrust::{
    database::{DatabaseManager, migrations::MigrationEntry},
    foundation::Application,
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
                            "prefix":format!("init_{name}_")}),
                        _ => json!({"driver":"sqlite","database":root.join(format!("{name}.sqlite"))}),
                    };
                    (name.to_owned(), config)
                });
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    ("ai_gateway".into(), json!({
                        "enabled":false,
                        "managed_keys":{"enabled":true,"connection":"keys"},
                        "usage":{"enabled":true,"connection":"usage"},
                        "billing":{"enabled":true,"reconciliation":true},
                        "groups":{"full":{"quota":{},"budget":{}}},
                        "image_tasks_disk":"local",
                        "models":{"full":{
                            "endpoints":["batchGenerateContent","tts","live"],
                            "gemini_cached_contents":true, "xai_video_tasks":true, "ark_video_tasks":true
                        }}
                    })),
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

const TABLES: &[&str] = &[
    "keys",
    "usage",
    "output_quota",
    "charges",
    "cost_reports",
    "cost_evidence",
    "budgets",
    "cost_totals",
    "cost_uploads",
    "cost_pages",
    "charge_adjustments",
    "budget_settlements",
    "cost_pull_checkpoints",
    "gemini_batches",
    "gemini_batch_files",
    "gemini_caches",
    "xai_custom_voices",
    "live_calls",
    "image_tasks",
    "xai_video_tasks",
    "ark_video_tasks",
];

#[tokio::test]
async fn deployment_profiles_publish_and_apply_only_enabled_storage()
-> Result<(), Box<dyn Error + Send + Sync>> {
    static PUBLISHED_OVERRIDE: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/2026_11_26_000014_create_ai_gateway_gemini_batches_table.rs",
        &batch_migration::Definition,
    )];
    for (prefix, gateway, expected) in [
        ("relay_", json!({"enabled":false}), &[][..]),
        (
            "keys_",
            json!({"enabled":false,"managed_keys":{"enabled":true}}),
            &["keys"][..],
        ),
        (
            "usage_",
            json!({"enabled":false,"usage":{"enabled":true}}),
            &["usage"][..],
        ),
        (
            "bill_",
            json!({
                "enabled":false,"usage":{"enabled":true},"billing":{"enabled":true}
            }),
            &["usage", "charges", "charge_adjustments"][..],
        ),
        (
            "budget_",
            json!({
                "enabled":false,"usage":{"enabled":true},"billing":{"enabled":true},
                "accounts":{"premium":{"budget":{}}}
            }),
            &[
                "usage",
                "charges",
                "charge_adjustments",
                "budgets",
                "budget_settlements",
            ][..],
        ),
        (
            "quota_",
            json!({"enabled":false,"usage":{"enabled":true},"groups":{"team":{"quota":{}}}}),
            &["usage", "output_quota"][..],
        ),
        (
            "batch_",
            json!({
                "enabled":false,"usage":{"enabled":true},
                "models":{"embed":{"endpoints":["asyncBatchEmbedContent"]}}
            }),
            &["usage", "gemini_batches", "gemini_batch_files"][..],
        ),
        (
            "full_",
            json!({
                "enabled":false, "managed_keys":{"enabled":true},"usage":{"enabled":true},
                "billing":{"enabled":true,"reconciliation":true},
                "groups":{"full":{"quota":{},"budget":{}}},
                "image_tasks_disk":"local",
                "models":{"full":{
                    "endpoints":["batchGenerateContent","tts","live"],
                    "gemini_cached_contents":true,"xai_video_tasks":true,"ark_video_tasks":true
                }}
            }),
            TABLES,
        ),
    ] {
        let mut app = TestApp::create(|builder| {
            builder.with_providers(openrust_ai_gateway::package_providers())
                .with_migrations(PUBLISHED_OVERRIDE)
                .with_env("GATEWAY_MATRIX_PREFIX", prefix)
                .with_env("GATEWAY_MATRIX_JSON", gateway.to_string())
                .with_config(|root, env| {
                    let prefix = env.get("GATEWAY_MATRIX_PREFIX").unwrap();
                    let connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                        (Some(url), _) => json!({"driver":"pgsql","url":url,"prefix":prefix,"prefix_indexes":true}),
                        (_, Some(url)) => json!({"driver":"mysql","url":url,"prefix":prefix}),
                        _ => json!({"driver":"sqlite","database":root.join("matrix.sqlite")}),
                    };
                    let gateway: serde_json::Value =
                        serde_json::from_str(env.get("GATEWAY_MATRIX_JSON").unwrap()).unwrap();
                    Ok([
                        ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                        ("ai_gateway".into(), gateway),
                        ("database".into(),json!({"default":"fixture","connections":{"fixture":connection}})),
                    ].into())
                })
        })?;
        fs::File::create(app.root().join("matrix.sqlite"))?;
        for _ in 0..2 {
            app.artisan(["vendor:publish", "--tag=ai-gateway-migrations"])
                .await
                .assert_successful();
            app.artisan(["migrate", "--force"])
                .await
                .assert_successful();
        }
        let dir = app.root().join("database/migrations");
        let published = if dir.is_dir() {
            fs::read_dir(dir)?.count()
        } else {
            0
        };
        assert_eq!(published, expected.len(), "{prefix}");
        let db = app
            .app()
            .make::<DatabaseManager>()
            .await?
            .connection(None)?;
        let mut schema = db.get_schema_builder();
        for name in TABLES {
            assert_eq!(
                schema.has_table(&format!("ai_gateway_{name}")).await?,
                expected.contains(name),
                "{prefix}{name}"
            );
        }
        assert_eq!(
            db.table("migrations").count_column("*").await?,
            expected.len() as u64
        );
        app.artisan(["migrate:rollback", "--force"])
            .await
            .assert_successful();
        for name in expected {
            assert!(
                !schema.has_table(&format!("ai_gateway_{name}")).await?,
                "{prefix}{name}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn cached_configuration_keeps_the_migration_selection()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let directory = tempfile::tempdir()?;
    let cache = directory.path().join("storage/framework/config.json");
    fs::create_dir_all(cache.parent().unwrap())?;
    let database = directory.path().join("cached.sqlite");
    fs::File::create(&database)?;
    serde_json::to_writer(
        fs::File::create(&cache)?,
        &json!({
            "app":{"locale":"en","fallback_locale":"en"},
            "ai_gateway":{"enabled":false,"usage":{"enabled":true}},
            "database":{
                "default":"fixture",
                "connections":{"fixture":{"driver":"sqlite","database":database}}
            }
        }),
    )?;

    let root = directory.path().canonicalize()?;
    let application = || {
        Application::configure_at(root.clone())
            .with_providers(openrust_ai_gateway::package_providers())
            .with_config(|_, _| {
                Ok([(
                    "ai_gateway".into(),
                    json!({"enabled":false,"managed_keys":{"enabled":true}}),
                )]
                .into())
            })
            .try_create()
    };
    let mut cached = application()?;
    cached.boot().await?;
    assert!(cached.configuration_is_cached());
    assert_eq!(
        cached
            .handle_command(&["migrate".into(), "--force".into()])
            .await?,
        0
    );
    let mut reader = application()?;
    reader.boot().await?;
    assert!(reader.configuration_is_cached());
    let db = reader.make::<DatabaseManager>().await?.connection(None)?;
    assert!(
        db.get_schema_builder()
            .has_table("ai_gateway_usage")
            .await?
    );
    assert!(!db.get_schema_builder().has_table("ai_gateway_keys").await?);
    assert_eq!(db.table("migrations").count_column("*").await?, 1);
    Ok(())
}
