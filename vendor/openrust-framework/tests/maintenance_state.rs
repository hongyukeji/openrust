use std::{collections::BTreeMap, path::Path};

use openrust::foundation::Application;
use serde_json::{Map, json};

async fn file_application(root: &Path) -> Application {
    let mut app = Application::configure_at(root.into()).create();
    app.boot().await.unwrap();
    app
}

#[tokio::test]
async fn file_maintenance_is_atomic_shared_by_root_and_reports_invalid_payload() {
    let root = tempfile::tempdir().unwrap();
    let unrelated = tempfile::tempdir().unwrap();
    let first = file_application(root.path()).await;
    let second = file_application(root.path()).await;
    let unrelated_app = file_application(unrelated.path()).await;
    let first_mode = first.maintenance_mode().unwrap();
    let second_mode = second.maintenance_mode().unwrap();

    let initial = Map::from_iter([("status".into(), json!(503))]);
    first_mode.activate(&initial).await.unwrap();
    assert!(second.is_down_for_maintenance().await.unwrap());
    assert_eq!(second_mode.data().await.unwrap(), Some(initial));
    assert!(!unrelated_app.is_down_for_maintenance().await.unwrap());

    let next = Map::from_iter([("status".into(), json!(503)), ("retry".into(), json!(20))]);
    let alternate = Map::from_iter([("status".into(), json!(502)), ("retry".into(), json!(30))]);
    for _ in 0..32 {
        let (one, two) = tokio::join!(first_mode.activate(&next), second_mode.activate(&alternate));
        one.unwrap();
        two.unwrap();
        let current = first_mode.data().await.unwrap().unwrap();
        assert!(current == next || current == alternate);
    }

    std::fs::write(root.path().join("storage/framework/down"), b"{").unwrap();
    assert!(second.is_down_for_maintenance().await.unwrap());
    assert!(second_mode.data().await.is_err());
    first_mode.deactivate().await.unwrap();
    assert!(!second.is_down_for_maintenance().await.unwrap());
}

#[cfg(windows)]
#[tokio::test]
async fn file_maintenance_reports_a_persistent_sharing_error_and_keeps_the_previous_payload() {
    use openrust::foundation::maintenance::MaintenanceError;
    use std::os::windows::fs::OpenOptionsExt as _;

    let root = tempfile::tempdir().unwrap();
    let app = file_application(root.path()).await;
    let mode = app.maintenance_mode().unwrap();
    let previous = Map::from_iter([("status".into(), json!(503))]);
    let update = Map::from_iter([("status".into(), json!(502))]);
    mode.activate(&previous).await.unwrap();

    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(root.path().join("storage/framework/down"))
        .unwrap();
    let error = mode.activate(&update).await.unwrap_err();
    assert!(matches!(error, MaintenanceError::Io(_)), "{error:?}");
    drop(held);

    assert_eq!(mode.data().await.unwrap(), Some(previous));
    mode.activate(&update).await.unwrap();
    assert_eq!(mode.data().await.unwrap(), Some(update));
}

#[tokio::test]
async fn array_maintenance_is_application_local_even_with_the_same_root() {
    let root = tempfile::tempdir().unwrap();
    let app = || {
        Application::configure_at(root.path().into())
            .with_config(|_, _| {
                Ok(BTreeMap::from([(
                    "app".into(),
                    json!({"maintenance":{"driver":"array"}}),
                )]))
            })
            .create()
    };
    let mut first = app();
    let mut second = app();
    first.boot().await.unwrap();
    second.boot().await.unwrap();
    first
        .maintenance_mode()
        .unwrap()
        .activate(&Map::new())
        .await
        .unwrap();
    assert!(first.is_down_for_maintenance().await.unwrap());
    assert!(!second.is_down_for_maintenance().await.unwrap());
    assert!(!root.path().join("storage/framework/down").exists());
}

