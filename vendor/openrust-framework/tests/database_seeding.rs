use std::{collections::BTreeMap, panic::AssertUnwindSafe, path::Path, sync::Arc, time::Duration};

use futures_util::{FutureExt as _, TryStreamExt as _};
use openrust::{
    config::{ConfigError, Environment, Repository},
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        Bindings, Connection, DatabaseCursor, DatabaseError, DatabaseManager, DatabaseResult, Db,
        Value,
    },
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
                            .value_untyped("value")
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
    let mut portable = outside.order_by_column("marker", "asc");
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
        let marker = named.value_untyped("marker").await?;
        assert_eq!(marker, Value::from(22));
        assert_eq!(
            composed.value_untyped("sample.marker").await?,
            Value::from(22)
        );
        assert_eq!(
            composed_standalone.value_untyped("sample.marker").await?,
            Value::from(22)
        );

        let mut unknown = Db::table("execution_routes")?.connection("missing");
        assert!(matches!(
            unknown.to_sql(),
            Err(DatabaseError::UnknownConnection(name)) if name == "missing"
        ));
        assert!(matches!(
            unknown.count_column("*").await,
            Err(DatabaseError::UnknownConnection(name)) if name == "missing"
        ));
        let fixed = primary.table("execution_routes");
        assert_eq!(
            Db::using_connection("reporting", fixed.value_untyped("marker")).await?,
            Value::from(11)
        );
        let mut explicit = primary.begin_transaction().await?;
        Db::using_connection("reporting", async {
            assert!(portable.to_sql()?.contains("r_execution_routes"));
            assert_eq!(portable.get_connection()?.get_name(), "reporting");
            let query = portable.clone_query();
            let mut rows = query.cursor_rows();
            assert_eq!(
                rows.try_next().await?.unwrap().get("marker"),
                Some(&Value::from(22))
            );
            assert!(rows.try_next().await?.is_none());
            assert_eq!(
                explicit
                    .table("execution_routes")
                    .connection("primary")
                    .value_untyped("marker")
                    .await?,
                Value::from(11)
            );
            assert!(matches!(
                explicit
                    .table("execution_routes")
                    .connection("reporting")
                    .count_column("*")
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
            portable.clone_query().value_untyped("marker").await?,
            Value::from(11)
        );
        assert_eq!(
            Db::table("execution_routes")?
                .connection("reporting")
                .order_by_column("marker", "asc")
                .paginate_rows(1)
                .await?
                .total(),
            2
        );
        Ok::<_, DatabaseError>(())
    })
    .await
    .unwrap();

    assert_eq!(
        other.scope(portable.value_untyped("marker")).await.unwrap(),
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
            Db::table("reports")?.count_column("*").await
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
                Ok((Db::table("reports")?.value_untyped("marker").await?,
                    transaction.table("reports").value_untyped("marker").await?))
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
                Db::table("reports")?.value_untyped("marker").await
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

#[tokio::test]
async fn ordinary_queries_join_the_transaction_and_its_savepoints() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();

    app.scope(async {
        let primary = Db::connection(None)?;
        let reporting = Db::connection(Some("reporting"))?;
        for connection in [&primary, &reporting] {
            connection
                .statement("create table joining_probe (id bigint primary key)", &[])
                .await?;
        }
        let result = Db::transaction(
            |transaction| {
                let reporting = reporting.clone();
                Box::pin(async move {
                    transaction
                        .statement("insert into joining_probe values (1)", &[])
                        .await?;
                    let visible = tokio::time::timeout(
                        Duration::from_secs(5),
                        Db::table("joining_probe")?.count_column("*"),
                    )
                    .await
                    .expect("事务内的普通查询应能取得当前会话")?;
                    assert_eq!(visible, 1);
                    reporting
                        .statement("insert into joining_probe values (8)", &[])
                        .await?;

                    let nested = Db::transaction(
                        |nested| {
                            Box::pin(async move {
                                assert_eq!(nested.transaction_level(), 2);
                                Db::statement("insert into joining_probe values (2)", &[]).await?;
                                assert_eq!(Db::table("joining_probe")?.count_column("*").await?, 2);
                                Err::<(), _>(DatabaseError::InvalidQuery("discard savepoint"))
                            })
                        },
                        1,
                    )
                    .await;
                    assert!(matches!(
                        nested,
                        Err(DatabaseError::InvalidQuery("discard savepoint"))
                    ));
                    assert_eq!(Db::table("joining_probe")?.count_column("*").await?, 1);

                    let (raw, builder) = tokio::join!(
                        Db::scalar("select count(*) from joining_probe", &[]),
                        Db::table("joining_probe")?.count_column("*"),
                    );
                    assert_eq!(raw?, Value::from(1));
                    assert_eq!(builder?, 1);
                    Err::<(), _>(DatabaseError::InvalidQuery("discard transaction"))
                })
            },
            1,
        )
        .await;
        assert!(matches!(
            result,
            Err(DatabaseError::InvalidQuery("discard transaction"))
        ));
        assert_eq!(primary.table("joining_probe").count_column("*").await?, 0);
        assert_eq!(reporting.table("joining_probe").count_column("*").await?, 1);
        for connection in [primary, reporting] {
            connection
                .get_schema_builder()
                .drop_if_exists("joining_probe")
                .await?;
        }
        Ok::<_, DatabaseError>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn scoped_transaction_keeps_queries_in_the_owning_branch_and_task() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let other_root = tempfile::tempdir().unwrap();
    let mut other = Application::configure(other_root.path().to_path_buf())
        .create()
        .unwrap();
    other.boot().await.unwrap();
    let other = Arc::new(other);

    app.scope(async {
        Db::statement("create table joining_branches (id bigint primary key)", &[]).await?;
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let committed = done.clone();
        let primary = Db::connection(None)?;
        let mut manual = primary.begin_transaction().await?;
        manual
            .scope_boxed(|transaction| {
                let committed = committed.clone();
                let other = other.clone();
                Box::pin(async move {
                    Db::statement("insert into joining_branches values (1)", &[]).await?;
                    let rejected = task::spawn(async {
                        Db::table("joining_branches")?.count_column("*").await
                    })
                    .await
                    .unwrap();
                    assert!(matches!(rejected, Err(DatabaseError::TransactionOtherTask)));
                    let immediate = Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let observed = immediate.clone();
                    other
                        .scope(Db::after_commit(move || async move {
                            observed.store(true, std::sync::atomic::Ordering::Release);
                            Ok(())
                        }))
                        .await?;
                    assert!(immediate.load(std::sync::atomic::Ordering::Acquire));

                    let cursor_query = Db::table("joining_branches")?;
                    let mut cursor = cursor_query.cursor_rows();
                    assert!(cursor.try_next().await?.is_some());
                    let count = Db::table("joining_branches")?.count_column("*").await;
                    if transaction.get_connection().get_driver_name() == "pgsql" {
                        assert_eq!(count?, 1);
                        assert!(cursor.try_next().await?.is_none());
                    } else {
                        assert!(matches!(count, Err(DatabaseError::TransactionCursorActive)));
                        drop(cursor);
                        assert_eq!(Db::table("joining_branches")?.count_column("*").await?, 1);
                    }

                    let open = Arc::new(tokio::sync::Notify::new());
                    let release = Arc::new(tokio::sync::Notify::new());
                    let (nested, (joined, explicit)) = tokio::join!(
                        Db::transaction(
                            |_| {
                                let open = open.clone();
                                let release = release.clone();
                                Box::pin(async move {
                                    Db::statement("insert into joining_branches values (2)", &[])
                                        .await?;
                                    open.notify_one();
                                    release.notified().await;
                                    Err::<(), _>(DatabaseError::InvalidQuery(
                                        "discard nested branch",
                                    ))
                                })
                            },
                            1
                        ),
                        async {
                            tokio::time::timeout(Duration::from_secs(5), open.notified())
                                .await
                                .unwrap();
                            let ordinary = Db::table("joining_branches")
                                .unwrap()
                                .count_column("*")
                                .await;
                            let explicit = transaction
                                .table("joining_branches")
                                .count_column("*")
                                .await;
                            release.notify_one();
                            (ordinary, explicit)
                        },
                    );
                    assert!(matches!(
                        joined,
                        Err(DatabaseError::TransactionSavepointConflict)
                    ));
                    assert!(matches!(
                        explicit,
                        Err(DatabaseError::TransactionSavepointConflict)
                    ));
                    assert!(matches!(
                        nested,
                        Err(DatabaseError::InvalidQuery("discard nested branch"))
                    ));
                    assert_eq!(Db::table("joining_branches")?.count_column("*").await?, 1);
                    Db::after_commit(move || async move {
                        assert_eq!(Db::table("joining_branches")?.count_column("*").await?, 1);
                        committed.store(true, std::sync::atomic::Ordering::Release);
                        Ok(())
                    })
                    .await?;
                    Ok(())
                })
            })
            .await?;
        assert!(!done.load(std::sync::atomic::Ordering::Acquire));
        manual.commit().await?;
        assert!(done.load(std::sync::atomic::Ordering::Acquire));
        primary
            .get_schema_builder()
            .drop_if_exists("joining_branches")
            .await?;
        Ok::<_, DatabaseError>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn dropped_savepoints_and_canceled_commit_waits_preserve_database_state() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(|root, _| {
            Ok(BTreeMap::from([(
                "database".into(),
                json!({
                    "default":"primary", "connections":{"primary":{
                        "driver":"sqlite", "database":root.join("joining.sqlite"),
                        "foreign_key_constraints": true
                    }}
                }),
            )]))
        })
        .create()
        .unwrap();
    std::fs::File::create(root.path().join("joining.sqlite")).unwrap();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::connection(None)?;
        let outside = connection.clone().outside_transaction();
        Db::statement("create table joining_cancel (id bigint primary key)", &[]).await?;
        let callback_started = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let (published, finished) = tokio::sync::oneshot::channel();
        let mut published = Some(published);
        let mut pending = Box::pin(Db::transaction(|_| {
            let connection = connection.clone();
            let outside = outside.clone();
            let started = callback_started.clone();
            let release = release.clone();
            let published = published.take().unwrap();
            Box::pin(async move {
                Db::statement("insert into joining_cancel values (1)", &[]).await?;
                let savepoint = connection.begin_transaction().await?;
                Db::statement("insert into joining_cancel values (2)", &[]).await?;
                assert_eq!(Db::table("joining_cancel")?.count_column("*").await?, 2);
                drop(savepoint);
                assert_eq!(Db::table("joining_cancel")?.count_column("*").await?, 1);
                assert_eq!(outside.table("joining_cancel").count_column("*").await?, 0);
                Db::after_commit(move || async move {
                    started.notify_one();
                    release.notified().await;
                    published.send(Db::table("joining_cancel")?.count_column("*").await?).unwrap();
                    Ok(())
                }).await?;
                Ok(())
            })
        }, 1));
        tokio::select! {
            completed = &mut pending => panic!("提交回调尚未释放，事务提前返回 {completed:?}"),
            entered = tokio::time::timeout(Duration::from_secs(5), callback_started.notified()) => entered.unwrap(),
        }
        drop(pending);
        release.notify_one();
        assert_eq!(tokio::time::timeout(Duration::from_secs(5), finished).await.unwrap().unwrap(), 1);
        assert_eq!(outside.table("joining_cancel").count_column("*").await?, 1);
        Ok::<_, DatabaseError>(())
    }).await.unwrap();
}

pub async fn add_note(connection: &Connection) -> DatabaseResult<Value> {
    connection
        .transaction_boxed(
            |transaction| {
                let connection = connection.clone();
                Box::pin(async move {
                    transaction
                        .insert("INSERT INTO notes (body) VALUES (?)", &["hello".into()])
                        .await?;
                    connection
                        .scalar(
                            "SELECT COUNT(*) FROM notes WHERE body = ?",
                            &["hello".into()],
                        )
                        .await
                })
            },
            3,
        )
        .await
}

#[tokio::test]
async fn documented_transaction_runs_through_a_named_connection() {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"primary","connections": {
            "primary":"sqlite::memory:","notes":"sqlite::memory:"
        }}),
    )]));
    let manager = DatabaseManager::new(Arc::new(settings), ".");
    let connection = manager.connection(Some("notes")).unwrap();
    connection
        .statement("CREATE TABLE notes (body TEXT)", &[])
        .await
        .unwrap();
    assert_eq!(add_note(&connection).await.unwrap(), Value::from(1));
}

