#![cfg(not(any(
    feature = "redis",
    feature = "sqs",
    feature = "dynamodb",
    feature = "s3"
)))]

use openrust::{
    Application,
    cache::{CacheError, CacheManager},
    filesystem::{FilesystemError, FilesystemManager},
    foundation::BootstrapError,
    queue::{QueueError, QueueManager},
};
use serde_json::json;

#[tokio::test]
async fn disabled_drivers_do_not_connect_during_boot_or_resolution() {
    let root = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut app = Application::configure_at(root.path().into())
        .with_env("PROBE_PORT", address.port().to_string())
        .with_config(|_, env| {
            let port = env.get_utf8("PROBE_PORT")?.unwrap().parse::<u16>().unwrap();
            let endpoint = format!("http://127.0.0.1:{port}");
            Ok([
                (
                    "database".into(),
                    json!({"redis":{"default":{"host":"127.0.0.1","port":port}}}),
                ),
                (
                    "queue".into(),
                    json!({"default":"sync","connections":{
                        "sync":{"driver":"sync"},"redis":{"driver":"redis","connection":"default"},
                        "sqs":{"driver":"sqs","endpoint":endpoint,"queue":"jobs"}
                    }}),
                ),
                (
                    "filesystems".into(),
                    json!({"disks":{"s3":{"driver":"s3","endpoint":endpoint,"bucket":"test"}}}),
                ),
            ]
            .into())
        })
        .try_create()
        .unwrap();
    app.boot().await.unwrap();
    let queues = app.make::<QueueManager>().await.unwrap();
    for driver in ["sqs", "redis"] {
        assert!(
            matches!(queues.connection(Some(driver)), Err(QueueError::UnsupportedDriver(name)) if name == driver)
        );
    }
    let cache = app.make::<CacheManager>().await.unwrap();
    assert!(matches!(
        cache.build(
            json!({"driver":"dynamodb","table":"cache","endpoint":format!("http://{address}")})
        ),
        Err(CacheError::UnsupportedDriver)
    ));
    let disks = app.make::<FilesystemManager>().await.unwrap();
    assert!(matches!(
        disks.disk(Some("s3")),
        Err(FilesystemError::UnsupportedOperation)
    ));
    let mut configured =
        Application::configure_at(root.path().into())
            .with_env("PROBE_ENDPOINT", format!("http://{address}"))
            .with_config(|_, env| {
                Ok([("cache".into(), json!({"stores":{"remote":{
                "driver":"dynamodb", "table":"cache", "endpoint":env.get_utf8("PROBE_ENDPOINT")?
            }}}))].into())
            })
            .try_create()
            .unwrap();
    assert!(
        matches!(configured.boot().await, Err(BootstrapError::Cache(reason))
        if reason.contains("remote") && reason.contains("dynamodb"))
    );
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}
