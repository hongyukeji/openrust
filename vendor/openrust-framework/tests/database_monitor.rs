use std::collections::BTreeMap;

use openrust::{database::events::DatabaseBusy, testing::TestApp};
use serde_json::json;

fn application() -> TestApp {
    TestApp::create(|builder| {
        builder.with_config(|_, _| {
            let connection = ["TEST_MYSQL_URL", "TEST_MARIADB_URL", "TEST_POSTGRES_URL"]
                .into_iter().find_map(|key| std::env::var(key).ok())
                .map(|url| json!({"url":url})).unwrap_or_default();
            Ok(BTreeMap::from([(
                "database".into(),
                json!({"default":"primary","connections":{"primary":connection,"local":{"driver":"sqlite","database":":memory:"}}}),
            )]))
        })
    })
    .unwrap()
}

#[tokio::test]
async fn unsupported_and_invalid_requests_do_not_alert() {
    let mut app = application();
    let events = app.fake_events(&[DatabaseBusy::NAME]).await.unwrap();
    let result = app.artisan(["db:monitor", "--databases=local"]).await;
    result.assert_exit_code(1);
    assert!(result.stderr.contains("SQLite"), "{}", result.stderr);
    for invalid in [
        "--max=0",
        "--max=-1",
        "--databases=,primary",
        "--databases=missing",
    ] {
        let result = app.artisan(["db:monitor", invalid]).await;
        assert_ne!(result.exit_code(), 0);
    }
    events.assert_not_dispatched(DatabaseBusy::NAME);
}

#[tokio::test]
#[ignore = "需要隔离的 MySQL、MariaDB 或 PostgreSQL 实例"]
async fn server_connections_emit_one_alert_for_duplicate_targets() {
    let mut app = application();
    let events = app.fake_events(&[DatabaseBusy::NAME]).await.unwrap();
    let normal = app.artisan(["db:monitor"]).await;
    normal.assert_successful();
    assert!(normal.stdout.contains("] OK"));
    events.assert_not_dispatched(DatabaseBusy::NAME);
    let alert = app
        .artisan(["db:monitor", "--databases=primary,primary", "--max=1"])
        .await;
    alert.assert_successful();
    events
        .assert_dispatched_once(DatabaseBusy::NAME)
        .assert_dispatched_where(DatabaseBusy::NAME, |event| {
            let busy = event.downcast_ref::<DatabaseBusy>().unwrap();
            busy.connection_name == "primary"
                && busy.connections >= 1
                && alert.stdout == format!("primary [{}] ALERT\n", busy.connections)
        });
}
