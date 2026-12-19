use openrust::{database::migrations::MigrationEntry, support::facades::Db, testing::TestApp};
use openrust_webhook_client::{WebhookVersionTable, advance_version};
use serde_json::json;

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
    let apply = |version| async move {
        let mut tx = db.begin_transaction().await?;
        let applied = advance_version(&mut tx, "Tenant", "orders", "42", version).await?;
        tx.commit().await?;
        Ok::<_, openrust_webhook_client::Error>(applied)
    };
    let (a, b) = tokio::join!(apply(8), apply(8));
    assert_ne!(a?, b?);
    assert!(!apply(7).await?);
    let mut tx = db.begin_transaction().await?;
    assert!(advance_version(&mut tx, "Tenant", "orders", "42", 12).await?);
    tx.roll_back(None).await?;
    assert!(apply(9).await?);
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
    assert!(!apply(9).await?);
    db.table("webhook_stream_versions").delete().await?;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    Ok(())
}