pub async fn copy_rows(connection: &Connection, minimum: i64) -> DatabaseResult<()> {
    connection
        .transaction_boxed(
            |_| {
                let connection = connection.clone();
                Box::pin(async move {
                    let query = connection
                        .table("cursor_sources")
                        .r#where("id", ">", minimum)
                        .order_by_column("id", "asc");
                    let mut rows = query.cursor_rows();
                    while let Some(row) = rows.try_next().await? {
                        let id = row.get("id").ok_or(DatabaseError::InvalidScalar)?;
                        connection
                            .statement(
                                "INSERT INTO cursor_copies VALUES ($1)",
                                std::slice::from_ref(id),
                            )
                            .await?;
                    }
                    Ok(())
                })
            },
            1,
        )
        .await
}

#[tokio::test]
async fn postgres_transaction_cursor_batches_preserve_the_snapshot_and_savepoint()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    for emulate in [false, true] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"pg", "connections":{"pg":{
                "driver":"pgsql", "url":url, "emulate_prepares":emulate
            }}}),
        )]));
        let connection = DatabaseManager::new(Arc::new(config), ".").connection(None)?;
        connection
            .transaction_boxed(
                |_| {
                    let connection = connection.clone();
                    Box::pin(async move { verify_postgres_cursor_scope(connection).await })
                },
                1,
            )
            .await?;
        let discarded = connection
            .transaction_boxed(
                |_| {
                    let connection = connection.clone();
                    Box::pin(async move {
                        let mut cursor = connection.cursor("SELECT 1 FROM pg_sleep(2)", &[]);
                        assert!(
                            tokio::time::timeout(Duration::from_millis(200), cursor.try_next())
                                .await
                                .is_err()
                        );
                        drop(cursor);
                        connection.scalar("SELECT 1", &[]).await
                    })
                },
                1,
            )
            .await;
        assert!(matches!(
            discarded,
            Err(DatabaseError::TransactionInterrupted)
        ));
        assert_eq!(connection.scalar("SELECT 1", &[]).await?, Value::from(1));
    }
    Ok(())
}

