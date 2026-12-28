use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    config::{ConfigError, Environment, Repository, database::ConnectionConfig},
    contracts::{
        container::Container as _,
        events::{Dispatcher as _, Event, Listener},
        foundation::Application as _,
    },
    database::{
        Bindings, Connection, DatabaseCursorExt as _, DatabaseError, DatabaseManager,
        DatabaseResult, Db, Driver, QueryInfo, Value as DatabaseValue,
        events::{
            QueryBindings, QueryExecuted, QueryRole, TransactionBeginning, TransactionCommitted,
            TransactionCommitting, TransactionRolledBack,
        },
    },
    events::{
        Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult, ListenerResponse,
    },
    foundation::Application,
};
use serde_json::{Value, json};

const QUERY: &str = "SELECT 1 UNION ALL SELECT 2";

fn settings(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([(
        "database".into(),
        json!({
            "default": "main", "connections": {
                "main": {"driver": "sqlite", "database": ":memory:", "max_connections": 1, "acquire_timeout": 1, "native_driver": false},
                "native": {"driver": "sqlite", "database": ":memory:", "max_connections": 1, "acquire_timeout": 1, "native_driver": true}
            }
        }),
    )]
    .into())
}

fn ordinary_query_settings(
    root: &Path,
    environment: &Environment,
) -> Result<BTreeMap<String, Value>, ConfigError> {
    let mut config = settings(root, environment)?;
    if let Ok(url) = std::env::var("TEST_DATABASE_PRECISION_URL") {
        config.get_mut("database").unwrap()["connections"]["external"] =
            Value::try_from(ConnectionConfig::new(&url).max_connections(1)).unwrap();
    } else {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
    }
    Ok(config)
}

#[derive(Default)]
struct ExecutionProbe(Mutex<Vec<QueryInfo>>);

impl Listener for ExecutionProbe {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<QueryExecuted>()
                .ok_or(EventError::InvalidPayload)?;
            if let Some(info) = event.query_info() {
                self.0.lock().unwrap().push(info);
            }
            Ok(None)
        })
    }
}

