use std::{collections::BTreeMap, panic::AssertUnwindSafe, path::Path, sync::Arc, time::Duration};

use futures_util::{FutureExt as _, TryStreamExt as _};
use openrust::{
    config::{ConfigError, Environment, Repository},
    contracts::{container::Container as _, foundation::Application as _},
    database::{DatabaseError, DatabaseManager, Db, Value},
    foundation::Application,
    task,
};
use serde_json::json;

#[tokio::test]
async fn scoped_defaults_are_concurrent_and_restored_after_cancellation() {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"first","connections":{
            "first":{"driver":"sqlite","database":":memory:"},
            "second":{"driver":"sqlite","database":":memory:"},
            "third":{"driver":"sqlite","database":":memory:"}
        }}),
    )]));
    let manager = DatabaseManager::new(Arc::new(settings), ".");
    let barrier = tokio::sync::Barrier::new(2);

    let scoped = |name: &'static str, marker: i64| {
        let manager = &manager;
        let barrier = &barrier;
        async move {
            manager
                .using_connection(name, async {
                    barrier.wait().await;
                    let connection = manager.connection(None).unwrap();
                    assert_eq!(connection.get_name(), name);
                    connection
                        .statement("create table marker (value integer)", &[])
                        .await
                        .unwrap();
                    connection
                        .insert("insert into marker values (?)", &[marker.into()])
                        .await
                        .unwrap();
                    barrier.wait().await;
                    assert_eq!(
                        manager
                            .connection(None)
                            .unwrap()
                            .table("marker")
                            .value("value")
                            .await
                            .unwrap(),
                        Value::from(marker)
                    );
                    assert!(
                        tokio::time::timeout(
                            Duration::from_millis(5),
                            manager.using_connection("first", async {
                                assert_eq!(manager.get_default_connection().unwrap(), "first");
                                std::future::pending::<()>().await;
                            })
                        )
                        .await
                        .is_err()
                    );
                    assert_eq!(manager.get_default_connection().unwrap(), name);
                })
                .await;
        }
    };
    tokio::join!(scoped("second", 2), scoped("third", 3));
    assert_eq!(manager.get_default_connection().unwrap(), "first");
    assert!(
        !manager
            .connection(None)
            .unwrap()
            .get_schema_builder()
            .has_table("marker")
            .await
            .unwrap()
    );
}

fn settings(_: &Path, _: &Environment) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
    let connection = |variable| match std::env::var("DB_DEFAULTS_DRIVER").as_deref() {
        Ok("pgsql" | "mysql") => json!({"url":std::env::var(variable).unwrap()}),
        Ok(other) => panic!("未知验收驱动 {other}"),
        Err(std::env::VarError::NotPresent) => json!({"driver":"sqlite","database":":memory:"}),
        Err(error) => panic!("无法读取验收驱动 {error}"),
    };
    Ok(BTreeMap::from([(
        "database".into(),
        json!({
            "default":"primary","connections": {
                "primary": connection("TEST_SCOPE_PRIMARY"),
                "reporting": connection("TEST_SCOPE_REPORTING")
            }
        }),
    )]))
}

#[tokio::test]
async fn deferred_queries_follow_the_application_and_explicit_connection() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(|root, environment| {
            let mut settings = settings(root, environment)?;
            let connections = &mut settings.get_mut("database").unwrap()["connections"];
            connections["primary"]["prefix"] = "p_".into();
            connections["reporting"]["prefix"] = "r_".into();
            Ok(settings)
        })
        .create()
        .unwrap();
    let other_root = tempfile::tempdir().unwrap();
    let mut other = Application::configure(other_root.path().to_path_buf())
        .with_config(|_, _| {
            Ok(BTreeMap::from([(
                "database".into(),
                json!({
                    "default":"primary", "connections":{"primary":{
                        "driver":"sqlite","database":":memory:","prefix":"other_"
                    }}
                }),
            )]))
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    other.boot().await.unwrap();

    let outside = Db::table("execution_routes").unwrap();
    let mut portable = outside.order_by("marker", "asc");
    let mut source = portable.subquery("execution_routes").select(["marker"]);
    let composed = Db::table("execution_routes")
        .unwrap()
        .from_sub(&mut source, "sample")
        .unwrap()
        .connection("reporting");
    let mut standalone_source = Db::table("execution_routes").unwrap().select(["marker"]);
    let composed_standalone = Db::table("execution_routes")
        .unwrap()
        .from_sub(&mut standalone_source, "sample")
        .unwrap()
        .connection("reporting");

    let manager = app.container().get::<DatabaseManager>("db").unwrap();
    let primary = manager.connection(Some("primary")).unwrap();
    let reporting = manager.connection(Some("reporting")).unwrap();
    let other_manager = other.container().get::<DatabaseManager>("db").unwrap();
    let other_primary = other_manager.connection(None).unwrap();
    for (connection, marker) in [(&primary, 11), (&reporting, 22), (&other_primary, 33)] {
        let prefix = connection.get_table_prefix();
        connection
            .statement(
                &format!("create table {prefix}execution_routes (marker bigint not null)"),
                &[],
            )
            .await
            .unwrap();
        connection
            .table("execution_routes")
            .insert(&[BTreeMap::from([("marker".into(), marker.into())])])
            .await
            .unwrap();
    }

    app.scope(async {
        assert!(portable.to_sql()?.contains("p_execution_routes"));
        let named = Db::table("execution_routes")?.connection("reporting");
        let marker = named.value("marker").await?;
        assert_eq!(marker, Value::from(22));
        assert_eq!(composed.value("sample.marker").await?, Value::from(22));
        assert_eq!(
            composed_standalone.value("sample.marker").await?,
            Value::from(22)
        );

        let mut unknown = Db::table("execution_routes")?.connection("missing");
        assert!(matches!(
            unknown.to_sql(),
            Err(DatabaseError::UnknownConnection(name)) if name == "missing"
        ));
        assert!(matches!(
            unknown.count("*").await,
            Err(DatabaseError::UnknownConnection(name)) if name == "missing"
        ));
        let fixed = primary.table("execution_routes");
        assert_eq!(
            Db::using_connection("reporting", fixed.value("marker")).await?,
            Value::from(11)
        );
        let mut explicit = primary.begin_transaction().await?;
        Db::using_connection("reporting", async {
            assert!(portable.to_sql()?.contains("r_execution_routes"));
            assert_eq!(portable.get_connection()?.get_name(), "reporting");
            let query = portable.clone_query();
            let mut rows = query.cursor();
            assert_eq!(
                rows.try_next().await?.unwrap().get("marker"),
                Some(&Value::from(22))
            );
            assert!(rows.try_next().await?.is_none());
            assert_eq!(
                explicit
                    .table("execution_routes")
                    .connection("primary")
                    .value("marker")
                    .await?,
                Value::from(11)
            );
            assert!(matches!(
                explicit
                    .table("execution_routes")
                    .connection("reporting")
                    .count("*")
                    .await,
                Err(DatabaseError::InvalidQuery("query transaction connection"))
            ));
            let rows = [BTreeMap::from([("marker".into(), 44.into())])];
            Db::table("execution_routes")?.insert(&rows).await?;
            Ok(())
        })
        .await?;
        explicit.roll_back(None).await?;
        assert_eq!(
            portable.clone_query().value("marker").await?,
            Value::from(11)
        );
        assert_eq!(
            Db::table("execution_routes")?
                .connection("reporting")
                .order_by("marker", "asc")
                .paginate(1)
                .await?
                .total(),
            2
        );
        Ok::<_, DatabaseError>(())
    })
    .await
    .unwrap();

    assert_eq!(
        other.scope(portable.value("marker")).await.unwrap(),
        Value::from(33)
    );
    for connection in [primary, reporting] {
        connection
            .get_schema_builder()
            .drop_if_exists("execution_routes")
            .await
            .unwrap();
    }
}

struct ObserveDrop(Option<tokio::sync::oneshot::Sender<String>>);

impl Drop for ObserveDrop {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(Db::default_connection_name().unwrap());
        }
    }
}

