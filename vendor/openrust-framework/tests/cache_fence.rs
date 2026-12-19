use openrust::{
    cache::fence::{Fence, FenceTable},
    database::migrations::MigrationEntry,
    support::facades::Db,
    testing::TestApp,
};
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn expired_fence_cannot_write_refresh_or_release_after_takeover() -> openrust::Result<()> {
    static TABLES: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/0001_fence.rs",
        &FenceTable,
    )];
    let mut app = TestApp::create(|b| {
        b.with_config(|root,_|{
        let path=root.join("fence.sqlite");
        std::fs::write(&path,[]).unwrap();
        let db=std::env::var("TEST_MYSQL_URL").or_else(|_|std::env::var("TEST_POSTGRES_URL"))
            .map(|url|json!({"url":url,"prefix":"fence_test_"})).unwrap_or_else(|_|json!({"driver":"sqlite","database":path}));
        Ok([("app".into(),json!({"locale":"en"})),("database".into(),json!({"default":"test","connections":{"test":db},"migrations":{"table":"history"}}))].into())
    }).with_migrations(TABLES)
    }).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app.app().scope(async { Db::connection(None) }).await?;
    let ttl = Duration::from_secs(10);
    let key = "orders:33";
    let first = Fence::acquire(&db, key, ttl).await?.unwrap();
    assert!(Fence::acquire(&db, key, ttl).await?.is_none());
    assert!(first.refresh(Duration::from_millis(100)).await?);
    tokio::time::sleep(Duration::from_millis(160)).await;
    assert!(!first.refresh(ttl).await?);
    let (a, b) = tokio::join!(Fence::acquire(&db, key, ttl), Fence::acquire(&db, key, ttl));
    let (a, b) = (a?, b?);
    assert_ne!(a.is_some(), b.is_some());
    let next = a.or(b).unwrap();
    assert_eq!(next.generation(), first.generation() + 1);
    assert!(!first.release().await?);
    let mut tx = db.begin_transaction().await?;
    assert!(!first.guard(&mut tx).await?);
    assert!(next.guard(&mut tx).await?);
    tx.commit().await?;
    assert!(next.release().await?);
    let last = Fence::acquire(&db, key, ttl).await?.unwrap();
    assert!(last.generation() > next.generation());
    assert!(last.release().await?);
    db.table("cache_fences")
        .r#where("resource", "=", key)
        .delete()
        .await?;
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    Ok(())
}