#[tokio::test]
async fn facade_statements_keep_their_callers_until_polled() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(ordinary_query_settings)
        .create();
    app.boot().await.unwrap();

    let read_line = line!() + 1;
    let read = Db::select("SELECT 19", &[]);
    let write_line = line!() + 1;
    let write = Db::select_from_write_connection("SELECT 37", &[]);
    let scalar_line = line!() + 1;
    let scalar = Db::scalar("SELECT 44", &[]);
    app.scope(async {
        let name = if std::env::var_os("TEST_DATABASE_PRECISION_URL").is_some() {
            "external"
        } else {
            "native"
        };
        let connection = Db::connection(Some(name))?;
        let event = Arc::new(ExecutionProbe::default());
        connection.listen_event(event.clone())?;
        let listener = Arc::new(Mutex::new(Vec::new()));
        let captured = listener.clone();
        connection.listen(move |info| captured.lock().unwrap().push(info.clone()));
        let mut expected = vec![scalar_line, write_line, read_line];
        Db::using_connection(name, async {
            assert_eq!(scalar.await?, DatabaseValue::Integer(44));
            assert_eq!(write.await?.len(), 1);
            assert_eq!(read.await?.len(), 1);
            let create = "CREATE TABLE facade_caller_probe (id BIGINT NOT NULL)";
            expected.push(line!() + 1);
            Db::unprepared(create).await?;
            if matches!(connection.driver(), Driver::MySql | Driver::MariaDb) {
                expected.push(line!() + 1);
                let result = Db::select_result_sets("SELECT 48", &[], false);
                assert_eq!(result.await?.len(), 1);
            }
            let invalid = "DELETE FROM missing_facade_caller_table";
            let line = line!() + 1;
            let rejected = Db::delete(invalid, &[]);
            let error = rejected.await.unwrap_err();
            let info = error.query_error().unwrap();
            assert_eq!(info.location.file(), file!());
            assert_eq!(info.location.line(), line);
            Ok(())
        })
        .await?;

        let listened = listener.lock().unwrap();
        let dispatched = event.0.lock().unwrap();
        for observations in [&*listened, &*dispatched] {
            assert_eq!(observations.len(), expected.len());
            for (info, line) in observations.iter().zip(expected.iter().copied()) {
                assert_eq!(info.connection, name);
                assert_eq!(info.location.file(), file!());
                assert_eq!(info.location.line(), line);
            }
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn connection_and_transaction_aliases_keep_application_query_locations() -> DatabaseResult<()>
{
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(ordinary_query_settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let name = std::env::var_os("TEST_DATABASE_PRECISION_URL").map(|_| "external");
        let db = Db::connection(name)?;
        let create = "CREATE TABLE alias_caller_probe (id BIGINT NOT NULL)";
        db.unprepared(create).await?;
        let event = Arc::new(ExecutionProbe::default());
        db.listen_event(event.clone())?;
        let listener = Arc::new(Mutex::new(Vec::new()));
        let captured = listener.clone();
        db.listen(move |info| captured.lock().unwrap().push(info.clone()));

        macro_rules! operation {
            ($line:expr, $query:expr) => {{
                let expected = $line;
                let value = $query.await?;
                let notified = listener.lock().unwrap().pop().unwrap();
                let dispatched = event.0.lock().unwrap().pop().unwrap();
                for info in [notified, dispatched] {
                    assert!(
                        info.location
                            .file()
                            .ends_with("database_typed_cursor_observation.rs")
                    );
                    assert_eq!(info.location.line(), expected);
                }
                value
            }};
        }
        macro_rules! verify_aliases {
            ($consumer:ident) => {{
                let insert = "INSERT INTO alias_caller_probe (id) VALUES (20)";
                let update = "UPDATE alias_caller_probe SET id = 30";
                let select = "SELECT id FROM alias_caller_probe";
                let delete = "DELETE FROM alias_caller_probe";
                assert!(operation!(line!(), $consumer.insert(insert, &[])));
                assert_eq!(operation!(line!(), $consumer.update(update, &[])), 1);
                assert_eq!(
                    operation!(line!(), $consumer.scalar(select, &[])),
                    DatabaseValue::Integer(30)
                );
                assert_eq!(operation!(line!(), $consumer.delete(delete, &[])), 1);

                let invalid = "UPDATE missing_alias_caller_probe SET id = 25";
                // 这个调用展开到 verify_aliases! 的调用行。
                let line = line!();
                let error = $consumer.update(invalid, &[]).await.unwrap_err();
                let info = error.query_error().unwrap();
                assert!(
                    info.location
                        .file()
                        .ends_with("database_typed_cursor_observation.rs")
                );
                assert_eq!(info.location.line(), line);
                assert!(listener.lock().unwrap().is_empty());
                assert!(event.0.lock().unwrap().is_empty());
            }};
        }

        verify_aliases!(db);
        let mut tx = db.begin().await?;
        listener.lock().unwrap().clear();
        verify_aliases!(tx);
        tx.roll_back(None).await
    })
    .await
}

#[derive(Debug, PartialEq, Eq)]
enum TransactionDiagnostic {
    Hook(&'static str, usize),
    Query(&'static str, String),
    Event(&'static str, u32),
}

struct TransactionDiagnostics {
    name: String,
    calls: Mutex<Vec<TransactionDiagnostic>>,
    active: AtomicBool,
}

impl Listener for TransactionDiagnostics {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if !self.active.load(Ordering::SeqCst) {
                return Ok(None);
            }
            if let Some(event) = event.downcast_ref::<QueryExecuted>() {
                let info = event.query_info().ok_or(EventError::InvalidPayload)?;
                if info.connection == self.name {
                    assert_eq!(context.transaction().unwrap().level(), 2);
                    self.calls
                        .lock()
                        .unwrap()
                        .push(TransactionDiagnostic::Query("event", info.sql));
                }
                return Ok(None);
            }
            macro_rules! transaction_payload {
                ($kind:ty) => {
                    event
                        .downcast_ref::<$kind>()
                        .map(|event| (<$kind>::NAME, &event.connection, event.level))
                };
            }
            let (kind, connection, level) = transaction_payload!(TransactionBeginning)
                .or_else(|| transaction_payload!(TransactionCommitting))
                .or_else(|| transaction_payload!(TransactionCommitted))
                .or_else(|| transaction_payload!(TransactionRolledBack))
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(connection.name(), self.name);
            assert_eq!(
                context.transaction().map(|tx| tx.transaction_level()),
                (level > 0).then_some(level)
            );
            self.calls
                .lock()
                .unwrap()
                .push(TransactionDiagnostic::Event(kind, level));
            Ok(None)
        })
    }
}

#[tokio::test]
async fn transaction_controls_reach_scoped_query_and_event_consumers() -> DatabaseResult<()> {
    use TransactionDiagnostic::{Event, Hook, Query};

    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(ordinary_query_settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let name = if std::env::var_os("TEST_DATABASE_PRECISION_URL").is_some() {
            "external"
        } else {
            "main"
        };
        let manager = app.container().make::<DatabaseManager>().unwrap();
        let db = manager.connection(name)?;
        db.unprepared("CREATE TABLE transaction_diagnostic_probe (id BIGINT NOT NULL)")
            .await?;
        let other = manager.connection("native")?;
        let probe = Arc::new(TransactionDiagnostics {
            name: name.into(),
            calls: Mutex::default(),
            active: AtomicBool::new(true),
        });
        let block_root = Arc::new(AtomicBool::new(true));
        let block_nested = Arc::new(AtomicBool::new(true));
        for (scope, blocked_depth, reject) in
            [("manager", 0, block_root), ("connection", 1, block_nested)]
        {
            let observed = probe.clone();
            let hook = move |connection: &str, depth| {
                assert_eq!(connection, observed.name);
                observed.calls.lock().unwrap().push(Hook(scope, depth));
                if depth == blocked_depth && reject.swap(false, Ordering::SeqCst) {
                    return Err(DatabaseError::InvalidQuery("事务诊断测试拒绝开启事务"));
                }
                Ok(())
            };
            if scope == "manager" {
                manager.before_starting_transaction(hook);
            } else {
                db.before_starting_transaction(hook);
            }
        }
        let driver = db.driver();
        let begin = if matches!(driver, Driver::MySql | Driver::MariaDb) {
            "START TRANSACTION"
        } else {
            "BEGIN"
        };
        let insert = "INSERT INTO transaction_diagnostic_probe (id) VALUES (?)";
        let select = "SELECT 61";
        let location = Arc::new(AtomicUsize::new(0));
        for scope in ["manager", "connection"] {
            let observed = probe.clone();
            let location = location.clone();
            let listener = move |info: &QueryInfo| {
                if !observed.active.load(Ordering::SeqCst) {
                    return;
                }
                if info.connection == observed.name {
                    assert_eq!(info.driver, driver);
                    assert!(!info.read && !info.joined_transaction);
                    if info.sql == insert {
                        assert_eq!(
                            info.location.line() as usize,
                            location.load(Ordering::SeqCst)
                        );
                        assert_eq!(info.bindings.len(), 1);
                        assert!(info.bindings[0].value.is_none());
                    } else {
                        assert!(info.bindings.is_empty());
                        assert!(info.location.file().ends_with("transaction.rs"));
                    }
                } else {
                    assert_eq!(scope, "manager");
                    assert_eq!(info.connection, "native");
                    assert_eq!(info.sql, select);
                    assert!(info.read);
                }
                observed
                    .calls
                    .lock()
                    .unwrap()
                    .push(Query(scope, info.sql.clone()));
            };
            if scope == "manager" {
                manager.listen(listener);
            } else {
                db.listen(listener);
            }
        }
        let dispatcher = app.container().make::<Dispatcher>().unwrap();
        for event in [
            TransactionBeginning::NAME,
            TransactionRolledBack::NAME,
            TransactionCommitting::NAME,
            TransactionCommitted::NAME,
        ] {
            dispatcher
                .listen(event, probe.clone(), Delivery::Sync)
                .unwrap();
        }
        Db::listen(probe.clone())?;

        assert!(matches!(
            db.begin().await,
            Err(DatabaseError::InvalidQuery("事务诊断测试拒绝开启事务"))
        ));
        let mut tx = db.begin().await?;
        assert!(matches!(
            tx.begin().await,
            Err(DatabaseError::InvalidQuery("事务诊断测试拒绝开启事务"))
        ));
        assert_eq!(tx.level(), 1);
        let mut nested = tx.begin().await?;
        let params = [DatabaseValue::Integer(40)];
        location.store(line!() as usize + 1, Ordering::SeqCst);
        nested.insert(insert, &params[..]).await?;
        nested.rollback().await?;
        let mut nested = tx.begin().await?;
        let params = [DatabaseValue::Integer(80)];
        location.store(line!() as usize + 1, Ordering::SeqCst);
        nested.insert(insert, &params[..]).await?;
        nested.commit().await?;
        tx.commit().await?;
        assert_eq!(other.select(select, &[]).await?.len(), 1);

        let savepoint = "SAVEPOINT framework_savepoint_1";
        let rollback =
            "ROLLBACK TO SAVEPOINT framework_savepoint_1; RELEASE SAVEPOINT framework_savepoint_1";
        let release = "RELEASE SAVEPOINT framework_savepoint_1";
        assert_eq!(
            *probe.calls.lock().unwrap(),
            [
                Hook("manager", 0),
                Hook("manager", 0),
                Hook("connection", 0),
                Query("manager", begin.into()),
                Query("connection", begin.into()),
                Event(TransactionBeginning::NAME, 1),
                Hook("manager", 1),
                Hook("connection", 1),
                Hook("manager", 1),
                Hook("connection", 1),
                Query("manager", savepoint.into()),
                Query("connection", savepoint.into()),
                Event(TransactionBeginning::NAME, 2),
                Query("manager", insert.into()),
                Query("connection", insert.into()),
                Query("event", insert.into()),
                Query("manager", rollback.into()),
                Query("connection", rollback.into()),
                Event(TransactionRolledBack::NAME, 1),
                Hook("manager", 1),
                Hook("connection", 1),
                Query("manager", savepoint.into()),
                Query("connection", savepoint.into()),
                Event(TransactionBeginning::NAME, 2),
                Query("manager", insert.into()),
                Query("connection", insert.into()),
                Query("event", insert.into()),
                Query("manager", release.into()),
                Query("connection", release.into()),
                Event(TransactionCommitted::NAME, 1),
                Event(TransactionCommitting::NAME, 1),
                Query("manager", "COMMIT".into()),
                Query("connection", "COMMIT".into()),
                Event(TransactionCommitted::NAME, 0),
                Query("manager", select.into()),
            ]
        );
        probe.active.store(false, Ordering::SeqCst);
        assert_eq!(
            db.query("SELECT COUNT(*) FROM transaction_diagnostic_probe")
                .scalar::<i64>()
                .await?,
            Some(1)
        );
        assert_eq!(
            db.query("SELECT id FROM transaction_diagnostic_probe")
                .scalar::<i64>()
                .await?,
            Some(80)
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn query_guards_run_before_acquisition_and_stop_on_rejection() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let main = Db::default_connection()?;
        let calls = Arc::new(Mutex::new(Vec::new()));
        Db::before_executing({
            let calls = calls.clone();
            move |info| {
                assert!(info.elapsed.is_zero());
                calls.lock().unwrap().push(("global", info.clone()));
                if info.sql.starts_with("insert") {
                    return Err(DatabaseError::InvalidQuery("测试回调拒绝写入"));
                }
                Ok(())
            }
        })?;
        let native = Db::connection(Some("native"))?;
        for db in [main, native] {
            db.before_executing({
                let calls = calls.clone();
                move |info| {
                    calls.lock().unwrap().push(("local", info.clone()));
                    Ok(())
                }
            });
            db.unprepared("create table guard_probe (id bigint)")
                .await?;
            let mut held = db.begin_transaction().await?;
            db.enable_query_log();
            calls.lock().unwrap().clear();
            let line = line!() + 1;
            let query = db.query("insert into guard_probe values (?)");
            let result =
                tokio::time::timeout(Duration::from_secs(2), query.bind("hidden probe").insert())
                    .await
                    .unwrap();
            let error = result.unwrap_err();
            assert!(matches!(
                error.original(),
                DatabaseError::InvalidQuery("测试回调拒绝写入")
            ));
            assert_eq!(error.query_location().unwrap().line(), line);
            assert!(error.query_error().is_none());
            let application = openrust::Error::from(error);
            assert_eq!(application.location().unwrap().line(), line);
            assert!(application.is::<DatabaseError>());
            {
                let calls = calls.lock().unwrap();
                let [(phase, info)] = calls.as_slice() else {
                    panic!("拒绝后应停止调用其余回调");
                };
                assert_eq!(*phase, "global");
                assert_eq!(info.connection, db.get_name());
                assert_eq!(info.location.line(), line);
                assert!(!info.read && !info.joined_transaction);
                assert_eq!(info.bindings[0].type_name, std::any::type_name::<&str>());
                assert!(info.bindings[0].value.is_none());
            }
            assert!(db.get_query_log().is_empty());

            let line = line!() + 1;
            let query = db.query("select 24");
            let error = query.select().await.unwrap_err();
            assert!(matches!(
                error.original(),
                DatabaseError::Pool {
                    reason: openrust::database::PoolError::TimedOut,
                    ..
                }
            ));
            assert_eq!(error.query_location().unwrap().line(), line);
            assert!(error.query_error().is_none());
            held.roll_back(None).await?;

            let line = line!() + 1;
            let query = db.query("select ?").bind("hidden probe");
            let error = query.unprepared().await.unwrap_err();
            assert!(matches!(error.original(), DatabaseError::InvalidQuery(_)));
            assert_eq!(error.query_location().unwrap().line(), line);
            assert!(error.query_error().is_none());

            calls.lock().unwrap().clear();
            db.transaction_boxed(
                |tx| {
                    let db = db.clone();
                    let calls = calls.clone();
                    Box::pin(async move {
                        db.select_from_write_connection("select 19", &[]).await?;
                        let mut cursor = tx.query("select 23").cursor();
                        assert_eq!(calls.lock().unwrap().len(), 2);
                        assert!(cursor.try_next_with_source().await?.is_some());
                        assert!(cursor.try_next_with_source().await?.is_none());
                        let calls = calls.lock().unwrap();
                        let [
                            ("global", implicit),
                            ("local", _),
                            ("global", explicit),
                            ("local", _),
                        ] = calls.as_slice()
                        else {
                            panic!("应先运行管理器回调，再运行连接回调");
                        };
                        assert!(implicit.read && implicit.joined_transaction);
                        assert!(explicit.read && !explicit.joined_transaction);
                        assert_eq!(explicit.sql, "select 23");
                        Ok(())
                    })
                },
                1,
            )
            .await?;
            assert_eq!(
                db.query("select count(*) from guard_probe")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn managed_query_events_report_build_site_and_transaction_ownership() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        for name in ["main", "native"] {
            let db = Db::connection(Some(name))?;
            let probe = Arc::new(ExecutionProbe::default());
            db.listen_event(probe.clone())?;
            db.transaction_boxed(
                |tx| {
                    let db = db.clone();
                    let probe = probe.clone();
                    Box::pin(async move {
                        let line = line!() + 1;
                        let query = db.query("select ?");
                        let query = query.use_write_connection().bind_visible(Some(42i64));
                        assert_eq!(query.scalar::<i64>().await?, Some(42));
                        let location = line!() + 1;
                        let query = tx.query("select 77");
                        assert_eq!(query.scalar::<i64>().await?, Some(77));
                        let entries = probe.0.lock().unwrap();
                        let [implicit, explicit] = entries.as_slice() else {
                            panic!("应记录两条托管查询");
                        };
                        assert_eq!(implicit.location.line(), line);
                        assert_eq!(explicit.location.line(), location);
                        assert!(implicit.read && explicit.read);
                        assert!(implicit.joined_transaction && !explicit.joined_transaction);
                        assert_eq!(implicit.connection, name);
                        assert_eq!(implicit.driver, openrust::db::Driver::Sqlite);
                        assert_eq!(implicit.bindings[0].value.as_deref(), Some("Some(42)"));
                        assert!(!implicit.elapsed.is_zero() && !explicit.elapsed.is_zero());
                        Ok(())
                    })
                },
                1,
            )
            .await?;

            let mut holder = db.begin_transaction().await?;
            let waiting = Arc::new(tokio::sync::Notify::new());
            db.before_executing_with_transaction({
                let waiting = waiting.clone();
                move |sql, _, _, _| {
                    if sql == "select 99" {
                        waiting.notify_one();
                    }
                    Box::pin(async { Ok(()) })
                }
            });
            let delay = Duration::from_millis(80);
            let started = std::time::Instant::now();
            let (value, released) = tokio::time::timeout(Duration::from_secs(2), async {
                tokio::join!(db.query("select 99").scalar::<i64>(), async {
                    waiting.notified().await;
                    tokio::time::sleep(delay).await;
                    holder.roll_back(None).await
                })
            })
            .await
            .unwrap();
            released?;
            assert_eq!(value?, Some(99));
            let total = started.elapsed();
            let entries = probe.0.lock().unwrap();
            let pooled = entries.last().unwrap();
            assert!(!pooled.joined_transaction);
            assert!(total.saturating_sub(pooled.elapsed.into()) >= delay);
        }
        Ok(())
    })
    .await
}

#[derive(Default)]
struct ListenerProbe {
    connection_name: Option<String>,
    started: AtomicUsize,
    completed: AtomicUsize,
    completion: tokio::sync::Notify,
}

#[tokio::test]
async fn ordinary_query_events_preserve_timing_and_transaction_context() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(ordinary_query_settings)
        .create();
    app.boot().await.unwrap();
    let names = if std::env::var_os("TEST_DATABASE_PRECISION_URL").is_some() {
        &["external"][..]
    } else {
        &["main", "native"][..]
    };
    app.scope(async {
        for name in names {
            let db = Db::connection(Some(name))?;
            let probe = Arc::new(ExecutionProbe::default());
            db.listen_event(probe.clone())?;
            let mut holder = db.begin_transaction().await?;
            db.enable_query_log();
            let delay = Duration::from_millis(60);
            let sql = if db.get_driver_name() == "pgsql" {
                "SELECT CAST(:secret AS TEXT)"
            } else {
                "SELECT CAST(:secret AS CHAR)"
            };
            let waiting = Arc::new(tokio::sync::Notify::new());
            db.before_executing({
                let waiting = waiting.clone();
                move |info| {
                    if info.sql == sql {
                        waiting.notify_one();
                    }
                    Ok(())
                }
            });
            let params = [("secret", DatabaseValue::Text("private payload".into()))];
            let line = line!() + 1;
            let selecting = db.select_from_write_connection(sql, Bindings::Named(&params));
            let (selected, released) = tokio::time::timeout(Duration::from_secs(3), async {
                tokio::join!(selecting, async {
                    waiting.notified().await;
                    tokio::time::sleep(delay).await;
                    holder.roll_back(None).await
                })
            })
            .await
            .unwrap();
            released?;
            assert_eq!(selected?.len(), 1);
            let direct = probe.0.lock().unwrap().last().unwrap().clone();
            assert_eq!(direct.location.line(), line);
            assert_eq!(
                (direct.connection.as_str(), direct.driver),
                (*name, db.driver())
            );
            assert_eq!(direct.sql, sql);
            assert!(direct.read && !direct.joined_transaction);
            assert!(!direct.elapsed.is_zero());
            assert_eq!(direct.bindings.len(), 1);
            assert!(direct.bindings[0].value.is_none());

            let mut stream = db.cursor(QUERY, &[]);
            let cursor_started = std::time::Instant::now();
            assert!(stream.try_next_with_source().await?.is_some());
            let cursor = probe.0.lock().unwrap().last().unwrap().clone();
            assert_eq!(cursor.sql, QUERY);
            tokio::time::sleep(delay).await;
            assert!(stream.try_next_with_source().await?.is_some());
            assert!(stream.try_next_with_source().await?.is_none());
            drop(stream);
            let log = db.get_query_log();
            let entry = log.iter().find(|item| item.query == QUERY).unwrap();
            assert!(cursor.read && !cursor.joined_transaction);
            assert!(!cursor.elapsed.is_zero());
            assert!(
                cursor_started
                    .elapsed()
                    .saturating_sub(cursor.elapsed.into())
                    >= delay
            );
            assert_eq!(entry.read_write_type, QueryRole::Write);
            assert!(entry.time >= Duration::from(cursor.elapsed));
            let named = log.iter().find(|item| item.query == sql).unwrap();
            assert!(named.time.saturating_sub(direct.elapsed.into()) >= delay);
            assert!(matches!(&named.bindings, QueryBindings::Named(values)
                if values.as_slice() == [("secret".to_owned(), params[0].1.clone())]));

            db.transaction_boxed(
                |tx| {
                    let db = db.clone();
                    let probe = probe.clone();
                    Box::pin(async move {
                        assert_eq!(db.select("SELECT 12", &[]).await?.len(), 1);
                        let line = line!() + 1;
                        assert!(tx.unprepared("SELECT 13").await?);
                        let mut stream = tx.cursor(QUERY, &[]);
                        assert!(stream.try_next_with_source().await?.is_some());
                        assert!(stream.try_next_with_source().await?.is_some());
                        assert!(stream.try_next_with_source().await?.is_none());
                        drop(stream);
                        let events = probe.0.lock().unwrap();
                        let [joined, write, cursor] = &events[events.len() - 3..] else {
                            unreachable!();
                        };
                        assert!(joined.read && joined.joined_transaction);
                        assert!(!write.read && !write.joined_transaction);
                        assert_eq!(write.location.line(), line);
                        assert!(cursor.read && !cursor.joined_transaction);
                        Ok(())
                    })
                },
                1,
            )
            .await?;

            let mut session = db.get_schema_builder().session().await?;
            let line = line!() + 1;
            assert_eq!(session.select("SELECT 14", &[]).await?.len(), 1);
            let schema = probe.0.lock().unwrap().last().unwrap().clone();
            assert_eq!(schema.location.line(), line);
            assert!(schema.read && !schema.joined_transaction);
            assert!(!schema.elapsed.is_zero());
            session.close().await?;
        }
        Ok(())
    })
    .await
}

impl Listener for ListenerProbe {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<QueryExecuted>()
                .ok_or(EventError::InvalidPayload)?;
            if event.sql == QUERY
                && self
                    .connection_name
                    .as_deref()
                    .is_none_or(|name| name == event.connection.get_name())
            {
                self.started.fetch_add(1, Ordering::SeqCst);
                let response = event.connection.select("SELECT 77", &[]).await;
                if context.transaction().is_some() && event.connection.get_driver_name() != "pgsql"
                {
                    assert!(matches!(
                        response,
                        Err(DatabaseError::TransactionCursorActive)
                    ));
                } else {
                    assert_eq!(response.map_err(EventError::Transaction)?.len(), 1);
                }
                self.completed.fetch_add(1, Ordering::SeqCst);
                self.completion.notify_one();
            }
            Ok(None)
        })
    }
}