async fn pg_open_cursors(connection: &Connection) -> DatabaseResult<Value> {
    connection
        .scalar(
            "SELECT count(*) FROM pg_cursors WHERE name LIKE 'cursor_%'",
            &[],
        )
        .await
}

async fn verify_postgres_cursor_scope(connection: Connection) -> DatabaseResult<()> {
    connection
        .statement(
            "CREATE TEMP TABLE cursor_sources (id bigint PRIMARY KEY) ON COMMIT DROP",
            &[],
        )
        .await?;
    connection
        .statement(
            "CREATE TEMP TABLE cursor_copies (id bigint PRIMARY KEY) ON COMMIT DROP",
            &[],
        )
        .await?;
    connection
        .statement(
            "INSERT INTO cursor_sources SELECT generate_series(1, 2101)",
            &[],
        )
        .await?;
    copy_rows(&connection, 0).await?;
    assert_eq!(
        connection.table("cursor_copies").count_column("*").await?,
        2101
    );

    connection.enable_query_log();
    let snapshot = connection
        .transaction_boxed(
            |transaction| {
                let connection = connection.clone();
                Box::pin(async move {
                    connection.flush_query_log();
                    const SQL: &str =
                        "SELECT id FROM cursor_sources WHERE id >= :minimum ORDER BY id";
                    let bindings = [("minimum", 1.into())];
                    let mut cursor = transaction.cursor(SQL, Bindings::Named(&bindings));
                    assert_eq!(
                        cursor.try_next().await?.unwrap().get("id"),
                        Some(&Value::from(1))
                    );
                    let log = connection.get_query_log();
                    assert_eq!(log.len(), 1);
                    assert_eq!(log[0].query, SQL);
                    assert_eq!(pg_open_cursors(&connection).await?, Value::from(1));
                    connection
                        .statement("INSERT INTO cursor_sources VALUES (10000)", &[])
                        .await?;
                    let mut expected = 2;
                    while let Some(row) = cursor.try_next().await? {
                        assert_eq!(row.get("id"), Some(&Value::from(expected)));
                        expected += 1;
                    }
                    assert_eq!(expected, 2102);
                    assert_eq!(pg_open_cursors(&connection).await?, Value::from(0));
                    assert_eq!(
                        connection
                            .get_query_log()
                            .iter()
                            .filter(|entry| entry.query == SQL)
                            .count(),
                        1
                    );
                    Err::<(), _>(DatabaseError::InvalidQuery("discard cursor writes"))
                })
            },
            1,
        )
        .await;
    assert!(matches!(
        snapshot,
        Err(DatabaseError::InvalidQuery("discard cursor writes"))
    ));
    assert_eq!(
        connection.table("cursor_sources").count_column("*").await?,
        2101
    );
    connection.disable_query_log();

    let deleted = connection.cursor("WITH removed AS (DELETE FROM cursor_copies WHERE id <= $1 RETURNING id) SELECT id FROM removed ORDER BY id", &[2.into()])
        .and_then(|row| async move { row.get("id").cloned().ok_or(DatabaseError::InvalidScalar) }).try_collect::<Vec<_>>().await?;
    assert_eq!(deleted, [Value::from(1), Value::from(2)]);
    assert!(
        connection
            .cursor(
                "SELECT id INTO TEMP cursor_selected FROM cursor_copies",
                &[]
            )
            .try_collect::<Vec<_>>()
            .await?
            .is_empty()
    );
    assert_eq!(
        connection
            .table("cursor_selected")
            .count_column("*")
            .await?,
        2099
    );

    const SELECT: &str = "SELECT id FROM cursor_sources ORDER BY id";
    for _ in 0..3 {
        let mut cursor = connection.cursor(SELECT, &[]);
        assert!(cursor.try_next().await?.is_some());
        assert_eq!(pg_open_cursors(&connection).await?, Value::from(1));
    }
    let abandoned = Arc::new(std::sync::Mutex::new(None));
    let rolled_back = connection
        .transaction_boxed(
            |_| {
                let connection = connection.clone();
                let abandoned = abandoned.clone();
                Box::pin(async move {
                    let mut cursor: DatabaseCursor<'static> = Box::pin(async_stream::try_stream! {
                        let mut rows = connection.cursor(SELECT, &[]);
                        while let Some(row) = rows.try_next().await? {
                            yield row;
                        }
                    });
                    assert!(cursor.try_next().await?.is_some());
                    *abandoned.lock().unwrap() = Some(cursor);
                    Err::<(), _>(DatabaseError::InvalidQuery("discard cursor savepoint"))
                })
            },
            1,
        )
        .await;
    assert!(matches!(
        rolled_back,
        Err(DatabaseError::InvalidQuery("discard cursor savepoint"))
    ));
    connection
        .transaction_boxed(
            |_| {
                let connection = connection.clone();
                let mut cursor = abandoned.lock().unwrap().take().unwrap();
                Box::pin(async move {
                    loop {
                        match cursor.try_next().await {
                            Ok(Some(_)) => {}
                            Err(DatabaseError::TransactionCursorClosed) => break,
                            other => panic!("游标应报告原保存点已结束，实际为 {other:?}"),
                        }
                    }
                    assert!(cursor.try_next().await?.is_none());
                    assert_eq!(pg_open_cursors(&connection).await?, Value::from(0));
                    Ok(())
                })
            },
            1,
        )
        .await?;
    let mut cursor = connection.cursor(SELECT, &[]);
    assert!(cursor.try_next().await?.is_some());
    assert_eq!(pg_open_cursors(&connection).await?, Value::from(1));
    assert_eq!(cursor.try_collect::<Vec<_>>().await?.len(), 2100);
    assert_eq!(pg_open_cursors(&connection).await?, Value::from(0));
    Ok(())
}

