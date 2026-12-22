use openrust::{
    database::{Connection, Transaction, migrations::MigrationEntry, query::Record},
    support::facades::Db,
    testing::TestApp,
};
use openrust_webhook_client::{WebhookVersionTable, advance_version};
use serde_json::json;

const PROJECTIONS: &str = "order_projections";

fn snapshot(version: i64, contents: &str) -> Record {
    Record::from([
        ("order_id".into(), "42".into()),
        ("version".into(), version.into()),
        ("snapshot".into(), contents.into()),
    ])
}

async fn store_snapshot(
    tx: &mut Transaction,
    version: i64,
    contents: &str,
) -> openrust::Result<()> {
    tx.table(PROJECTIONS)
        .upsert(
            &[snapshot(version, contents)],
            &["order_id"],
            Some(&["version", "snapshot"]),
        )
        .await?;
    Ok(())
}

async fn assert_snapshot(db: &Connection, version: i64, contents: &str) -> openrust::Result<()> {
    let order = || db.table(PROJECTIONS).r#where("order_id", "=", "42");
    assert_eq!(order().value::<i64>("version").await?, Some(version));
    assert_eq!(
        order().value::<String>("snapshot").await?.as_deref(),
        Some(contents)
    );
    Ok(())
}

#[tokio::test]
async fn snapshots_are_monotonic_scoped_and_rollback_safe() -> openrust::Result<()> {
    static TABLES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_versions.rs",
        &WebhookVersionTable,
    )];
    let mut app=TestApp::create(|builder|builder.with_config(|root,_|{
        let path=root.join("ordering.sqlite");
        std::fs::write(&path,[]).unwrap();
        let db=std::env::var("TEST_MYSQL_URL").or_else(|_|std::env::var("TEST_POSTGRES_URL"))
            .map(|url|json!({"url":url,"prefix":"ordering_test_"})).unwrap_or_else(|_|json!({"driver":"sqlite","database":path}));
        Ok([("app".into(),json!({"locale":"en"})),("database".into(),json!({"default":"test","connections":{"test":db},"migrations":{"table":"history"}}))].into())
    }).with_migrations(TABLES)).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app.app().scope(async { Db::connection(None) }).await?;
    let db = &db;
    db.get_schema_builder()
        .create(PROJECTIONS, |table| {
            table.string("order_id", 20).primary();
            table.big_integer("version");
            table.text("snapshot");
        })
        .await?;
    let apply = |version, contents: &'static str| async move {
        let mut tx = db.begin_transaction().await?;
        let applied = advance_version(&mut tx, "Tenant", "orders", "42", version).await?;
        if applied {
            store_snapshot(&mut tx, version, contents).await?;
        }
        tx.commit().await?;
        Ok::<_, openrust::Error>(applied)
    };
    let (a, b) = tokio::join!(apply(8, "first snapshot"), apply(8, "duplicate snapshot"));
    let (a, b) = (a?, b?);
    assert_ne!(a, b);
    let accepted = if a {
        "first snapshot"
    } else {
        "duplicate snapshot"
    };
    assert_snapshot(db, 8, accepted).await?;
    assert!(!apply(7, "older snapshot").await?);
    assert_snapshot(db, 8, accepted).await?;

    let mut tx = db.begin_transaction().await?;
    assert!(advance_version(&mut tx, "Tenant", "orders", "42", 12).await?);
    store_snapshot(&mut tx, 12, "uncommitted snapshot").await?;
    assert!(
        tx.table(PROJECTIONS)
            .insert(&[snapshot(12, "conflicting business write")])
            .await
            .is_err()
    );
    tx.roll_back(None).await?;
    assert_snapshot(db, 8, accepted).await?;
    assert!(apply(9, "snapshot after rollback").await?);
    assert_snapshot(db, 9, "snapshot after rollback").await?;

    let (lower, higher) = tokio::join!(apply(10, "version ten"), apply(11, "version eleven"));
    lower?;
    assert!(higher?);
    assert_snapshot(db, 11, "version eleven").await?;

    let mut tx = db.begin_transaction().await?;
    for (scope, source, id) in [
        ("tenant", "orders", "42"),
        ("Tenant", "orders", "43"),
        ("Tenant", "Orders", "42"),
        ("Tenantorder", "s", "42"),
    ] {
        assert!(advance_version(&mut tx, scope, source, id, 0).await?);
    }
    assert!(
        advance_version(&mut tx, "Tenant", "orders", "42", -1)
            .await
            .is_err()
    );
    tx.commit().await?;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_failed();
    assert!(!apply(9, "stale after refused rollback").await?);
    assert_snapshot(db, 11, "version eleven").await?;
    db.table("webhook_stream_versions").delete().await?;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    db.get_schema_builder().drop_if_exists(PROJECTIONS).await?;
    Ok(())
}