#[tokio::test]
async fn ordinary_cursor_observes_first_response_and_resumes_listeners() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(ordinary_query_settings)
        .create();
    app.boot().await.unwrap();
    let names = if std::env::var_os("TEST_DATABASE_PRECISION_URL").is_some() {
        &["external"][..]
    } else {
        &["main", "native"][..]
    };
    app.scope(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            for name in names {
                let connection = Db::connection(Some(name))?;
                let probe = Arc::new(ListenerProbe {
                    connection_name: Some((*name).into()),
                    ..ListenerProbe::default()
                });
                connection.listen_event(probe.clone())?;
                connection.enable_query_log();
                let notifications = Arc::new(Mutex::new(Vec::new()));
                let observed = notifications.clone();
                connection.listen(move |query| observed.lock().unwrap().push(query.sql.clone()));
                let mut cursor = connection.cursor(QUERY, &[]);
                assert!(cursor.try_next_with_source().await?.is_some());
                assert_eq!(connection.get_query_log()[0].query, QUERY);
                assert_eq!(probe.started.load(Ordering::SeqCst), 1);
                assert_eq!(probe.completed.load(Ordering::SeqCst), 0);
                drop(cursor);
                probe.completion.notified().await;
                assert_eq!(probe.completed.load(Ordering::SeqCst), 1);

                connection
                    .transaction_boxed(
                        |_| {
                            let connection = connection.clone();
                            let probe = probe.clone();
                            Box::pin(async move {
                                let mut cursor = connection.cursor(QUERY, &[]);
                                assert!(cursor.try_next_with_source().await?.is_some());
                                assert_eq!(probe.completed.load(Ordering::SeqCst), 2);
                                drop(cursor);
                                assert_eq!(connection.select("SELECT 85", &[]).await?.len(), 1);
                                Ok(())
                            })
                        },
                        1,
                    )
                    .await?;

                let empty = "SELECT 1 WHERE 1 = 0";
                assert!(
                    connection
                        .cursor(empty, &[])
                        .try_next_with_source()
                        .await?
                        .is_none()
                );
                let missing = "SELECT * FROM missing_cursor_observation_table";
                let line = line!() + 1;
                let mut cursor = connection.cursor(missing, &[]);
                let failure = futures_util::TryStreamExt::try_next(&mut cursor)
                    .await
                    .unwrap_err();
                drop(cursor);
                assert_eq!(failure.query_error().unwrap().location.line(), line);
                let mut cursor = connection.cursor(missing, &[]);
                let line = line!() + 1;
                let failure = cursor.try_next_with_source().await.unwrap_err();
                drop(cursor);
                let details = failure.query_error().unwrap();
                assert_eq!(details.location.line(), line);
                assert_eq!(details.sql, missing);
                assert_eq!(details.driver, connection.driver());
                assert!(details.read && !details.joined_transaction);
                assert!(
                    !notifications
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|sql| sql == missing)
                );
                let entries = connection.get_query_log();
                assert_eq!(
                    entries.iter().filter(|entry| entry.query == QUERY).count(),
                    2
                );
                assert_eq!(
                    entries.iter().filter(|entry| entry.query == empty).count(),
                    1
                );
                assert!(entries.iter().all(|entry| entry.query != missing));

                if connection.driver() == openrust::db::Driver::Postgres {
                    // 第一次 FETCH 返回 1000 行，第二批才触发除零。
                    let sql = "SELECT 1 / (1001 - n) FROM generate_series(1, 1001) AS t(n)";
                    let mut tx = connection.begin().await?;
                    let mut cursor = tx.cursor(sql, &[]);
                    let line = line!() + 1;
                    assert!(cursor.try_next_with_source().await?.is_some());
                    for _ in 1..1000 {
                        assert!(cursor.try_next_with_source().await?.is_some());
                    }
                    let failure = cursor.try_next_with_source().await.unwrap_err();
                    drop(cursor);
                    let details = failure.query_error().unwrap();
                    assert_eq!(details.sql, sql);
                    assert_eq!(details.location.line(), line);
                    assert_eq!(
                        notifications
                            .lock()
                            .unwrap()
                            .iter()
                            .filter(|item| *item == sql)
                            .count(),
                        1
                    );
                    tx.roll_back(None).await?;
                }

                if connection.get_driver_name() == "sqlite" {
                    let overflow = "SELECT 1 UNION ALL SELECT abs(-9223372036854775808)";
                    let mut cursor = connection.cursor(overflow, &[]);
                    assert!(cursor.try_next_with_source().await?.is_some());
                    let failure = cursor.try_next_with_source().await.unwrap_err();
                    drop(cursor);
                    assert_eq!(failure.query_error().unwrap().sql, overflow);
                    assert_eq!(
                        notifications
                            .lock()
                            .unwrap()
                            .iter()
                            .filter(|sql| *sql == overflow)
                            .count(),
                        1
                    );
                    assert_eq!(
                        connection
                            .get_query_log()
                            .iter()
                            .filter(|entry| entry.query == overflow)
                            .count(),
                        1
                    );
                    let mut tx = connection.begin().await?;
                    let mut cursor = tx.cursor(overflow, &[]);
                    let line = line!() + 1;
                    assert!(cursor.try_next_with_source().await?.is_some());
                    let failure = cursor.try_next_with_source().await.unwrap_err();
                    drop(cursor);
                    let details = failure.query_error().unwrap();
                    assert_eq!(details.sql, overflow);
                    assert_eq!(details.location.line(), line);
                    assert!(details.read && !details.joined_transaction);
                    assert_eq!(
                        notifications
                            .lock()
                            .unwrap()
                            .iter()
                            .filter(|sql| *sql == overflow)
                            .count(),
                        2
                    );
                    tx.roll_back(None).await?;
                }
            }
            Ok(())
        })
        .await
        .expect("游标与查询监听器应在五秒内完成")
    })
    .await
}

