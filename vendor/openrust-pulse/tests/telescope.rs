#![cfg(feature = "telescope")]
use openrust::{
    contracts::{
        cache::Repository as _,
        events::{Dispatcher as _, Event, Listener},
    },
    events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
    testing::TestApp,
};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc, time::Duration};
fn config(
    root: &std::path::Path,
    prefix: &str,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    std::fs::write(root.join("metrics.sqlite"), []).unwrap();
    let mut connection = json!({"driver":"sqlite","database":root.join("metrics.sqlite"),"max_connections":4,"busy_timeout":5000});
    let driver = std::env::var("PULSE_TEST_DRIVER");
    let url = match driver.as_deref() {
        Ok("pgsql") => {
            assert_eq!(std::env::var("REQUIRE_POSTGRES").as_deref(), Ok("1"));
            Some(
                std::env::var("TEST_POSTGRES_URL")
                    .expect("isolated PostgreSQL fixture URL required"),
            )
        }
        Ok("mysql") => {
            assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
            Some(std::env::var("TEST_MYSQL_URL").expect("isolated MySQL fixture URL required"))
        }
        Ok("sqlite") | Err(std::env::VarError::NotPresent) => None,
        driver => panic!("unexpected Pulse test driver {driver:?}"),
    };
    if let Some(url) = url {
        // MySQL 外键名在库内唯一，Pulse 的约定索引名需要为前缀保留空间。
        connection = json!({
            "url":url,
            "prefix":prefix,
            "prefix_indexes":true,
        });
    }
    Ok(BTreeMap::from([
        (
            "app".into(),
            json!({"env":"testing","debug":true,"locale":"en","fallback_locale":"en"}),
        ),
        (
            "database".into(),
            json!({"default":"test","connections":{"test":connection}}),
        ),
        (
            "cache".into(),
            json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache/data"),"lock_path":root.join("cache/locks")}}}),
        ),
        (
            "logging".into(),
            json!({"default":"null","channels":{"null":{"driver":"null"}}}),
        ),
        ("pulse".into(), json!({"recorders":{"Servers":false}})),
    ]))
}
struct BeatLog;
impl Listener for BeatLog {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let beat = event
                .downcast_ref::<openrust_pulse::events::SharedBeat>()
                .unwrap();
            openrust::support::facades::Log::error(
                &format!("pulse loop probe {}", beat.instance),
                &Default::default(),
            )
            .map_err(|error| openrust::events::EventError::Listener {
                source: Box::new(error),
            })?;
            Ok(None)
        })
    }
}
struct ProbeProvider;
impl ServiceProvider for ProbeProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a openrust::foundation::Application,
    ) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<openrust::events::Dispatcher>().await?.listen(
                "OpenRust\\Pulse\\Events\\SharedBeat",
                Arc::new(BeatLog),
                Delivery::Sync,
            )?;
            Ok(())
        })
    }
}
type ConfigLoader =
    fn(
        &std::path::Path,
        &openrust::config::Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError>;

fn application(load: ConfigLoader) -> TestApp {
    TestApp::create(|b| {
        b.with_config(load).with_providers(vec![
            Box::new(openrust_pulse::PulseServiceProvider),
            Box::new(openrust_telescope::TelescopeServiceProvider),
            Box::new(ProbeProvider),
        ])
    })
    .unwrap()
}

#[tokio::test]
async fn vapor_check_runs_one_beat_and_flushes_telescope_before_exit() {
    let mut app = application(|root, _| config(root, "v_"));
    std::fs::write(
        app.root().join(".env.testing"),
        "VAPOR_SSM_PATH=/pulse/test\n",
    )
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let command = tokio::time::timeout(Duration::from_secs(5), app.artisan(["pulse:check"]))
        .await
        .expect("Vapor check must exit without a restart signal");
    command.assert_successful();
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let entries = || db.table("telescope_entries").r#where("type", "=", "log");
    assert_eq!(
        entries()
            .r#where("content", "like", "%pulse loop probe%")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        entries()
            .r#where("content", "like", "%pulse loop probe vapor%")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn long_running_check_stores_telescope_each_iteration_and_exits_on_shared_restart() {
    let mut app = application(|root, _| config(root, "l_"));
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let cache = app
        .app()
        .make::<openrust::cache::CacheManager>()
        .await
        .unwrap()
        .store(None)
        .unwrap();
    let task = tokio::spawn(async move {
        app.artisan(["pulse:check"]).await.assert_successful();
        app
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if db
                .table("telescope_entries")
                .r#where("type", "=", "log")
                .r#where("content", "like", "%pulse loop probe%")
                .count_column("*")
                .await
                .unwrap()
                > 0
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("Telescope must persist before the long command exits");
    assert!(!task.is_finished());
    cache
        .forever("pulse:restart", &openrust::cache::Value::from(1))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), task)
        .await
        .unwrap()
        .unwrap();
}
