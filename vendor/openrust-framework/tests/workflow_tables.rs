use std::{collections::BTreeMap, path::Path};

use openrust::{
    config::workflow::DatabaseStore as WorkflowSettings,
    time::Timestamp,
    workflow::{
        RunId, Status,
        store::{Claim, Created, DatabaseStore, NewRun},
    },
};
use openrust::{
    config::{ConfigError, Environment, Value},
    database::{DatabaseManager, migrations::MigrationEntry},
    testing::TestApp,
};
use serde_json::json;

mod migration {
    openrust::workflow::tables!();
}

static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/0001_create_workflow_tables.rs",
    &migration::Definition,
)];

fn config(root: &Path, url: Option<String>) -> Result<BTreeMap<String, Value>, ConfigError> {
    let connection = if let Some(url) = &url {
        json!({"url":url, "prefix":"workflow_fixture_"})
    } else {
        let path = root.join("workflow.sqlite");
        std::fs::write(&path, []).unwrap();
        json!({"driver":"sqlite", "database":path})
    };
    Ok([
                ("app".into(), json!({"env":"testing","locale":"en","fallback_locale":"en"})),
                ("database".into(), json!({"default":"test", "connections":{"test":connection}, "migrations":{"table":"history"}})),
            ].into())
}

async fn verify_tables(
    load: fn(&Path, &Environment) -> Result<BTreeMap<String, Value>, ConfigError>,
) {
    let mut app =
        TestApp::create(|builder| builder.with_config(load).with_migrations(MIGRATIONS)).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let store = DatabaseStore::new(db.clone(), WorkflowSettings::new()).unwrap();
    let now = Timestamp::now();
    let run = || {
        NewRun::__starting(
            RunId::generate(),
            "fixture".into(),
            "{}".into(),
            "{}".into(),
            ("database".into(), "default".into()),
            now,
        )
    };
    let mut first = run();
    let id = first.id;
    first.unique = Some("unique-workflow".into());
    first.tokens.push("workflow-token".into());
    first.attributes.insert("tenant".into(), "fixture".into());
    assert_eq!(store.create(first).await.unwrap(), Created::Saved);
    let mut duplicate = run();
    duplicate.unique = Some("unique-workflow".into());
    assert_eq!(
        store.create(duplicate).await.unwrap(),
        Created::Existing(id)
    );
    let mut conflict = run();
    let conflict_id = conflict.id;
    conflict.tokens.push("workflow-token".into());
    assert!(
        matches!(store.create(conflict).await.unwrap(), Created::Taken { owner, .. } if owner == id)
    );
    assert!(store.find(conflict_id).await.unwrap().is_none());
    let stored = store.find(id).await.unwrap().unwrap();
    assert_eq!(stored.status, Status::Pending);
    assert_eq!(stored.attributes["tenant"], "fixture");
    assert!(matches!(
        store
            .claim(id, std::time::Duration::from_secs(60))
            .await
            .unwrap(),
        Claim::Claimed { .. }
    ));
    assert_eq!(
        store
            .claim(id, std::time::Duration::from_secs(60))
            .await
            .unwrap(),
        Claim::Held
    );
    assert_eq!(
        store.find(id).await.unwrap().unwrap().status,
        Status::Running
    );
    let mut schema = db.get_schema_builder();
    let tables: [(&str, &[&str], &[&str]); 5] = [
        (
            "workflow_runs",
            &[
                "id",
                "workflow",
                "input",
                "context",
                "connection",
                "queue",
                "status",
                "output",
                "error",
                "wake_at",
                "leased_until",
                "lease_token",
                "created_at",
                "finished_at",
                "unique_key",
                "purge_data",
            ],
            &["id"],
        ),
        (
            "workflow_steps",
            &[
                "id",
                "run_id",
                "kind",
                "name",
                "status",
                "tries",
                "output",
                "error",
                "wake_at",
                "started_at",
                "finished_at",
            ],
            &["id"],
        ),
        (
            "workflow_waits",
            &["token", "run_id", "number", "resumed_at"],
            &["token"],
        ),
        (
            "workflow_resumes",
            &["run_id", "token", "number", "value", "created_at"],
            &["run_id", "token", "number"],
        ),
        (
            "workflow_attributes",
            &["run_id", "name", "value"],
            &["run_id", "name"],
        ),
    ];
    for (table, columns, key) in tables {
        assert!(schema.has_columns(table, columns).await.unwrap(), "{table}");
        let indexes = schema.get_indexes(table).await.unwrap();
        assert!(
            indexes.iter().any(|index| index.primary
                && index
                    .columns
                    .iter()
                    .map(|column| column.as_deref().unwrap())
                    .eq(key.iter().copied())),
            "{table}: {indexes:?}"
        );
    }
    for (table, key) in [
        ("workflow_runs", &["unique_key"][..]),
        ("workflow_steps", &["run_id", "kind", "name"][..]),
    ] {
        let indexes = schema.get_indexes(table).await.unwrap();
        assert!(
            indexes.iter().any(|index| index.unique
                && index
                    .columns
                    .iter()
                    .map(|column| column.as_deref().unwrap())
                    .eq(key.iter().copied())),
            "{table}: {indexes:?}"
        );
    }
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    for (table, _, _) in tables {
        assert!(!schema.has_table(table).await.unwrap(), "{table}");
    }
}

#[tokio::test]
async fn workflow_tables_on_sqlite() {
    verify_tables(|root, _| config(root, None)).await;
}

#[tokio::test]
async fn workflow_tables_on_mysql() {
    let url = std::env::var("TEST_WORKFLOW_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_WORKFLOW_MYSQL").is_none());
    if url.is_some() {
        verify_tables(|root, _| {
            config(
                root,
                Some(std::env::var("TEST_WORKFLOW_MYSQL_URL").unwrap()),
            )
        })
        .await;
    }
}

#[tokio::test]
async fn workflow_tables_on_postgres() {
    let url = std::env::var("TEST_WORKFLOW_POSTGRES_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_WORKFLOW_POSTGRES").is_none());
    if url.is_some() {
        verify_tables(|root, _| {
            config(
                root,
                Some(std::env::var("TEST_WORKFLOW_POSTGRES_URL").unwrap()),
            )
        })
        .await;
    }
}
