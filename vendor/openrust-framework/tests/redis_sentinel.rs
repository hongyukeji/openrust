#![cfg(feature = "redis")]
use openrust::{config::Repository, redis::RedisManager};
use serde_json::json;
use std::{sync::Arc, time::Duration};

fn manager(sentinel: serde_json::Value) -> RedisManager {
    RedisManager::from_repository(Arc::new(Repository::new([("database".into(),json!({"redis":{"default":{"host":"127.0.0.1","port":1,"database":4,"sentinel":sentinel}}}))].into())))
}

#[test]
fn missing_discovery_never_selects_the_static_host() {
    for settings in [
        json!({"service":"orders","urls":[]}),
        json!({"service":"","urls":["redis://localhost:26379"]}),
        json!({"service":"orders","urls":["https://localhost"]}),
        json!({"service":"orders","urls":["redis://localhost:26379","redis://localhost:26379/0"]}),
    ] {
        assert!(manager(settings).raw_connection(None).is_err());
    }
}

#[tokio::test]
#[ignore = "由 tests/cache/redis_sentinel_acceptance.py 提供专用哨兵和主从实例"]
async fn sentinel_takeover() {
    use openrust::config::redis::{ConnectionConfig, Redis};
    let urls = std::env::var("TEST_SENTINEL_URL").unwrap();
    let urls: Vec<_> = urls.split(',').collect();
    let mut config = Redis::default();
    config.add_connection(
        "default",
        ConnectionConfig::sentinel("redis://127.0.0.1:1/4", "orders", urls.clone()),
    );
    let direct = manager(json!({"service":"orders","urls":urls}))
        .raw_connection(None)
        .unwrap();
    let manager = RedisManager::new(&config);
    let connection = manager.raw_connection(None).unwrap();
    connection.set("checkpoint", b"before").await.unwrap();
    assert_eq!(direct.get("checkpoint").await.unwrap().unwrap(), b"before");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "promoted");
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(Some(value)) = connection.get("checkpoint").await {
                assert_eq!(value, b"before");
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .unwrap();
    connection.set("after", b"new-primary").await.unwrap();
    assert_eq!(direct.get("after").await.unwrap().unwrap(), b"new-primary");
    if urls.len() == 3 {
        direct.set("ready-for-minority", b"yes").await.unwrap();
        line.clear();
        std::io::stdin().read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "minority");
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert!(connection.set("minority", b"unsafe").await.is_err());
    }
}