#[tokio::test]
async fn typed_cursor_records_first_response_and_allows_pooled_listener_reentry()
-> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::default_connection()?;
        let probe = Arc::new(ListenerProbe::default());
        connection.listen_event(probe.clone())?;
        connection.enable_query_log();
        let mut cursor = connection.query(QUERY).cursor();
        assert!(
            tokio::time::timeout(Duration::from_secs(2), cursor.try_next_with_source())
                .await
                .unwrap()?
                .is_some()
        );
        assert_eq!(connection.get_query_log()[0].query, QUERY);
        assert_eq!(probe.started.load(Ordering::SeqCst), 1);
        assert_eq!(probe.completed.load(Ordering::SeqCst), 0);
        assert!(cursor.try_next_with_source().await?.is_some());
        assert!(
            tokio::time::timeout(Duration::from_secs(2), cursor.try_next_with_source())
                .await
                .unwrap()?
                .is_none()
        );
        assert_eq!(probe.completed.load(Ordering::SeqCst), 1);
        assert_eq!(
            connection
                .get_query_log()
                .iter()
                .filter(|entry| entry.query == QUERY)
                .count(),
            1
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn typed_cursor_observes_joined_and_empty_results_at_the_first_response() -> DatabaseResult<()>
{
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::default_connection()?;
        let probe = Arc::new(ListenerProbe::default());
        connection.listen_event(probe.clone())?;
        connection.enable_query_log();
        connection
            .transaction_boxed(
                |_| {
                    let connection = connection.clone();
                    let probe = probe.clone();
                    Box::pin(async move {
                        let mut cursor = connection.query(QUERY).cursor();
                        assert!(cursor.try_next_with_source().await?.is_some());
                        assert_eq!(probe.completed.load(Ordering::SeqCst), 1);
                        drop(cursor);
                        assert_eq!(
                            connection.query("SELECT 85").scalar::<i64>().await?,
                            Some(85)
                        );
                        Ok(())
                    })
                },
                1,
            )
            .await?;
        assert_eq!(
            connection
                .get_query_log()
                .iter()
                .filter(|entry| entry.query == QUERY)
                .count(),
            1
        );
        let empty = "SELECT 1 WHERE 0";
        let mut cursor = connection.query(empty).cursor();
        assert!(cursor.try_next_with_source().await?.is_none());
        assert_eq!(
            connection
                .get_query_log()
                .iter()
                .filter(|entry| entry.query == empty)
                .count(),
            1
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn dropping_a_typed_cursor_resumes_its_pending_pooled_listener() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let connection = Db::default_connection()?;
        let probe = Arc::new(ListenerProbe::default());
        connection.listen_event(probe.clone())?;
        connection.enable_query_log();
        let mut cursor = connection.query(QUERY).cursor();
        assert!(cursor.try_next_with_source().await?.is_some());
        assert_eq!(probe.started.load(Ordering::SeqCst), 1);
        assert_eq!(probe.completed.load(Ordering::SeqCst), 0);
        drop(cursor);
        tokio::time::timeout(Duration::from_secs(2), probe.completion.notified())
            .await
            .expect("游标丢弃后监听器应完成");
        assert_eq!(probe.completed.load(Ordering::SeqCst), 1);
        assert_eq!(
            connection
                .get_query_log()
                .iter()
                .filter(|entry| entry.query == QUERY)
                .count(),
            1
        );
        Ok(())
    })
    .await
}