#[tokio::test]
async fn memory_maintenance_uses_the_selected_store_across_artisan_and_http() {
    use openrust::{cache, testing::TestApp};
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok(BTreeMap::from([
                ("app".into(), json!({"maintenance":{"driver":"cache","store":"control"}})),
                ("cache".into(), json!({"default":"other","stores":{"control":{"driver":"memory"},"other":{"driver":"memory"}}})),
            ]))
        })
    }).unwrap();
    app.artisan(["down", "--retry=25"])
        .await
        .assert_successful();
    assert_eq!(app.get("/missing").await.unwrap().status(), 503);
    app.app()
        .scope(async {
            let key = "illuminate:foundation:down";
            let control = cache::store("control").unwrap();
            let payload = control
                .get::<serde_json::Value>(key)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(payload["retry"], 25);
            assert!(!cache::store("other").unwrap().has(key).await.unwrap());
        })
        .await;
    app.artisan(["up"]).await.assert_successful();
    assert_eq!(app.get("/missing").await.unwrap().status(), 404);
}

#[tokio::test]
async fn artisan_dispatches_maintenance_events_and_http_exclusions_are_application_local() {
    use openrust::{foundation::configuration::Routing, testing::TestApp};

    let mut excluded = TestApp::create(|builder| {
        builder
            .with_route_files(Routing::default().health("/up"))
            .with_middleware(|middleware, _| {
                middleware.prevent_requests_during_maintenance(["status/*"]);
            })
    })
    .unwrap();
    let mut normal =
        TestApp::create(|builder| builder.with_route_files(Routing::default().health("/ready")))
            .unwrap();
    let events = excluded.fake_events(&[]).await.unwrap();
    let enabled = "foundation.maintenance_mode_enabled";
    let disabled = "foundation.maintenance_mode_disabled";

    assert_eq!(excluded.artisan(["up"]).await.status, 0);
    assert!(events.dispatched(disabled).is_empty());
    assert_eq!(excluded.artisan(["down"]).await.status, 0);
    assert_eq!(excluded.artisan(["down"]).await.status, 0);
    assert_eq!(events.dispatched(enabled).len(), 2);

    let payload = excluded
        .app()
        .maintenance_mode()
        .unwrap()
        .data()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(payload["except"], json!(["status/*", "up"]));
    assert_eq!(normal.artisan(["down"]).await.status, 0);
    assert_eq!(excluded.get("/up").await.unwrap().status(), 200);
    assert_eq!(excluded.get("/status/missing").await.unwrap().status(), 404);
    assert_eq!(excluded.get("/other").await.unwrap().status(), 503);
    assert_eq!(normal.get("/up").await.unwrap().status(), 503);
    assert_eq!(normal.get("/ready").await.unwrap().status(), 200);
    assert_eq!(normal.get("/status/missing").await.unwrap().status(), 503);
    assert_eq!(events.dispatched(enabled).len(), 2);

    assert_eq!(excluded.artisan(["up"]).await.status, 0);
    assert_eq!(excluded.artisan(["up"]).await.status, 0);
    assert_eq!(events.dispatched(disabled).len(), 1);
    assert_eq!(excluded.get("/other").await.unwrap().status(), 404);
    assert_eq!(normal.get("/up").await.unwrap().status(), 503);
}

#[tokio::test]
async fn file_maintenance_follows_storage_changes_even_after_service_resolution() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let next = root.path().join("next");
    let app = file_application(root.path()).await;
    app.use_storage_path(&first).unwrap();
    let mode = app.maintenance_mode().unwrap();
    mode.activate(&Map::new()).await.unwrap();
    assert!(first.join("framework/down").exists());
    assert!(!root.path().join("storage/framework/down").exists());
    app.use_storage_path(&next).unwrap();
    assert!(!mode.active().await.unwrap());
    mode.activate(&Map::new()).await.unwrap();
    assert!(next.join("framework/down").exists());
    mode.deactivate().await.unwrap();
    assert!(!next.join("framework/down").exists());
    assert!(first.join("framework/down").exists());
}