#[tokio::test]
async fn tasks_restore_scoped_database_defaults_across_application_boundaries() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let manager = app.container().get::<DatabaseManager>("db").unwrap();
    for (name, marker) in [("primary", 11), ("reporting", 22)] {
        let connection = manager.connection(Some(name)).unwrap();
        connection
            .statement("create table reports (marker bigint not null)", &[])
            .await
            .unwrap();
        connection
            .insert("insert into reports values (?)", &[marker.into()])
            .await
            .unwrap();
    }

    let (release, wait) = tokio::sync::oneshot::channel::<()>();
    let handle = app.scope(async {
        let total = Db::using_connection("reporting", async {
            Db::table("reports")?.count("*").await
        }).await?;
        assert_eq!(total, 1);
        Db::using_connection(String::from("reporting"), async {
            assert_eq!(Db::default_connection_name()?, "reporting");
            assert_eq!(Db::connection(Some("primary"))?.get_name(), "primary");
            assert_eq!(app.scope(async { Db::default_connection_name() }).await?, "primary");
            let raw_manager = manager.clone();
            let raw = tokio::spawn(async move { raw_manager.get_default_connection() });
            assert_eq!(raw.await.unwrap()?, "primary");
            assert_eq!(task::spawn_blocking(Db::default_connection_name).await.unwrap()?, "reporting");

            let missing = Db::using_connection("missing", async {
                assert_eq!(Db::default_connection_name()?, "missing");
                Db::connection(None).map(|_| ())
            }).await;
            assert!(matches!(missing, Err(DatabaseError::UnknownConnection(name)) if name == "missing"));
            let panic = AssertUnwindSafe(manager.using_connection("primary", async {
                assert_eq!(Db::default_connection_name().unwrap(), "primary");
                panic!("测试作用域恢复");
            })).catch_unwind().await;
            assert!(panic.is_err());
            assert_eq!(Db::default_connection_name()?, "reporting");

            let mut transaction = Db::begin_transaction().await?;
            assert_eq!(transaction.get_connection().get_name(), "reporting");
            let (direct, bound) = Db::using_connection("primary", async {
                Ok((Db::table("reports")?.value("marker").await?,
                    transaction.table("reports").value("marker").await?))
            }).await?;
            assert_eq!((direct, bound), (Value::from(11), Value::from(22)));
            transaction.roll_back(None).await?;

            let (observed, dropped) = tokio::sync::oneshot::channel();
            let (started, ready) = tokio::sync::oneshot::channel();
            let aborted = task::spawn(async move {
                let _drop = ObserveDrop(Some(observed));
                started.send(()).unwrap();
                std::future::pending::<()>().await;
            });
            ready.await.unwrap();
            aborted.abort();
            assert!(aborted.await.unwrap_err().is_cancelled());
            assert_eq!(dropped.await.unwrap(), "reporting");

            Ok(task::spawn(async move {
                wait.await.unwrap();
                Db::table("reports")?.value("marker").await
            }))
        }).await
    }).await.unwrap();
    assert_eq!(manager.get_default_connection().unwrap(), "primary");
    release.send(()).unwrap();
    assert_eq!(handle.await.unwrap().unwrap(), Value::from(22));
    for name in ["primary", "reporting"] {
        manager
            .connection(Some(name))
            .unwrap()
            .statement("drop table reports", &[])
            .await
            .unwrap();
    }
}