fn live_connection(root: &Path, url: String) -> DatabaseResult<Connection> {
    let configuration =
        json!({"default": "main", "connections": {"main": {"url": url, "max_connections": 1}}});
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            configuration,
        )]))),
        root,
    )
    .connection(None)
}

#[tokio::test]
async fn mysql_typed_cursor_records_first_response_after_an_early_drop() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let db = live_connection(root.path(), url)?;
    assert!(db.uses_native_driver());
    db.enable_query_log();
    let mut rows = db.query(QUERY).cursor();
    assert!(rows.try_next_with_source().await?.is_some());
    assert_eq!(db.get_query_log()[0].query, QUERY);
    drop(rows);
    assert_eq!(
        db.query("SELECT CAST(55 AS SIGNED)")
            .scalar::<i64>()
            .await?,
        Some(55)
    );
    assert_eq!(
        db.get_query_log()
            .iter()
            .filter(|entry| entry.query == QUERY)
            .count(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn postgres_fallback_typed_cursor_records_first_response_in_a_transaction()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let db = live_connection(root.path(), url)?;
    assert!(db.uses_native_driver());
    let mut tx = db.begin_transaction().await?;
    tx.query("CREATE TEMPORARY TABLE typed_cursor_probe (id BIGINT) ON COMMIT DROP")
        .statement()
        .await?;
    db.enable_query_log();
    let insert = "INSERT INTO typed_cursor_probe VALUES ($1), ($2) RETURNING id";
    let mut rows = tx.query(insert).bind(1_i64).bind(2_i64).cursor();
    assert!(rows.try_next_with_source().await?.is_some());
    assert_eq!(db.get_query_log()[0].query, insert);
    drop(rows);
    assert_eq!(
        tx.query("SELECT COUNT(*) FROM typed_cursor_probe")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    assert_eq!(
        db.get_query_log()
            .iter()
            .filter(|entry| entry.query == insert)
            .count(),
        1
    );
    tx.commit().await
}