#[tokio::test]
async fn postgres_native_sqlx_access_preserves_the_transaction() -> DatabaseResult<()> {
    use sqlx::{self, Postgres, Sqlite};

    if std::env::var_os("TEST_POSTGRES_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    }
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure(root.path().to_path_buf())
        .with_config(|_, _| {
            let url = std::env::var("TEST_POSTGRES_URL").unwrap();
            Ok(BTreeMap::from([(
                "database".into(),
                json!({"default": "primary", "connections": {"primary": {
                    "driver": "pgsql", "url": url, "native_driver": false, "max_connections": 2
                }}}),
            )]))
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::default_connection()?.typed::<Postgres>()?;
        let named = Db::connection(Some("primary"))?.typed::<Postgres>()?;
        assert!(Db::connection(Some("primary"))?.typed::<Sqlite>().is_err());
        let pool: sqlx::PgPool = connection.native_pool().await?;
        assert!(!pool.is_closed());

        connection
            .statement("CREATE TABLE native_access_probe (tags text[])", &[])
            .await?;
        connection.enable_query_log();
        let mut transaction = connection.begin_transaction().await?;
        let check = transaction
            .scope_boxed(|transaction| {
                let connection = connection.clone();
                let named = named.clone();
                Box::pin(async move {
                    let error = tokio::time::timeout(Duration::from_secs(1), named.acquire())
                        .await
                        .expect("活动事务中的池借用必须立即拒绝")
                        .expect_err("池连接无法加入当前事务");
                    assert!(error.to_string().contains("Transaction::native"));
                    let mut native = transaction.native::<Postgres>().await?;
                    sqlx::query("INSERT INTO native_access_probe VALUES ($1)")
                        .bind(vec!["alpha", "beta"])
                        .execute(&mut *native)
                        .await
                        .unwrap();
                    assert!(connection.get_query_log().is_empty());
                    let joined =
                        tokio::time::timeout(Duration::from_secs(1), Db::scalar("SELECT 1", &[]))
                            .await
                            .expect("普通查询不能等待已被原生守卫持有的会话");
                    assert!(matches!(
                        joined,
                        Err(DatabaseError::TransactionNativeActive)
                    ));
                    let mut outside = connection.clone().outside_transaction().acquire().await?;
                    let visible: i64 =
                        sqlx::query_scalar("SELECT count(*) FROM native_access_probe")
                            .fetch_one(&mut *outside)
                            .await
                            .unwrap();
                    assert_eq!(visible, 0);
                    drop(outside);
                    drop(native);

                    let count = connection
                        .table("native_access_probe")
                        .count_column("*")
                        .await?;
                    assert_eq!(count, 1);
                    Ok(())
                })
            })
            .await;
        let rollback = transaction.roll_back(None).await;
        check?;
        rollback?;
        assert_eq!(
            connection
                .table("native_access_probe")
                .count_column("*")
                .await?,
            0
        );
        write_native_tags(vec!["committed".into()]).await.unwrap();
        let mut outside = named.acquire().await?;
        let tags: Vec<String> = sqlx::query_scalar("SELECT tags FROM native_access_probe")
            .fetch_one(&mut *outside)
            .await
            .unwrap();
        assert_eq!(tags, ["committed"]);
        connection
            .statement("DROP TABLE native_access_probe", &[])
            .await?;
        Ok(())
    })
    .await
}

pub async fn write_native_tags(tags: Vec<String>) -> openrust::Result<()> {
    use openrust::database::Db;
    use sqlx::Postgres;

    let connection = Db::default_connection()?.typed::<Postgres>()?;
    let mut transaction = connection.begin_transaction().await?;
    {
        let mut native = transaction.native::<Postgres>().await?;
        sqlx::query("INSERT INTO native_access_probe (tags) VALUES ($1)")
            .bind(tags)
            .execute(&mut *native)
            .await?;
    }
    transaction.commit().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_native_access_rejects_active_cursors_and_closed_pools() -> DatabaseResult<()> {
    use sqlx::{self, Sqlite};

    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"notes","connections":{"notes":{
            "driver":"sqlite", "database":":memory:", "max_connections":1, "native_driver":false
        }}}),
    )]));
    let connection = DatabaseManager::new(Arc::new(config), ".")
        .connection(None)?
        .typed::<Sqlite>()?;
    let mut transaction = connection.begin_transaction().await?;
    transaction
        .scope_boxed(|transaction| {
            let connection = connection.clone();
            Box::pin(async move {
                let mut cursor = connection.cursor("SELECT 5 UNION ALL SELECT 6", &[]);
                assert!(cursor.try_next().await?.is_some());
                let attempt =
                    tokio::time::timeout(Duration::from_secs(1), transaction.native::<Sqlite>())
                        .await
                        .expect("流式游标已持有 SQLite 连接，原生访问应立即失败");
                assert!(matches!(
                    attempt,
                    Err(DatabaseError::TransactionCursorActive)
                ));
                drop(cursor);
                let mut native = transaction.native::<Sqlite>().await?;
                let actual: i64 = sqlx::query_scalar("SELECT 42")
                    .fetch_one(&mut *native)
                    .await
                    .unwrap();
                assert_eq!(actual, 42);
                Ok(())
            })
        })
        .await?;
    transaction.commit().await?;

    let pool = connection.native_pool().await?;
    pool.close().await;
    let attempt = tokio::time::timeout(Duration::from_secs(1), connection.acquire())
        .await
        .expect("调用方关闭当前池后应返回驱动错误");
    assert!(matches!(
        attempt,
        Err(DatabaseError::Pool {
            reason: openrust::database::PoolError::Closed,
            ..
        })
    ));
    let attempt = tokio::time::timeout(Duration::from_secs(1), connection.scalar("SELECT 1", &[]))
        .await
        .expect("普通查询不能对同一个关闭的连接池无限重试");
    assert!(matches!(
        attempt,
        Err(DatabaseError::Pool {
            reason: openrust::database::PoolError::Closed,
            ..
        })
    ));
    connection.disconnect();
    assert_eq!(connection.scalar("SELECT 1", &[]).await?, Value::from(1));
    Ok(())
}
