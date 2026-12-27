use futures_util::TryStreamExt as _;
use std::{
    collections::BTreeMap,
    fs,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    config::{ConfigError, Environment, Repository},
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::{
        container::Container as _,
        database::LostConnectionDetector as _,
        events::{Dispatcher as _, Event as EventPayload, Listener},
        foundation::Application as _,
        http::Kernel as _,
    },
    database::{
        Bindings, Connection, ConnectionInterface, DatabaseError, DatabaseManager,
        LostConnectionDetector, Transaction, Value,
        eloquent::{Model, ModelMetadata, ModelState},
        events::{
            ConnectionEstablished, QueryBindings, QueryExecuted, QueryRole, TransactionBeginning,
            TransactionCommitted, TransactionCommitting, TransactionRolledBack,
        },
        query::{col, random},
    },
    events::{
        Delivery, Dispatcher, EventContext, EventError, EventFuture, EventResult, ListenerResponse,
    },
    foundation::{
        Application,
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::Db,
};
use serde_json::json;

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "database-sql-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        fs::create_dir_all(root.join("database")).unwrap();
        fs::File::create(root.join("database/database.sqlite")).unwrap();
        Self(root)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn manager(root: &Root, config: serde_json::Value) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            config,
        )]))),
        &root.0,
    )
}

#[tokio::test]
async fn refused_database_connections_report_the_endpoint_before_pool_timeout() {
    // macOS 对已绑定但未监听的端口可能只丢弃 SYN。先释放临时端口，实际验证拒绝连接。
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let endpoint = socket.local_addr().unwrap();
    drop(socket);
    let root = Root::new();
    let manager = manager(
        &root,
        json!({
            "connections": {
                "pgsql": {"driver":"pgsql","host":"127.0.0.1","port":endpoint.port(),
                          "acquire_timeout":12,"sslmode":"disable","password":"private-fixture"},
            "typed_pgsql": {"driver":"pgsql","host":"127.0.0.1","port":endpoint.port(),
                      "acquire_timeout":12,"sslmode":"disable","password":"private-fixture"},
                "native_mysql": {"driver":"mysql","host":"127.0.0.1","port":endpoint.port(),
                          "acquire_timeout":12,"password":"private-fixture"},
                "mysql": {"driver":"mysql","host":"127.0.0.1","port":endpoint.port(),
                          "acquire_timeout":12,"password":"private-fixture"}
            }
        }),
    );

    let run = async {
        let pg = manager.connection(Some("pgsql")).unwrap();
        let mysql = manager.connection(Some("mysql")).unwrap();
        let typed_pg = manager.connection(Some("typed_pgsql")).unwrap();
        let native_mysql = manager.connection(Some("native_mysql")).unwrap();
        let (query, mysql_query, pg_lease, mysql_lease) = tokio::join!(
            pg.select("select 1", &[]),
            native_mysql.select("select 1", &[]),
            typed_pg.begin(),
            mysql.begin(),
        );
        [
            query.unwrap_err(),
            mysql_query.unwrap_err(),
            pg_lease.err().unwrap(),
            mysql_lease.err().unwrap(),
        ]
    };
    for error in tokio::time::timeout(Duration::from_secs(8), run)
        .await
        .unwrap()
    {
        let message = error.to_string();
        assert!(message.contains(&endpoint.to_string()), "{message}");
        assert!(!message.contains("private-fixture"));
        assert!(LostConnectionDetector.caused_by_lost_connection(&error));
        assert!(std::error::Error::source(error.original()).is_some());
        assert!(matches!(
            error.original(),
            DatabaseError::ConnectionRefused { endpoint: address, .. }
                if address == &endpoint.to_string()
        ));
    }
}

#[tokio::test]
async fn mysql_handshake_cancellation_releases_socket_and_pool_slot() {
    use openrust::database::PoolError;
    use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"connections":{"mysql":{
            "driver":"mysql","host":"127.0.0.1","port":listener.local_addr().unwrap().port(),
            "max_connections":1,"acquire_timeout":2
        }}}),
    );
    let db = manager.connection(Some("mysql")).unwrap();
    // 不发送服务端问候包，让连接停在握手中。每次都必须重新取得唯一的池名额。
    for wait_for_timeout in [false, true, false] {
        let mut query = Box::pin(db.select("select 1", &[]));
        let mut peer = tokio::select! {
            result = listener.accept() => result.unwrap().0,
            result = &mut query => panic!("握手前查询已结束：{result:?}"),
        };
        if wait_for_timeout {
            let error = timeout(Duration::from_secs(5), query)
                .await
                .unwrap()
                .unwrap_err();
            assert!(matches!(
                error.original(),
                DatabaseError::Pool {
                    reason: PoolError::TimedOut,
                    ..
                }
            ));
        } else {
            drop(query);
        }
        let read = timeout(Duration::from_secs(2), peer.read(&mut [0]))
            .await
            .expect("握手结束后仍占用套接字");
        assert_eq!(read.unwrap(), 0);
    }
}

#[tokio::test]
async fn saturated_network_pools_wait_for_an_existing_lease() {
    async fn verify(url: &str) {
        let root = Root::new();
        let manager = manager(
            &root,
            json!({
                "default":"main",
                "connections":{"main":{"url":url,"max_connections":1,"acquire_timeout":8}}
            }),
        );
        let connection = manager.connection(None).unwrap();
        let mut lease = connection.begin().await.unwrap();
        let query = connection.select("select 1", &[]);
        tokio::pin!(query);
        assert!(
            tokio::time::timeout(Duration::from_millis(3500), &mut query)
                .await
                .is_err()
        );
        lease.roll_back(None).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), query)
                .await
                .unwrap()
                .unwrap()
                .len(),
            1
        );
    }

    let postgres = std::env::var("TEST_POSTGRES_URL").ok();
    let mysql = std::env::var("TEST_MYSQL_URL").ok();
    assert!(postgres.is_some() || std::env::var_os("REQUIRE_POSTGRES").is_none());
    assert!(mysql.is_some() || std::env::var_os("REQUIRE_MYSQL").is_none());
    tokio::join!(
        async {
            if let Some(url) = postgres {
                verify(&url).await;
            }
        },
        async {
            if let Some(url) = mysql {
                verify(&url).await;
            }
        },
    );
}

#[tokio::test]
async fn sqlite_uses_default_file_and_rejects_bad_connections_and_driver_errors() {
    let root = Root::new();
    let db = DatabaseManager::new(Arc::new(Repository::new(BTreeMap::new())), &root.0);
    assert!(
        matches!(db.connection(Some("missing")), Err(DatabaseError::UnknownConnection(name)) if name == "missing")
    );
    let conn = db.connection(None).unwrap();
    assert_eq!(conn.get_name(), "sqlite");
    assert!(conn.uses_native_driver());
    assert_eq!(
        conn.get_database_name(),
        root.0.join("database/database.sqlite").to_str().unwrap()
    );
    assert!(conn.unprepared("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, payload BLOB, note TEXT); CREATE TABLE links (item_id INTEGER REFERENCES items(id))").await.unwrap());
    assert!(matches!(
        conn.scalar("SELECT ?", &[]).await,
        Err(DatabaseError::InvalidBindings {
            expected: 1,
            actual: 0
        })
    ));
    assert!(matches!(
        conn.scalar("SELECT 1", &[1.into()]).await,
        Err(DatabaseError::InvalidBindings {
            expected: 0,
            actual: 1
        })
    ));
    let text = "O'Reilly'); DROP TABLE items; --";
    assert!(
        conn.insert(
            "INSERT INTO items VALUES (?, ?, ?, ?)",
            &[
                1.into(),
                text.into(),
                Value::Bytes(vec![1, 2, 3]),
                Value::Null
            ]
        )
        .await
        .unwrap()
    );
    let row = conn
        .select_one(
            "SELECT name, payload, note FROM items WHERE id = ?",
            &[1.into()],
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("name"), Some(&Value::from(text)));
    assert_eq!(row.get_at(1), Some(&Value::Bytes(vec![1, 2, 3])));
    assert_eq!(row.get("note"), Some(&Value::Null));
    assert!(matches!(
        conn.scalar("SELECT id, name FROM items", &[]).await,
        Err(DatabaseError::InvalidScalar)
    ));
    assert_eq!(
        conn.scalar("SELECT id FROM items WHERE id = ?", &[99.into()])
            .await
            .unwrap(),
        Value::Null
    );
    let failed = conn
        .insert("INSERT INTO links VALUES (?)", &[123.into()])
        .await
        .unwrap_err();
    assert!(matches!(failed, DatabaseError::Sqlite { .. }));
    assert!(!format!("{failed:?}").contains("INSERT INTO"));
    assert!(failed.query_error().unwrap().sql.contains("INSERT INTO"));
    assert_eq!(
        conn.update(
            "UPDATE items SET name = ? WHERE id = ?",
            &["changed".into(), 1.into()]
        )
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        conn.delete("DELETE FROM items WHERE id = ?", &[1.into()])
            .await
            .unwrap(),
        1
    );

    let url_db = manager(
        &root,
        json!({
            "default":"memory",
            "connections":{
                "memory":{"driver":"mysql","url":"sqlite3::memory:"},
                "missing_file":{"driver":"sqlite","database":"missing.sqlite"},
                "unsupported":{"driver":"not-a-driver"}
            }
        }),
    );
    let memory = url_db.connection(None).unwrap();
    memory
        .statement("CREATE TABLE kept (id INTEGER)", &[])
        .await
        .unwrap();
    assert_eq!(
        url_db
            .connection(None)
            .unwrap()
            .scalar("SELECT COUNT(*) FROM kept", &[])
            .await
            .unwrap(),
        0.into()
    );
    let missing = url_db.connection(Some("missing_file")).unwrap();
    assert!(matches!(
        missing.scalar("SELECT 1", &[]).await,
        Err(DatabaseError::Sqlite { .. })
    ));
    assert!(!root.0.join("missing.sqlite").exists());
    assert!(matches!(
        url_db.connection(Some("unsupported")),
        Err(DatabaseError::UnsupportedDriver)
    ));
    let settings = json!({
        "default":"memory",
        "connections":{"memory":"sqlite://named?mode=memory"}
    });
    let first = manager(&root, settings.clone()).connection(None).unwrap();
    let second = manager(&root, settings).connection(None).unwrap();
    first
        .statement("CREATE TABLE app_local (id INTEGER)", &[])
        .await
        .unwrap();
    assert!(matches!(
        second.scalar("SELECT COUNT(*) FROM app_local", &[]).await,
        Err(DatabaseError::Sqlite { .. })
    ));
}

#[tokio::test]
async fn sqlite_framework_and_rusqlite_share_the_bundled_engine() {
    let root = Root::new();
    let path = root.0.join("database/native-engine.sqlite");
    let native = rusqlite::Connection::open(&path).unwrap();
    native
        .execute_batch(
            "create table engine_probe (id integer primary key, title text);
             insert into engine_probe values (1, 'native');",
        )
        .unwrap();

    let databases = manager(
        &root,
        json!({
            "default": "sqlite",
            "connections": {"sqlite": {"driver": "sqlite", "database": path}}
        }),
    );
    let connection = databases.connection(None).unwrap();
    assert_eq!(
        connection
            .scalar("select sqlite_version()", &[])
            .await
            .unwrap(),
        rusqlite::version().into()
    );
    assert_eq!(
        connection
            .scalar("select title from engine_probe where id = 1", &[])
            .await
            .unwrap(),
        "native".into()
    );
    connection
        .insert(
            "insert into engine_probe values (?, ?)",
            &[2.into(), "framework".into()],
        )
        .await
        .unwrap();
    let title: String = native
        .query_row("select title from engine_probe where id = 2", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(title, "framework");
}

#[tokio::test]
async fn sqlite_native_query_transactions_cursor_and_bindings() {
    let root = Root::new();
    let databases = manager(
        &root,
        json!({"default":"native","connections":{
            "native":"sqlite::memory:",
            "legacy":{"url":"sqlite::memory:?native_driver=false","native_driver":true}
        }}),
    );
    let connection = databases.connection(None).unwrap();
    assert!(connection.uses_native_driver());
    let legacy_connection = databases.connection(Some("legacy")).unwrap();
    assert!(legacy_connection.uses_native_driver());
    assert_eq!(
        legacy_connection
            .query("select 42")
            .scalar::<i64>()
            .await
            .unwrap(),
        Some(42)
    );
    connection
        .unprepared(
            "create table native_rows (id integer primary key, label text unique, flag boolean)",
        )
        .await
        .unwrap();
    let label = "first";
    let flag = true;
    let first = openrust::database::query!(
        connection,
        "insert into native_rows(label, flag) values ({label}, {flag}) returning id"
    )
    .insert_returning_id()
    .await
    .unwrap();
    assert_eq!(first, Some(1));
    let duplicate = connection
        .query("insert into native_rows(label, flag) values (?, ?)")
        .bind("first")
        .bind(false)
        .insert()
        .await
        .unwrap_err();
    assert!(duplicate.is_unique_violation());
    let mut tx = connection.begin_transaction().await.unwrap();
    tx.begin_transaction().await.unwrap();
    tx.query("insert into native_rows(label, flag) values (?, ?)")
        .bind("second")
        .bind(false)
        .insert()
        .await
        .unwrap();
    tx.roll_back(Some(1)).await.unwrap();
    let mut cursor = tx
        .query("select id, flag from native_rows where id = ?")
        .bind(1_i64)
        .cursor();
    let row = cursor.try_next().await.unwrap().unwrap();
    assert_eq!(row.get("flag"), Some(&Value::Bool(true)));
    assert!(cursor.try_next().await.unwrap().is_none());
    drop(cursor);
    tx.commit().await.unwrap();
    let sets = connection
        .query("select ? as name; select ? as name")
        .bind("left")
        .bind("right")
        .select_result_sets()
        .await
        .unwrap();
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0].rows[0].get("name"), Some(&"left".into()));
    assert_eq!(sets[1].rows[0].get("name"), Some(&"right".into()));
    assert_eq!(
        connection
            .table("native_rows")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn sqlite_connection_applies_url_and_default_pragmas() {
    let root = Root::new();
    let databases = manager(
        &root,
        json!({"connections": {
            "defaults": {"driver": "sqlite"},
            "file": {
                "url": "sqlite://database/test%20options.sqlite?mode=rwc&journal_mode=delete&synchronous=2&busy_timeout=1500&foreign_keys=off&statement_cache_capacity=0",
                "busy_timeout": 99,
                "foreign_key_constraints": true
            },
            "readonly": "sqlite://database/test%20options.sqlite?mode=ro",
            "memory": "sqlite:?busy_timeout=0",
            "named_memory": "sqlite://transient?mode=memory&cache=private",
            "bad_mode": "sqlite://database/db?mode=unknown",
            "bad_cache": "sqlite::memory:?cache=invalid",
            "bad_path": "sqlite://database/%FF",
            "wrong_timeout": "sqlite::memory:?busy_timeout=5s",
            "overflow_timeout": "sqlite::memory:?busy_timeout=2147483648",
            "wrong_journal": "sqlite::memory:?journal_mode=sideways",
            "wrong_sync": "sqlite::memory:?synchronous=",
            "wrong_foreign_keys": "sqlite::memory:?foreign_keys=?"
        }}),
    );
    for (name, journal, synchronous, timeout, foreign_keys) in [
        ("defaults", "wal", 1_i64, 5_000_i64, 1_i64),
        ("file", "delete", 2, 1_500, 0),
        ("readonly", "delete", 1, 5_000, 1),
        ("memory", "memory", 1, 0, 1),
        ("named_memory", "memory", 1, 5000, 1),
    ] {
        let db = databases.connection(Some(name)).unwrap();
        assert_eq!(
            db.scalar("PRAGMA journal_mode", &[]).await.unwrap(),
            journal.into()
        );
        assert_eq!(
            db.scalar("PRAGMA synchronous", &[]).await.unwrap(),
            synchronous.into()
        );
        assert_eq!(
            db.scalar("PRAGMA busy_timeout", &[]).await.unwrap(),
            timeout.into()
        );
        assert_eq!(
            db.scalar("PRAGMA foreign_keys", &[]).await.unwrap(),
            foreign_keys.into()
        );
    }
    assert!(root.0.join("database/test options.sqlite").is_file());
    assert!(
        databases
            .connection(Some("readonly"))
            .unwrap()
            .statement("CREATE TABLE read_only_probe (id INTEGER)", &[])
            .await
            .is_err()
    );
    for (name, field) in [
        ("wrong_timeout", "busy_timeout"),
        ("bad_mode", "url"),
        ("bad_cache", "url"),
        ("bad_path", "url"),
        ("overflow_timeout", "busy_timeout"),
        ("wrong_journal", "journal_mode"),
        ("wrong_sync", "synchronous"),
        ("wrong_foreign_keys", "foreign_keys"),
    ] {
        assert!(
            matches!(databases.connection(Some(name)), Err(DatabaseError::InvalidConfiguration(key)) if key == field)
        );
    }
}

#[tokio::test]
async fn sqlite_typed_options_open_files_and_enforce_read_only() {
    use openrust::config::database::{
        ConnectionConfig, SqliteJournalMode, SqliteOptions, SqliteSynchronous,
    };

    let root = Root::new();
    let path = "database/typed # settings.sqlite";
    let options = SqliteOptions::new()
        .filename(path)
        .journal_mode(SqliteJournalMode::Delete)
        .synchronous(SqliteSynchronous::Full)
        .busy_timeout(Duration::from_millis(1500))
        .foreign_keys(false)
        .statement_cache_capacity(0);
    let settings = |options: SqliteOptions| {
        serde_json::Value::try_from(ConnectionConfig::sqlite(options)).unwrap()
    };
    let databases = manager(
        &root,
        json!({"connections": {
            "missing": settings(options.clone()),
            "writer": settings(options.clone().create_if_missing(true)),
            "reader": settings(options.read_only(true)),
            "memory": settings(SqliteOptions::new().shared_cache(true)),
        }}),
    );
    assert!(
        databases
            .connection(Some("missing"))
            .unwrap()
            .scalar("SELECT 1", &[])
            .await
            .is_err()
    );
    assert!(!root.0.join(path).exists());
    let writer = databases.connection(Some("writer")).unwrap();
    for (sql, expected) in [
        ("PRAGMA journal_mode", "delete".into()),
        ("PRAGMA synchronous", 2.into()),
        ("PRAGMA busy_timeout", 1500.into()),
        ("PRAGMA foreign_keys", 0.into()),
    ] {
        assert_eq!(writer.scalar(sql, &[]).await.unwrap(), expected);
    }
    writer
        .statement("CREATE TABLE typed_settings (id INTEGER)", &[])
        .await
        .unwrap();
    assert!(root.0.join(path).is_file());
    {
        let reader = databases.connection(Some("reader")).unwrap();
        assert_eq!(
            reader
                .scalar("SELECT count(*) FROM typed_settings", &[])
                .await
                .unwrap(),
            0.into()
        );
        assert!(
            reader
                .statement("INSERT INTO typed_settings VALUES (1)", &[])
                .await
                .is_err()
        );
    }
    let memory = databases.connection(Some("memory")).unwrap();
    assert_eq!(memory.get_database_name(), ":memory:");
    assert_eq!(
        memory.scalar("PRAGMA foreign_keys", &[]).await.unwrap(),
        1.into()
    );
    assert!(
        serde_json::Value::try_from(ConnectionConfig::sqlite(
            SqliteOptions::new().busy_timeout(Duration::from_nanos(1))
        ))
        .is_err()
    );
}

#[tokio::test]
async fn postgres_tls_modes_preserve_typed_policy() {
    use openrust::config::database::{ConnectionConfig, PostgresOptions, SslMode};
    let root = Root::new();
    let options = PostgresOptions::new()
        .ssl_mode(SslMode::VerifyFull)
        .ssl_root_cert(root.0.join("private-missing-ca.pem"));
    let config = serde_json::Value::try_from(ConnectionConfig::postgres(options)).unwrap();
    let databases = manager(&root, json!({"connections": {"invalid": config}}));
    let Err(error) = databases.connection(Some("invalid")) else {
        panic!("缺失 CA 文件应拒绝连接");
    };
    assert!(matches!(error, DatabaseError::TlsConfiguration(_)));
    assert!(std::error::Error::source(&error).is_some());
    assert!(!error.to_string().contains("private-missing-ca"));
    assert_eq!("allow".parse::<SslMode>().unwrap(), SslMode::Allow);
    assert_eq!(SslMode::Allow.as_str(), "allow");
}

#[tokio::test]
#[ignore = "需要允许 TLS 和明文连接的隔离 PostgreSQL，使用独立验收目标 database_tls 的 postgres 用例"]
async fn postgres_tls_modes_select_transport_on_live_server() {
    use openrust::config::database::{ConnectionConfig, PostgresOptions};

    let root = Root::new();
    let raw = std::env::var("TEST_POSTGRES_DUAL_TLS_URL")
        .expect("请用独立验收目标 database_tls 的 postgres 用例提供隔离 PostgreSQL 连接");
    let url = url::Url::parse(&raw).unwrap();
    for (mode, encrypted) in [
        ("allow", false),
        ("prefer", true),
        ("require", true),
        ("disable", false),
    ] {
        let options = PostgresOptions::new()
            .host(url.host_str().unwrap())
            .port(url.port().unwrap())
            .username(url.username())
            .password(url.password().unwrap())
            .database(url.path().trim_start_matches('/'))
            .ssl_mode(mode.parse().unwrap());
        let config = serde_json::Value::try_from(ConnectionConfig::postgres(options)).unwrap();
        let databases = manager(&root, json!({"connections": {"probe": config}}));
        let db = databases.connection(Some("probe")).unwrap();
        let actual = db
            .scalar(
                "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(actual, Value::from(encrypted), "{mode}");
    }
}

#[tokio::test]
async fn postgres_typed_options_apply_tls_and_startup_settings() {
    if std::env::var_os("TEST_POSTGRES_TYPED_OPTIONS_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES_TYPED_OPTIONS").is_none());
        return;
    }
    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone())
        .with_config(postgres_typed_options_config)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        {
            let db = Db::default_connection().unwrap();
            assert!(db.uses_native_driver());
            let sql = "SELECT current_setting('application_name') AS name, current_setting('statement_timeout') AS timeout, current_schema()::text AS schema, ssl, client_dn FROM pg_stat_ssl WHERE pid = pg_backend_pid()";
            let row = db.select_one(sql, &[]).await.unwrap().unwrap();
            assert_eq!(row.get("name"), Some(&"typed connection".into()));
            assert_eq!(row.get("timeout"), Some(&"1300ms".into()));
            assert_eq!(row.get("schema"), Some(&"pg_catalog".into()));
            assert_eq!(row.get("ssl"), Some(&true.into()));
            assert_eq!(row.get("client_dn"), Some(&"/CN=typed-client".into()));
        }
        assert!(matches!(
            Db::connection(Some("no_key")),
            Err(DatabaseError::InvalidConfiguration("sslcert/sslkey"))
        ));
        for name in ["no_identity", "wrong_name"] {
            assert!(Db::connection(Some(name)).unwrap().scalar("SELECT 1", &[]).await.is_err());
        }
        let denied = Db::connection(Some("plain")).unwrap().scalar("SELECT 1", &[]).await.unwrap_err();
        assert!(matches!(
            denied.original(),
            DatabaseError::Postgres { source, .. }
                if source.code() == Some(&tokio_postgres::error::SqlState::INVALID_AUTHORIZATION_SPECIFICATION)
        ), "{denied:?}");
        let fallback = Db::connection(Some("allow")).unwrap();
        let row = fallback.select_one(
            "SELECT ssl, client_dn FROM pg_stat_ssl WHERE pid = pg_backend_pid()", &[]
        ).await.unwrap().unwrap();
        assert_eq!(row.get("ssl"), Some(&true.into()));
        assert_eq!(row.get("client_dn"), Some(&"/CN=typed-client".into()));
    })
    .await;
}

#[cfg(unix)]
#[tokio::test]
async fn postgres_typed_options_use_the_configured_unix_socket() {
    if std::env::var_os("TEST_POSTGRES_TYPED_SOCKET_DIR").is_none() {
        assert!(std::env::var_os("REQUIRE_POSTGRES_TYPED_SOCKET").is_none());
        return;
    }
    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone())
        .with_config(postgres_typed_options_config)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        {
            let db = Db::connection(Some("socket_native")).unwrap();
            assert!(db.uses_native_driver());
            assert_eq!(
                db.scalar("SELECT inet_client_addr() IS NULL", &[])
                    .await
                    .unwrap(),
                true.into()
            );
        }
    })
    .await;
}

#[tokio::test]
async fn configured_time_precision_truncates_typed_values_and_sets_schema_defaults() {
    use openrust::config::database::ConnectionConfig;
    use time::{
        PrimitiveDateTime, Time,
        macros::{datetime, time},
    };

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    let make = || {
        serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .time_precision(3)
                .max_connections(1),
        )
        .unwrap()
    };
    let manager = manager(
        &root,
        json!({"connections": {
            "native": make(),
            "invalid": {"url":url,"time_precision":7},
        }}),
    );
    assert!(matches!(
        manager.connection(Some("invalid")),
        Err(DatabaseError::InvalidConfiguration("time_precision"))
    ));
    assert!(serde_json::Value::try_from(ConnectionConfig::new(&url).time_precision(7)).is_err());
    {
        let name = "native";
        let db = manager.connection(Some(name)).unwrap();
        let mut schema = db.get_schema_builder();
        schema.drop_if_exists("precision_probe").await.unwrap();
        schema
            .create("precision_probe", |table| {
                table.time("wall_clock", None);
                table.date_time("civil_time", None);
                table.date_time("explicit_width", Some(6));
            })
            .await
            .unwrap();
        let wall_clock = time!(04:05:06.987999999);
        let civil_time = datetime!(2003-02-01 04:05:06.987999999);
        let sql = if db.get_driver_name() == "pgsql" {
            "insert into precision_probe (wall_clock, civil_time, explicit_width) values ($1, $2, $3)"
        } else {
            "insert into precision_probe (wall_clock, civil_time, explicit_width) values (?, ?, ?)"
        };
        let mut transaction = db.begin_transaction().await.unwrap();
        transaction
            .query(sql)
            .bind(wall_clock)
            .bind(civil_time)
            .bind(civil_time)
            .statement()
            .await
            .unwrap();
        transaction.commit().await.unwrap();
        assert_eq!(
            db.query("select wall_clock from precision_probe")
                .scalar::<Time>()
                .await
                .unwrap()
                .unwrap()
                .nanosecond(),
            987_000_000
        );
        for field in ["civil_time", "explicit_width"] {
            let sql = format!("select {field} from precision_probe");
            assert_eq!(
                db.query(openrust::database::AssertSqlSafe(sql))
                    .scalar::<PrimitiveDateTime>()
                    .await
                    .unwrap()
                    .unwrap()
                    .nanosecond(),
                987_000_000
            );
        }
        if db.get_driver_name() != "sqlite" {
            let columns = db.query("select cast(datetime_precision as bigint) as width from information_schema.columns where table_name = 'precision_probe' and table_schema = current_schema() order by column_name");
            let rows = if db.get_driver_name() == "pgsql" {
                columns.select().await.unwrap()
            } else {
                db.query("select cast(datetime_precision as signed) as width from information_schema.columns where table_name = 'precision_probe' and table_schema = database() order by column_name").select().await.unwrap()
            };
            assert_eq!(
                rows.iter()
                    .map(|row| row.try_get::<i64>("width").unwrap())
                    .collect::<Vec<_>>(),
                [3, 6, 3]
            );
        }
        schema.drop_if_exists("precision_probe").await.unwrap();
    }
}

#[tokio::test]
async fn framework_time_types_bind_across_database_drivers() {
    use openrust::{
        config::database::ConnectionConfig,
        database,
        time::{Timestamp, ZonedDateTime, civil},
    };

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    {
        let settings = serde_json::Value::try_from(
            ConnectionConfig::new(&url)
                .time_precision(3)
                .max_connections(1),
        )
        .unwrap();

        let db = manager(
            &root,
            json!({"default": "probe", "connections": {"probe": settings}}),
        )
        .connection(None)
        .unwrap();
        db.statement("drop table if exists time_binding_probe", &[])
            .await
            .unwrap();
        let instant_type = if db.get_driver_name() == "pgsql" {
            "timestamp(3) with time zone"
        } else {
            "datetime(3)"
        };
        let sql = format!(
            "create table time_binding_probe (day date, clock time(3), civil_time datetime(3), instant {instant_type}, missing {instant_type})"
        );
        let sql = if db.get_driver_name() == "pgsql" {
            sql.replace("datetime(3)", "timestamp(3)")
        } else {
            sql
        };
        db.statement(&sql, &[]).await.unwrap();
        let day = "2003-02-01".parse::<civil::Date>().unwrap();
        let clock = "04:05:06.987999999".parse::<civil::Time>().unwrap();
        let civil_time = civil::DateTime::from_parts(day, clock);
        let instant = "2003-02-01T00:05:06.987999999+05:30[Asia/Kolkata]"
            .parse::<ZonedDateTime>()
            .unwrap();
        let missing = None::<ZonedDateTime>;
        let mut tx = db.begin_transaction().await.unwrap();
        database::query!(tx, "insert into time_binding_probe values ({day}, {clock}, {civil_time}, {instant}, {missing})")
            .statement().await.unwrap();
        tx.commit().await.unwrap();
        let row = db
            .query("select day, clock, civil_time, instant, missing from time_binding_probe")
            .select_one()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get::<civil::Date>("day").unwrap(), day);
        assert_eq!(
            row.try_get::<civil::Time>("clock")
                .unwrap()
                .subsec_nanosecond(),
            987_000_000
        );
        assert_eq!(
            row.try_get::<civil::DateTime>("civil_time").unwrap(),
            "2003-02-01T04:05:06.987".parse().unwrap()
        );
        assert_eq!(
            row.try_get::<Timestamp>("instant").unwrap(),
            "2003-01-31T18:35:06.987Z".parse().unwrap()
        );
        assert_eq!(row.try_get::<Option<Timestamp>>("missing").unwrap(), None);

        if db.get_driver_name() == "pgsql" {
            assert_eq!(
                db.query("select pg_typeof($1)::text")
                    .bind(None::<Timestamp>)
                    .scalar::<String>()
                    .await
                    .unwrap()
                    .as_deref(),
                Some("timestamp with time zone")
            );
        }
        db.statement("drop table time_binding_probe", &[])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn managed_unsigned_bindings_follow_driver_integer_limits() {
    use openrust::{config::database::ConnectionConfig, database};

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    {
        let settings =
            serde_json::Value::try_from(ConnectionConfig::new(&url).max_connections(1)).unwrap();

        let db = manager(
            &root,
            json!({"default": "probe", "connections": {"probe": settings}}),
        )
        .connection(None)
        .unwrap();
        let driver = db.get_driver_name();
        let sql = match driver {
            "pgsql" => "select $1::numeric::text",
            "sqlite" => "select cast(? as text)",
            _ => "select cast(? as char)",
        };
        let mut tx = db.begin_transaction().await.unwrap();
        let upper = u64::MAX;
        let result = tx.query(sql).bind(upper).scalar::<String>().await;
        if matches!(driver, "mysql" | "mariadb") {
            assert_eq!(result.unwrap(), Some(upper.to_string()));
        } else {
            let error = result.unwrap_err();
            assert!(
                std::error::Error::source(&error).is_some_and(|source| source
                    .to_string()
                    .contains("无符号参数超出驱动的有符号整数范围")),
                "{error:?}"
            );
        }

        let word = 65_537usize;
        let missing = None::<usize>;
        let row = database::query!(tx, "select {word} as word, {missing} as missing")
            .select_one()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get::<usize>("word").unwrap(), word);
        assert_eq!(row.try_get::<Option<usize>>("missing").unwrap(), None);
        assert_eq!(
            tx.query(sql)
                .bind(i64::MAX as u64)
                .scalar::<String>()
                .await
                .unwrap(),
            Some(i64::MAX.to_string())
        );
        if driver == "pgsql" {
            let types = tx
                .query("select pg_typeof($1)::text as small_type, pg_typeof($2)::text as medium_type, pg_typeof($3)::text as wide_type")
                .bind(None::<u8>)
                .bind(1u16)
                .bind(1u32)
                .select_one()
                .await
                .unwrap()
                .unwrap();
            for column in ["small_type", "medium_type", "wide_type"] {
                assert_eq!(types.try_get::<String>(column).unwrap(), "bigint");
            }
        }
        tx.roll_back(None).await.unwrap();
    }
}

#[tokio::test]
async fn managed_binding_diagnostics_keep_caller_types_and_visibility() {
    use openrust::{config::database::ConnectionConfig, database::events::QueryBindings};

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    {
        let settings =
            serde_json::Value::try_from(ConnectionConfig::new(&url).max_connections(1)).unwrap();

        let db = manager(
            &root,
            json!({"default": "probe", "connections": {"probe": settings}}),
        )
        .connection(None)
        .unwrap();
        let sql = if db.get_driver_name() == "pgsql" {
            "select $1::bigint as shown, $2::text as hidden"
        } else {
            "select ? as shown, ? as hidden"
        };
        db.enable_query_log();
        let mut tx = db.begin_transaction().await.unwrap();
        let hidden = "private probe value";
        let row = tx
            .query(sql)
            .bind_visible(Some(17u16))
            .bind(hidden)
            .select_one()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get::<u16>("shown").unwrap(), 17);
        assert_eq!(row.try_get::<String>("hidden").unwrap(), hidden);
        tx.roll_back(None).await.unwrap();

        let log = db.get_query_log();
        let entry = log.iter().find(|entry| entry.query == sql).unwrap();
        let QueryBindings::Typed(bindings) = &entry.bindings else {
            panic!("托管查询应记录类型化参数诊断");
        };
        let [shown, hidden] = bindings.as_slice() else {
            panic!("查询日志应包含两个位置参数");
        };
        assert_eq!(shown.type_name, std::any::type_name::<Option<u16>>());
        assert_eq!(shown.value.as_deref(), Some("Some(17)"));
        assert_eq!(hidden.type_name, std::any::type_name::<&str>());
        assert!(hidden.value.is_none());
    }
}

#[tokio::test]
async fn postgres_read_only_writer_retires_without_implicit_query_replay() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    let root = Root::new();
    {
        let db = manager(
            &root,
            json!({"default":"writer","connections":{"writer":{
                "url":url,"max_connections":1
            }}}),
        )
        .connection(None)
        .unwrap();
        db.unprepared("create table readonly_probe (id integer)")
            .await
            .unwrap();
        // 序列不随语句回滚，首次调用和显式重试前的调用均模拟只读写端。
        db.unprepared("create sequence readonly_attempt")
            .await
            .unwrap();
        db.unprepared(
            "create function probe_writer() returns integer language plpgsql as $$
            begin
                if nextval('readonly_attempt') <= 2 then
                    raise exception 'read-only writer' using errcode = '25006';
                end if;
                return 1;
            end $$",
        )
        .await
        .unwrap();
        let sql = "insert into readonly_probe values (probe_writer())";
        let error = db.query(sql).statement().await.unwrap_err();
        assert_eq!(
            error.as_server_error().unwrap().code.as_deref(),
            Some("25006")
        );
        assert!(openrust::db::is_lost_connection(&error.into()));
        let attempts = "select last_value from readonly_attempt";
        assert_eq!(db.query(attempts).scalar::<i64>().await.unwrap(), Some(1));
        db.query(sql)
            .retry_on_lost_connection()
            .statement()
            .await
            .unwrap();
        assert_eq!(
            db.query("select count(*) from readonly_probe")
                .scalar::<i64>()
                .await
                .unwrap(),
            Some(1)
        );
        assert_eq!(db.query(attempts).scalar::<i64>().await.unwrap(), Some(3));
        db.unprepared("drop function probe_writer()").await.unwrap();
        db.unprepared("drop sequence readonly_attempt")
            .await
            .unwrap();
        db.unprepared("drop table readonly_probe").await.unwrap();
    }
}

#[tokio::test]
async fn constraint_errors_are_distinct_after_application_conversion() {
    let mut urls = vec!["sqlite::memory:".to_owned()];
    for driver in ["POSTGRES", "MYSQL"] {
        if let Ok(url) = std::env::var(format!("TEST_{driver}_URL")) {
            urls.push(url);
        } else {
            assert!(std::env::var_os(format!("REQUIRE_{driver}")).is_none());
        }
    }
    let root = Root::new();
    for url in urls {
        {
            let db = manager(
                &root,
                json!({"default":"probe","connections":{"probe":{
                    "url":url,"max_connections":1
                }}}),
            )
            .connection(None)
            .unwrap();
            if db.get_driver_name() == "sqlite" {
                db.unprepared("pragma foreign_keys = on").await.unwrap();
            }
            for sql in [
                "create table constraint_parent (id integer primary key)",
                "create table constraint_child (id integer primary key, parent_id integer, n integer check (n > 0), foreign key (parent_id) references constraint_parent(id))",
                "insert into constraint_parent values (1)",
                "insert into constraint_child values (1, 1, 1)",
            ] {
                db.unprepared(sql).await.unwrap();
            }
            for (sql, expected) in [
                (
                    "insert into constraint_child values (1, 1, 1)",
                    [true, false, false],
                ),
                (
                    "insert into constraint_child values (2, 2, 1)",
                    [false, true, false],
                ),
                (
                    "delete from constraint_parent where id = 1",
                    [false, true, false],
                ),
                (
                    "insert into constraint_child values (3, 1, 0)",
                    [false, false, true],
                ),
                (
                    "insert into constraint_child (missing) values (1)",
                    [false, false, false],
                ),
            ] {
                let error = db.query(sql).statement().await.unwrap_err();
                assert_eq!(error.query_error().unwrap().sql, sql);
                let server = error.as_server_error().unwrap();
                assert!(!server.message.is_empty());
                assert!(!server.is_lost_connection());
                if expected[0] {
                    assert_eq!(server.kind, openrust::db::ErrorKind::UniqueViolation);
                    match db.get_driver_name() {
                        "pgsql" => {
                            assert_eq!(server.code.as_deref(), Some("23505"));
                            assert_eq!(server.constraint.as_deref(), Some("constraint_child_pkey"));
                            assert!(server.routine.is_some());
                        }
                        "mysql" => {
                            assert_eq!(server.mysql_errno, Some(1062));
                            assert_eq!(server.code.as_deref(), Some("23000"));
                        }
                        "sqlite" => assert_eq!(server.code.as_deref(), Some("1555")),
                        driver => panic!("{driver}"),
                    }
                }
                let error: openrust::Error = error.into();
                assert_eq!(
                    [
                        openrust::db::is_unique_violation(&error),
                        openrust::db::is_foreign_key_violation(&error),
                        openrust::db::is_check_violation(&error)
                    ],
                    expected,
                    "{}: {error:?}",
                    db.get_driver_name()
                );
            }
            db.unprepared("drop table constraint_child").await.unwrap();
            db.unprepared("drop table constraint_parent").await.unwrap();
        }
    }
}

#[tokio::test]
async fn managed_query_failures_report_query_context_and_preserve_driver_errors() {
    use openrust::config::database::ConnectionConfig;

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    {
        let settings =
            serde_json::Value::try_from(ConnectionConfig::new(&url).max_connections(1)).unwrap();

        let db = manager(
            &root,
            json!({"default": "probe", "connections": {"probe": settings}}),
        )
        .connection(None)
        .unwrap();
        let hidden = "private-probe-label";
        let sql = if db.get_driver_name() == "pgsql" {
            "insert into query_error_probe (id, label) values ($1, $2)"
        } else {
            "insert into query_error_probe (id, label) values (?, ?)"
        };
        db.unprepared("create table query_error_probe (id bigint primary key, label varchar(64))")
            .await
            .unwrap();
        db.query(sql)
            .bind(17i64)
            .bind("first")
            .insert()
            .await
            .unwrap();
        let mut tx = db.begin_transaction().await.unwrap();
        let line = line!() + 1;
        let query = tx.query(sql);
        let error = query
            .bind_visible(Some(17i64))
            .bind(hidden)
            .insert()
            .await
            .unwrap_err();
        assert!(error.is_unique_violation());
        assert!(std::error::Error::source(&error).is_some());
        let context = error.query_error().unwrap();
        assert_eq!(context.connection, "probe");
        assert_eq!(context.driver, db.driver());
        assert_eq!(context.driver.as_str(), db.get_driver_name());
        assert_eq!(context.sql, sql);
        assert_eq!(context.location.line(), line);
        assert!(!context.read && !context.joined_transaction);
        assert!(!context.elapsed.is_zero());
        let bindings: &[openrust::db::Binding] = &context.bindings;
        let [visible, masked] = bindings else {
            panic!("查询错误应包含两个参数");
        };
        assert_eq!(visible.type_name, std::any::type_name::<Option<i64>>());
        assert_eq!(visible.value.as_deref(), Some("Some(17)"));
        assert_eq!(masked.type_name, std::any::type_name::<&str>());
        assert!(masked.value.is_none());
        assert!(error.to_string().contains(sql));
        assert!(!format!("{error:?} {context:?}").contains(hidden));
        tx.roll_back(None).await.unwrap();

        let sql = "select id from query_error_missing_table";
        let error = db.query(sql).cursor().try_next().await.unwrap_err();
        let context = error.query_error().unwrap();
        assert_eq!(context.connection, "probe");
        assert_eq!(context.sql, sql);
        assert!(context.read && !context.joined_transaction);
        assert!(context.bindings.is_empty());
        db.unprepared("drop table query_error_probe").await.unwrap();
    }
}

#[tokio::test]
async fn managed_insert_id_follows_returning_and_auto_increment_contracts() {
    use openrust::config::database::ConnectionConfig;

    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite:database/database.sqlite?mode=rwc".to_owned()
    });
    let root = Root::new();
    {
        let settings =
            serde_json::Value::try_from(ConnectionConfig::new(&url).max_connections(1)).unwrap();

        let db = manager(
            &root,
            json!({"default": "probe", "connections": {"probe": settings}}),
        )
        .connection(None)
        .unwrap();
        let driver = db.get_driver_name();
        let setup = match driver {
            "pgsql" => {
                "create temporary table insert_id_probe (id smallint primary key, label text not null)"
            }
            "sqlite" => {
                "create temporary table insert_id_probe (id integer primary key, label text not null)"
            }
            _ => {
                "create temporary table insert_id_probe (id bigint unsigned auto_increment primary key, label varchar(32) not null)"
            }
        };
        let mut tx = db.begin_transaction().await.unwrap();
        tx.unprepared(setup).await.unwrap();
        if matches!(driver, "mysql" | "mariadb") {
            let sql = "insert into insert_id_probe (label) values (?)";
            assert_eq!(
                tx.query(sql)
                    .bind("auto")
                    .insert_returning_id()
                    .await
                    .unwrap(),
                Some(1)
            );
        } else {
            // 返回投影与写入行的主键不同，验证 SQLite 没有读取连接缓存的行号。
            let sql = "insert into insert_id_probe values (9, 'first') returning id + 100";
            assert_eq!(
                tx.query(sql).insert_returning_id().await.unwrap(),
                Some(109)
            );
            assert_eq!(
                tx.query("insert into insert_id_probe values (9, 'ignored') on conflict do nothing returning id")
                    .insert_returning_id().await.unwrap(),
                None
            );
            assert!(matches!(
                tx.query("insert into insert_id_probe values (10, 'multiple') returning id, label")
                    .insert_returning_id()
                    .await,
                Err(DatabaseError::InvalidScalar)
            ));
            for sql in [
                "insert into insert_id_probe values (11, 'null') returning null",
                "insert into insert_id_probe values (12, 'text') returning label",
            ] {
                assert!(tx.query(sql).insert_returning_id().await.is_err());
            }
            // 直接返回 smallint 主键时仍能解码为 i64。
            assert_eq!(
                tx.query("insert into insert_id_probe values (13, 'last') returning id")
                    .insert_returning_id()
                    .await
                    .unwrap(),
                Some(13)
            );
            assert_eq!(
                tx.query("select count(*) from insert_id_probe")
                    .scalar::<i64>()
                    .await
                    .unwrap(),
                Some(5)
            );
        }
        tx.roll_back(None).await.unwrap();
    }
}

#[tokio::test]
async fn server_endpoint_candidates_fail_over_within_the_requested_role() {
    use openrust::config::database::{ConnectionConfig, Endpoint, Host};

    let Ok(url) = std::env::var("TEST_DATABASE_ENDPOINT_URL") else {
        assert!(std::env::var_os("REQUIRE_DATABASE_ENDPOINT").is_none());
        return;
    };
    let mut base = url::Url::parse(&url).unwrap();
    let endpoint = format!("{}:{}", base.host_str().unwrap(), base.port().unwrap());
    let refused = tokio::net::TcpSocket::new_v4().unwrap();
    refused.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let invalid = refused.local_addr().unwrap().to_string();
    let mut good_write = base.clone();
    let postgres = matches!(base.scheme(), "postgres" | "postgresql");
    if postgres {
        base.query_pairs_mut()
            .append_pair("application_name", "endpoint-reader");
        good_write
            .query_pairs_mut()
            .append_pair("application_name", "endpoint-writer");
    }
    let root = Root::new();
    let make = |read| {
        let configuration = ConnectionConfig::new(base.as_str())
            .acquire_timeout(Duration::from_millis(450))
            .sticky(false)
            .read(read)
            .write(Endpoint {
                hosts: vec![
                    Host::Address(invalid.clone()),
                    Host::Url(good_write.to_string()),
                ],
            });
        serde_json::Value::try_from(configuration).unwrap()
    };
    let read = Endpoint::hosts([invalid.clone(), endpoint]);
    let manager = manager(
        &root,
        json!({"connections": {
            "native": make(read),
            "unavailable": make(Endpoint::hosts([invalid.clone()])),
        }}),
    );
    {
        let name = "native";
        let write_selector = format!("{name}::write");
        let writer = manager.connection(write_selector.as_str()).unwrap();
        let connection = manager.connection(Some(name)).unwrap();
        assert_eq!(writer.scalar("SELECT 1", &[]).await.unwrap(), 1.into());
        assert_eq!(connection.scalar("SELECT 1", &[]).await.unwrap(), 1.into());
        assert!(
            connection
                .begin_transaction()
                .await
                .unwrap()
                .roll_back(None)
                .await
                .is_ok()
        );
        if postgres {
            let sql = "SELECT current_setting('application_name')";
            assert_eq!(
                writer.scalar(sql, &[]).await.unwrap(),
                "endpoint-writer".into()
            );
            assert_eq!(
                connection.scalar(sql, &[]).await.unwrap(),
                "endpoint-reader".into()
            );
        }
        assert!(!writer.server_version().await.unwrap().is_empty());
    }
    assert!(
        manager
            .connection(Some("unavailable"))
            .unwrap()
            .scalar("SELECT 1", &[])
            .await
            .is_err()
    );
    let writer = manager.connection(Some("unavailable::write")).unwrap();
    let expected = writer
        .query("SELECT version()")
        .scalar::<String>()
        .await
        .unwrap()
        .unwrap();
    let split = manager.connection(Some("unavailable")).unwrap();
    assert_eq!(split.server_version().await.unwrap(), expected);
}

#[tokio::test]
async fn postgres_typed_options_restore_an_artisan_snapshot_over_mutual_tls() {
    let Some(archive) = std::env::var_os("TEST_POSTGRES_TYPED_SNAPSHOT_ARCHIVE") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_TYPED_SNAPSHOT").is_none());
        return;
    };
    let root = Root::new();
    let create = || {
        Application::configure_at(root.0.clone())
            .with_config(postgres_typed_options_config)
            .create()
    };
    let run = async |command: &str| {
        assert_eq!(
            create()
                .handle_command(&[command.into(), "--database=snapshot".into()])
                .await
                .unwrap(),
            0,
            "{command}"
        );
    };
    if std::env::var_os("TEST_POSTGRES_TYPED_REFUSED_PORT").is_some() {
        assert_eq!(
            create()
                .handle_command(&[
                    "schema:dump".into(),
                    "--database=unavailable".into(),
                    "--without-migration-data".into(),
                    "--path=database/schema/unavailable.sql".into(),
                ])
                .await
                .unwrap(),
            1
        );
        assert!(!root.0.join("database/schema/unavailable.sql").exists());
    }
    run("migrate:install").await;
    let mut app = create();
    app.boot().await.unwrap();
    for name in ["create_native", "create_uncached"] {
        assert_eq!(
            create()
                .handle_command(&[
                    "migrate".into(),
                    format!("--database={name}").into(),
                    "--force".into(),
                    "--no-interaction".into()
                ])
                .await
                .unwrap(),
            0,
            "{name}"
        );
        let created = app
            .scope(async { Db::connection(Some(name)).unwrap() })
            .await;
        assert!(created.uses_native_driver());
        let prepared = created
            .query("SELECT count(*) FROM pg_prepared_statements")
            .scalar::<i64>()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(prepared > 0, name == "create_native", "{name}");
        assert!(
            created
                .get_schema_builder()
                .has_table("migrations")
                .await
                .unwrap()
        );
    }
    let db = app
        .scope(async { Db::connection(Some("snapshot")).unwrap() })
        .await;
    db.unprepared(
        "CREATE TABLE snapshot_probe (id integer PRIMARY KEY);
         INSERT INTO snapshot_probe VALUES (1);
         INSERT INTO migrations (migration, batch) VALUES ('snapshot_ledger_probe', 1);",
    )
    .await
    .unwrap();
    let rejected = root.0.join("database/schema/rejected-schema.sql");
    assert_eq!(
        create()
            .handle_command(&[
                "schema:dump".into(),
                "--database=no_identity".into(),
                "--without-migration-data".into(),
                "--path=database/schema/rejected-schema.sql".into(),
            ])
            .await
            .unwrap(),
        1
    );
    assert!(!rejected.exists());
    run("schema:dump").await;
    let sql = fs::read_to_string(root.0.join("database/schema/snapshot-schema.sql")).unwrap();
    assert!(sql.contains("CREATE TABLE public.snapshot_probe"));
    run("db:wipe").await;
    assert!(
        !db.get_schema_builder()
            .has_table("snapshot_probe")
            .await
            .unwrap()
    );
    run("migrate").await;
    assert_eq!(
        db.table("snapshot_probe").count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        db.table("migrations")
            .r#where("migration", "=", "snapshot_ledger_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    run("db:wipe").await;
    fs::copy(archive, root.0.join("database/schema/snapshot-schema.dump")).unwrap();
    run("migrate").await;
    assert_eq!(
        db.scalar("SELECT id FROM snapshot_archive_probe", &[])
            .await
            .unwrap(),
        42.into()
    );
}

fn postgres_typed_options_config(
    _: &Path,
    _: &Environment,
) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
    use openrust::config::database::{ConnectionConfig, Endpoint, PostgresOptions, SslMode};

    let url = std::env::var("TEST_POSTGRES_TYPED_OPTIONS_URL").unwrap();
    let url = url::Url::parse(&url).unwrap();
    let fixture_path = |name| PathBuf::from(std::env::var_os(name).unwrap());
    let options = PostgresOptions::new()
        .host(url.host_str().unwrap())
        .port(url.port().unwrap())
        .username(url.username())
        .password(url.password().unwrap())
        .database(url.path().trim_start_matches('/'))
        .ssl_mode(SslMode::VerifyFull)
        .ssl_root_cert(fixture_path("TEST_POSTGRES_TYPED_CA"))
        .ssl_client_cert(fixture_path("TEST_POSTGRES_TYPED_CERT"))
        .ssl_client_key(fixture_path("TEST_POSTGRES_TYPED_KEY"))
        .application_name("typed connection")
        .options("-c statement_timeout=1300 -c search_path=pg_catalog")
        .statement_cache_capacity(0);
    assert!(!format!("{options:?}").contains(url.password().unwrap()));
    let config = |options, native| {
        let mut value = serde_json::Value::try_from(ConnectionConfig::postgres(options)).unwrap();
        value["native_driver"] = serde_json::Value::Bool(native);
        value
    };
    let mut no_key = options.clone();
    no_key.ssl_client_key = None;
    let mut no_identity = no_key.clone();
    no_identity.ssl_client_cert = None;
    let wrong_name = options.clone().host("localhost");
    let snapshot = ConnectionConfig::postgres(options.clone().options("-c statement_timeout=1300"));
    let mut connections = json!({
        "native": config(options.clone(), true),
        "no_key": config(no_key, true),
        "no_identity": config(no_identity, true),
        "wrong_name": config(wrong_name, true),
        "plain": config(options.clone().ssl_mode(SslMode::Disable), true),
        "allow": config(options.clone().ssl_mode(SslMode::Allow), true),
        "snapshot": &snapshot,
        "create_native": config(options.clone().options("-c statement_timeout=1300").statement_cache_capacity(8).database("typed_creation_native"), true),
        "create_uncached": config(options.clone().options("-c statement_timeout=1300").statement_cache_capacity(0).database("typed_creation_uncached"), true),
    });
    if let Ok(refused) = std::env::var("TEST_POSTGRES_TYPED_REFUSED_PORT") {
        let host = url.host_str().unwrap();
        let invalid = format!("{host}:{refused}");
        connections["unavailable"] =
            json!(snapshot.clone().write(Endpoint::hosts([invalid.clone()])));
        connections["snapshot"] = json!(snapshot.write(Endpoint::hosts([
            invalid,
            format!("{host}:{}", url.port().unwrap()),
        ])));
    }
    if let Some(socket) = std::env::var_os("TEST_POSTGRES_TYPED_SOCKET_DIR") {
        let options = PostgresOptions::new()
            .host("127.0.0.1")
            .port(url.port().unwrap())
            .socket(PathBuf::from(socket))
            .username(url.username())
            .database(url.path().trim_start_matches('/'))
            .ssl_mode(SslMode::Disable);
        connections["socket_native"] = config(options.clone(), true);
    }
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en", "fallback_locale":"en"})),
        (
            "database".into(),
            json!({"default":"native", "connections":connections}),
        ),
    ]))
}

#[tokio::test]
async fn mysql_typed_options_reach_queries_and_artisan_over_mutual_tls() {
    let Ok(url) = std::env::var("TEST_MYSQL_TYPED_TLS_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL_TYPED_TLS").is_none());
        return;
    };
    let root = Root::new();
    let create = || {
        Application::configure_at(root.0.clone())
            .with_config(mysql_typed_tls_config)
            .create()
    };
    let mut app = create();
    app.boot().await.unwrap();
    let driver = url::Url::parse(&url).unwrap().scheme().to_owned();
    app.scope(async {
        {
            let (name, cached) = ("native", "native_cached");
            let db = Db::connection(Some(name)).unwrap();
            assert_eq!(db.get_driver_name(), driver);
            assert!(db.uses_native_driver());
            assert_eq!(
                db.scalar("SELECT @@character_set_connection", &[])
                    .await
                    .unwrap(),
                "latin1".into()
            );
            assert_mysql_tls(&db, true).await;
            let cached = Db::connection(Some(cached)).unwrap();
            let uncached_prepares = mysql_prepares_for_three_queries(&db).await;
            let cached_prepares = mysql_prepares_for_three_queries(&cached).await;
            assert!(uncached_prepares >= cached_prepares + 2, "{name}");
        }
        assert!(matches!(
            Db::connection(Some("incomplete")),
            Err(DatabaseError::InvalidConfiguration("ssl_cert/ssl_key"))
        ));
        for name in ["no_identity", "wrong_host"] {
            assert!(
                Db::connection(Some(name))
                    .unwrap()
                    .scalar("SELECT 1", &[])
                    .await
                    .is_err(),
                "{name}"
            );
        }
    })
    .await;

    let run = async |command: &str, database: &str| {
        assert_eq!(
            create()
                .handle_command(&[
                    command.into(),
                    format!("--database={database}").into(),
                    "--force".into(),
                    "--no-interaction".into()
                ])
                .await
                .unwrap(),
            0,
            "{command} {database}",
        );
    };
    for name in ["create_native", "create_cached"] {
        run("migrate", name).await;
        let db = app
            .scope(async { Db::connection(Some(name)).unwrap() })
            .await;
        assert!(
            db.get_schema_builder()
                .has_table("migrations")
                .await
                .unwrap()
        );
    }

    let db = app.scope(async { Db::default_connection().unwrap() }).await;
    run("migrate", "native").await;
    db.unprepared("CREATE TABLE snapshot_probe (id integer PRIMARY KEY)")
        .await
        .unwrap();
    db.statement("INSERT INTO snapshot_probe VALUES (42)", &[])
        .await
        .unwrap();
    db.statement(
        "INSERT INTO migrations (migration, batch) VALUES ('snapshot_ledger_probe', 1)",
        &[],
    )
    .await
    .unwrap();
    let rejected = root.0.join("database/schema/rejected-schema.sql");
    assert_eq!(
        create()
            .handle_command(&[
                "schema:dump".into(),
                "--database=no_identity".into(),
                "--without-migration-data".into(),
                "--path=database/schema/rejected-schema.sql".into(),
            ])
            .await
            .unwrap(),
        1
    );
    assert!(!rejected.exists());
    assert_eq!(
        create()
            .handle_command(&["schema:dump".into()])
            .await
            .unwrap(),
        0
    );
    assert!(root.0.join("database/schema/native-schema.sql").is_file());
    run("db:wipe", "native").await;
    assert!(
        !db.get_schema_builder()
            .has_table("snapshot_probe")
            .await
            .unwrap()
    );
    run("migrate", "native").await;
    assert!(
        db.get_schema_builder()
            .has_table("snapshot_probe")
            .await
            .unwrap()
    );
    assert_eq!(
        db.table("snapshot_probe").count_column("*").await.unwrap(),
        0
    );
    assert_eq!(
        db.table("migrations")
            .r#where("migration", "=", "snapshot_ledger_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

fn mysql_typed_tls_config(
    _: &Path,
    _: &Environment,
) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
    use openrust::config::database::SslMode;
    let raw = std::env::var("TEST_MYSQL_TYPED_TLS_URL").unwrap();
    let (driver, options) = mysql_typed_options(&raw);
    let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
    let options = options
        .ssl_mode(SslMode::VerifyFull)
        .ssl_root_cert(path("TEST_MYSQL_TYPED_CA"))
        .charset("latin1")
        .statement_cache_capacity(0);
    let cert = options
        .clone()
        .ssl_client_cert(path("TEST_MYSQL_TYPED_CERT"));
    let identity = cert.clone().ssl_client_key(path("TEST_MYSQL_TYPED_KEY"));
    let config = |options, native| mysql_typed_config(driver, options, native);
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
        (
            "database".into(),
            json!({"default":"native","connections":{
                "native": config(identity.clone(), true)?,
                "native_cached": config(identity.clone().statement_cache_capacity(8), true)?,
                "no_identity": config(options, true)?,
                "wrong_host": config(identity.clone().host("localhost"), true)?,
                "incomplete": config(cert, true)?,
                "create_native": config(identity.clone().database("typed_creation_native"), true)?,
                "create_cached": config(identity.statement_cache_capacity(8).database("typed_creation_cached"), true)?,
            }}),
        ),
    ]))
}

#[tokio::test]
async fn mysql_typed_tls_preference_falls_back_only_when_tls_is_unavailable() {
    use openrust::config::database::SslMode;
    let Ok(url) = std::env::var("TEST_MYSQL_TYPED_PLAIN_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL_TYPED_PLAIN").is_none());
        return;
    };
    let (driver, options) = mysql_typed_options(&url);
    let root = Root::new();
    let config =
        |mode, native| mysql_typed_config(driver, options.clone().ssl_mode(mode), native).unwrap();
    let mut connections = json!({
            "native": config(SslMode::Prefer, true),
            "disabled": config(SslMode::Disable, true),
            "required": config(SslMode::Require, true),
    });
    let socket = std::env::var_os("TEST_MYSQL_TYPED_SOCKET");
    if let Some(path) = socket.as_ref() {
        let options = options
            .clone()
            .port(1)
            .socket(PathBuf::from(path))
            .ssl_mode(SslMode::Disable);
        connections["socket"] = mysql_typed_config(driver, options, true).unwrap();
    }
    let db = manager(&root, json!({"connections": connections}));
    for name in ["native", "disabled"] {
        assert_mysql_tls(&db.connection(Some(name)).unwrap(), false).await;
    }
    if socket.is_some() {
        let socket = db.connection(Some("socket")).unwrap();
        assert_eq!(socket.uses_native_driver(), cfg!(unix));
        assert_mysql_tls(&socket, false).await;
    }
    assert!(
        db.connection(Some("required"))
            .unwrap()
            .scalar("SELECT 1", &[])
            .await
            .is_err()
    );
}

#[cfg(not(unix))]
#[tokio::test]
async fn unix_socket_requires_a_supported_platform_before_pool_acquisition() {
    let root = Root::new();
    for driver in ["mysql", "mariadb", "pgsql"] {
        {
            let db = manager(
                &root,
                json!({"connections":{
                    "local":{"driver":driver, "database":"fixture", "unix_socket":"db.sock"},
                    "tcp":{"driver":driver, "database":"fixture", "unix_socket":""}
                }}),
            );
            assert!(
                matches!(
                    db.connection(Some("local")),
                    Err(DatabaseError::InvalidConfiguration("unix_socket"))
                ),
                "{driver}"
            );
            assert!(db.connection(Some("tcp")).unwrap().uses_native_driver());
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn mysql_socket_driver_respects_transport_and_tls() {
    let root = Root::new();
    for (mode, native, expected) in [
        ("disabled", true, None),
        ("disabled", false, Some("native_driver")),
        ("preferred", true, Some("unix_socket")),
        ("required", true, Some("unix_socket")),
    ] {
        let db = manager(
            &root,
            json!({"connections": {"local": {
                "driver": "mysql", "database": "fixture", "unix_socket": "mysql.sock",
                "native_driver": native, "ssl_mode": mode
            }}}),
        );
        let local = db.connection(Some("local"));
        match expected {
            None => assert!(local.unwrap().uses_native_driver()),
            Some(key) => assert!(
                matches!(local, Err(DatabaseError::InvalidConfiguration(option)) if option == key)
            ),
        }
    }
}

async fn assert_mysql_tls(db: &Connection, encrypted: bool) {
    let row = db
        .select_one("SHOW SESSION STATUS LIKE 'Ssl_cipher'", &[])
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(row.get("Value"), Some(Value::Text(cipher)) if cipher.is_empty() != encrypted)
    );
}

async fn mysql_prepares_for_three_queries(db: &Connection) -> u64 {
    let count_prepares = async || {
        let row = db
            .select_one("SHOW SESSION STATUS LIKE 'Com_stmt_prepare'", &[])
            .await
            .unwrap()
            .unwrap();
        let Some(Value::Text(count)) = row.get("Value") else {
            panic!("未返回预备语句计数");
        };
        count.parse::<u64>().unwrap()
    };
    let before = count_prepares().await;
    for id in [1_i64, 2, 3] {
        assert_eq!(
            db.scalar("SELECT CAST(? AS SIGNED)", &[id.into()])
                .await
                .unwrap(),
            id.into()
        );
    }
    count_prepares().await - before
}

fn mysql_typed_options(raw: &str) -> (&str, openrust::config::database::MySqlOptions) {
    use openrust::config::database::MySqlOptions;
    let url = url::Url::parse(raw).unwrap();
    let options = MySqlOptions::new()
        .host(url.host_str().unwrap())
        .port(url.port().unwrap())
        .username(url.username())
        .password(url.password().unwrap())
        .database(url.path().trim_start_matches('/'));
    assert!(!format!("{options:?}").contains(url.password().unwrap()));
    (raw.split_once(':').unwrap().0, options)
}

fn mysql_typed_config(
    driver: &str,
    options: openrust::config::database::MySqlOptions,
    native: bool,
) -> Result<serde_json::Value, ConfigError> {
    use openrust::config::database::ConnectionConfig;
    let config = match driver {
        "mysql" => ConnectionConfig::mysql(options),
        "mariadb" => ConnectionConfig::mariadb(options),
        _ => panic!("未配置验收数据库驱动"),
    };
    let mut value = serde_json::Value::try_from(config.max_connections(1))?;
    value["native_driver"] = native.into();
    Ok(value)
}

#[tokio::test]
async fn endpoint_candidates_reject_legacy_driver_before_selection() {
    let root = Root::new();
    for driver in ["mysql", "mariadb", "pgsql"] {
        for role in ["read", "write"] {
            let db = manager(
                &root,
                json!({"connections":{"main":{
                    "driver":driver, "database":"fixture",
                    (role):[{"host":"first"}, {"host":"second", "native_driver":false}]
                }}}),
            );
            assert!(matches!(
                db.connection(Some("main")),
                Err(DatabaseError::InvalidConfiguration("native_driver"))
            ));
        }
    }
}

#[tokio::test]
async fn native_mysql_queries_and_transactions_use_the_selected_pool() {
    let Ok(url) = std::env::var("TEST_MYSQL_NATIVE_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL_NATIVE").is_none());
        return;
    };
    let root = Root::new();
    let databases = manager(
        &root,
        json!({
            "default": "main",
            "connections": {
                "main": { "url": url, "max_connections": 1 },
            "compat": { "url": url, "native_driver": false },
            "mixed": { "url": url, "native_driver": true, "read": { "native_driver": false } },
            "split": { "url": url, "read": { "native_driver": true } }
            }
        }),
    );
    let connection = databases.connection(None).unwrap();
    assert!(connection.uses_native_driver());
    assert!(matches!(
        databases.connection(Some("compat")),
        Err(DatabaseError::InvalidConfiguration("native_driver"))
    ));
    let bytes = Value::Bytes(vec![0, 255, 16]);
    let row = connection
        .select_one(
            "SELECT '?' AS literal, :data AS data, :second AS repeated /* ? */",
            Bindings::Named(&[("data", bytes.clone()), ("second", bytes.clone())]),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("literal"), Some(&"?".into()));
    assert_eq!(row.get("data"), Some(&bytes));
    assert_eq!(row.get("repeated"), Some(&bytes));

    connection
        .unprepared(
            "CREATE TABLE native_pool_probe (id BIGINT UNSIGNED PRIMARY KEY, title VARCHAR(64))",
        )
        .await
        .unwrap();
    assert_eq!(
        connection
            .query("INSERT INTO native_pool_probe VALUES (?, ?)")
            .bind(u64::MAX)
            .bind("已提交")
            .insert()
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let mut transaction = connection.begin_transaction().await.unwrap();
    transaction.begin_transaction().await.unwrap();
    transaction
        .query("INSERT INTO native_pool_probe VALUES (?, ?)")
        .bind(42_u64)
        .bind("撤销")
        .insert()
        .await
        .unwrap();
    transaction.roll_back(Some(1)).await.unwrap();
    transaction.commit().await.unwrap();
    let rows = connection
        .query("SELECT id FROM native_pool_probe ORDER BY id")
        .cursor()
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].try_get::<u64>("id").unwrap(), u64::MAX);
    assert!(matches!(
        databases.connection(Some("mixed")),
        Err(DatabaseError::InvalidConfiguration("native_driver"))
    ));
    let split = databases.connection(Some("split")).unwrap();
    let sets = split
        .query("SELECT title FROM native_pool_probe WHERE id = ?")
        .bind(u64::MAX)
        .select_result_sets()
        .await
        .unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(
        sets[0].rows[0].try_get::<String>("title").unwrap(),
        "已提交"
    );
    let before = connection
        .query("SELECT CONNECTION_ID()")
        .scalar::<u64>()
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            connection.query("SELECT SLEEP(2)").scalar::<i32>()
        )
        .await
        .is_err()
    );
    let after = connection
        .query("SELECT CONNECTION_ID()")
        .scalar::<u64>()
        .await
        .unwrap();
    assert_ne!(before, after);
    assert_eq!(
        connection
            .query("SELECT title FROM native_pool_probe")
            .scalar::<String>()
            .await
            .unwrap()
            .as_deref(),
        Some("已提交")
    );
    connection
        .unprepared("DROP TABLE native_pool_probe")
        .await
        .unwrap();
}

#[tokio::test]
async fn real_mysql_executes_prepared_queries_and_retires_cancelled_connections() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(
            std::env::var_os("REQUIRE_MYSQL").is_none(),
            "MySQL acceptance requires its isolated URL"
        );
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({
            "default":"server",
            "connections":{
                "server":{"driver":"sqlite","url":url,"host":"invalid.invalid","port":1,"username":"unused","password":"private-config","max_connections":1,"acquire_timeout":5},
            "locker":{"url":url,"max_connections":1,"acquire_timeout":5}
            }
        }),
    );
    let conn = db.connection(None).unwrap();
    let Value::Text(version) = conn.scalar("SELECT VERSION()", &[]).await.unwrap() else {
        panic!("expected version text")
    };
    assert!(version.starts_with("8.4."));
    let cipher = conn
        .select_one("SHOW SESSION STATUS LIKE 'Ssl_cipher'", &[])
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(cipher.get("Value"), Some(Value::Text(name)) if !name.is_empty()));
    conn.statement("DROP TABLE IF EXISTS rust_probe", &[])
        .await
        .unwrap();
    conn.statement("CREATE TABLE rust_probe (id BIGINT UNSIGNED PRIMARY KEY, title VARCHAR(64), amount DECIMAL(20,4), payload JSON, note TEXT NULL)", &[]).await.unwrap();
    let text = "O'Reilly'); --";
    conn.insert(
        "INSERT INTO rust_probe VALUES (?, ?, ?, ?, ?)",
        &[
            Value::Unsigned(u64::MAX),
            text.into(),
            "123456789.4321".into(),
            Value::Json(json!({"key":true})),
            Value::Null,
        ],
    )
    .await
    .unwrap();
    let row = conn
        .select_one(
            "SELECT * FROM rust_probe WHERE id = ?",
            &[Value::Unsigned(u64::MAX)],
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("id"), Some(&Value::Unsigned(u64::MAX)));
    assert_eq!(row.get("title"), Some(&text.into()));
    assert_eq!(row.get("amount"), Some(&"123456789.4321".into()));
    assert_eq!(row.get("payload"), Some(&Value::Json(json!({"key":true}))));
    assert_eq!(row.get("note"), Some(&Value::Null));
    let before = conn.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            conn.scalar("SELECT SLEEP(2)", &[])
        )
        .await
        .is_err()
    );
    let after = conn.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    assert_ne!(before, after);
    let locker = db.connection(Some("locker")).unwrap();
    locker
        .unprepared("LOCK TABLES rust_probe WRITE")
        .await
        .unwrap();
    let interrupted = tokio::time::timeout(
        Duration::from_millis(100),
        conn.scalar("SELECT COUNT(*) FROM rust_probe /* cold prepare */", &[]),
    )
    .await;
    locker.unprepared("UNLOCK TABLES").await.unwrap();
    assert!(
        interrupted.is_err(),
        "the metadata lock must block cold prepare"
    );
    let reopened = conn.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    assert_ne!(after, reopened);

    let error = conn
        .statement("SELECT * FROM private_missing_table", &[])
        .await
        .unwrap_err();
    assert!(!format!("{error:?}").contains("private_missing_table"));
    assert_eq!(
        conn.delete("DELETE FROM rust_probe WHERE title = ?", &[text.into()])
            .await
            .unwrap(),
        1
    );
    println!("MySQL {version}: prepared read/write, exact values and cancellation recovery passed");
}

fn config(_: &Path, _: &Environment) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
    use openrust::config::database::{ConnectionConfig, SqliteOptions};

    let mut writer = serde_json::Value::try_from(
        ConnectionConfig::sqlite(SqliteOptions::new().filename("database/database.sqlite"))
            .initialize("create temp table connection_initialized (id integer)")
            .initialize("insert into connection_initialized values (37)"),
    )?;
    writer["read"] = json!({"database":"database/reader.sqlite"});
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en"})),
        (
            "database".into(),
            json!({"default":"split","connections":{
                "split":writer,
                "reporting":{"driver":"sqlite","database":"database/reader.sqlite"}
            }}),
        ),
    ]))
}

async fn probe_value() -> Result<Value, DatabaseError> {
    let id = Db::transaction(
        |transaction| {
            Box::pin(async {
                let id = interface_probe(transaction).await?;
                assert_eq!(
                    Db::table("probe")?
                        .where_null("marker")
                        .value_untyped("id")
                        .await?,
                    id
                );
                let mut model = ProbeModel::query()?;
                model.where_null("marker");
                assert_eq!(model.value("id").await?, id);
                Ok(id)
            })
        },
        1,
    )
    .await?;
    let mut connection = Db::default_connection()?;
    assert_eq!(
        connection
            .query("select id from connection_initialized")
            .scalar::<i64>()
            .await?,
        Some(37)
    );
    assert_eq!(interface_probe(&mut connection).await?, id);
    let lookup = connection
        .table("probe")
        .select(["id"])
        .where_null("marker")
        .use_write_connection();
    assert_eq!(
        lookup.get::<Value>().await?.as_slice(),
        std::slice::from_ref(&id)
    );
    assert_eq!(lookup.first::<Value>().await?.as_ref(), Some(&id));
    assert_eq!(lookup.value::<Value>("id").await?.as_ref(), Some(&id));
    assert_eq!(
        lookup.pluck::<Value>("id").await?.as_slice(),
        std::slice::from_ref(&id)
    );
    let mut models = ProbeModel::query_on(&connection).use_write_pdo();
    models.where_null("marker");
    let all: Vec<ProbeModel> = models.get().await?;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].get_key(), Some(&id));
    assert_eq!(
        models.first().await?.as_ref().and_then(Model::get_key),
        Some(&id)
    );
    let Value::Integer(key) = &id else {
        panic!("预期整型主键");
    };
    assert_eq!(models.find_or_fail(key).await?.get_key(), Some(&id));
    let found: Vec<ProbeModel> = models.find_many([key, &-1]).await?;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].get_key(), Some(&id));
    assert_eq!(models.sole().await?.get_key(), Some(&id));
    Ok(id)
}

async fn scoped_probe(name: &str) -> Result<Value, DatabaseError> {
    let default = Db::default_connection_name()?;
    let mut model = ProbeModel::query()?;
    model.where_null("marker");
    let value = Db::using_connection(name, async {
        let task = openrust::task::spawn(async {
            Db::table("probe")?
                .use_write_connection()
                .where_null("marker")
                .value_untyped("id")
                .await
        });
        let blocking = openrust::task::spawn_blocking(Db::default_connection_name);
        assert_eq!(blocking.await.unwrap()?, name);
        let expected =
            Db::transaction(|transaction| Box::pin(interface_probe(transaction)), 1).await?;
        let modeled = model.use_write_pdo().value("id").await?;
        assert_eq!(modeled, expected);
        assert_eq!(task.await.unwrap()?, expected);
        let sampled = Db::table("probe")?
            .use_write_connection()
            .where_null("marker")
            .order_by_column(random(), "asc")
            .value_untyped("id")
            .await?;
        assert_eq!(sampled, expected);
        let mut source = Db::table("probe")?.select(["id"]).where_null("marker");
        let selected = Db::table("probe")?
            .from_sub(&mut source, "p")?
            .use_write_connection()
            .value_untyped("p.id")
            .await?;
        assert_eq!(selected, expected);
        let routed = Db::table("probe")?
            .connection(name)
            .use_write_connection()
            .where_null("marker")
            .value_untyped("id")
            .await?;
        assert_eq!(routed, expected);
        Ok(expected)
    })
    .await?;
    assert_eq!(Db::default_connection_name()?, default);
    Ok(value)
}

async fn interface_probe(connection: &mut dyn ConnectionInterface) -> Result<Value, DatabaseError> {
    let id = connection
        .table("probe", Some("p"))
        .use_write_pdo()
        .value_untyped("p.id")
        .await?;
    let found = connection
        .scalar(
            "SELECT id FROM probe WHERE id = :id",
            Bindings::Named(&[("id", id.clone())]),
            false,
        )
        .await?;
    assert_eq!(found, id);
    let count = connection
        .table("probe", Some("p"))
        .use_write_connection()
        .where_null("p.marker")
        .value_untyped(col("p.id").count_distinct().alias("records"))
        .await?;
    assert_eq!(count, Value::from(1));
    Ok(id)
}

fn replica(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let write = request.is("replica/write");
    let force_writer = request.is("replica/primary");
    Box::pin(async move {
        async fn read(write: bool, force_writer: bool) -> Result<Value, DatabaseError> {
            if write {
                Db::table("probe")?.increment("id", 1).await?;
            }
            let query =
                Db::table("probe")?.when(force_writer, |query| query.use_write_connection());
            let rows: Vec<_> = query.select(["id"]).cursor_rows().try_collect().await?;
            Ok(rows
                .first()
                .and_then(|row| row.get_at(0))
                .cloned()
                .unwrap_or(Value::Null))
        }
        let id = read(write, force_writer).await?;
        let Value::Integer(id) = id else {
            panic!("expected integer")
        };
        Ok(Response::new((StatusCode::OK, Body::from(id.to_string()))))
    })
}

struct ProbeModel(ModelState);

#[openrust::model::model(table = "probe")]
struct DeclaredRoutingProbe {
    id: i64,
    marker: Option<String>,
}

impl Model for ProbeModel {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("probe")
            .timestamps(None, None)
            .fillable(&["id", "marker"]);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

fn model_replica(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let force_writer = request.is("model-replica/primary");
    Box::pin(async move {
        let query = if force_writer {
            ProbeModel::on_write_connection()?
        } else {
            ProbeModel::query()?
        };
        let model = query.first_or_fail().await?;
        let Some(Value::Integer(id)) = model.get_key() else {
            panic!("expected integer")
        };
        Ok(Response::new((StatusCode::OK, Body::from(id.to_string()))))
    })
}

fn model_reload(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let mut model = ProbeModel::find_or_fail(1_000).await?;
        assert_eq!(model.get_attribute("marker"), Some(&"reader".into()));
        model.set_attribute("id", 999_i64);
        let fresh = model.fresh().await?.expect("写库中的模型应存在");
        assert_eq!(fresh.get_key(), Some(&1_000.into()));
        assert_eq!(fresh.get_attribute("marker"), Some(&"writer".into()));
        assert_eq!(model.get_key(), Some(&999.into()));
        model.refresh().await?;
        assert_eq!(model.get_key(), Some(&1_000.into()));
        assert_eq!(model.get_attribute("marker"), Some(&"writer".into()));
        assert!(!model.is_dirty()?);
        let existing = ProbeModel::query()?
            .create_or_first(
                [("id".into(), 1_000.into())].into(),
                openrust::database::eloquent::Attributes::new(),
            )
            .await?;
        assert_eq!(existing.get_attribute("marker"), Some(&"writer".into()));
        assert!(!existing.state().was_recently_created());
        Ok(Response::new((StatusCode::OK, Body::from("writer"))))
    })
}

fn model_find_or_create(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let found = ProbeModel::query()?
            .first_or_create(
                [("id".into(), 1_000.into())].into(),
                openrust::database::eloquent::relations::RelatedValues::deferred(|| {
                    panic!("写库已有记录时不应求值")
                }),
            )
            .await?;
        assert_eq!(found.get_attribute("marker"), Some(&"writer".into()));
        let typed = DeclaredRoutingProbe::first_or_create(
            DeclaredRoutingProbe::id.eq(1_000),
            DeclaredRoutingProbe::create().marker("ignored"),
        )
        .found_or_created()
        .await?;
        assert!(!typed.was_created());
        assert_eq!(typed.model().marker.as_deref(), Some("writer"));

        let updated = DeclaredRoutingProbe::update_or_create(
            DeclaredRoutingProbe::id.eq(1_000),
            DeclaredRoutingProbe::create().marker("reader"),
        )
        .found_or_created()
        .await?;
        assert!(!updated.was_created());
        let stored = Db::table("probe")?
            .r#where("id", "=", 1_000_i64)
            .use_write_connection()
            .value_untyped("marker")
            .await?;
        assert_eq!(stored, "reader".into());
        Ok(Response::new((StatusCode::OK, Body::from("updated"))))
    })
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    fn query(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let value = probe_value().await?;
            let Value::Integer(id) = value else {
                panic!("expected integer")
            };
            Ok(Response::new((StatusCode::OK, Body::from(id.to_string()))))
        })
    }
    fn dump(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { match dump_query()? {} })
    }
    fn scoped(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let name = request.route("connection").unwrap().to_owned();
        Box::pin(async move {
            let Value::Integer(id) = scoped_probe(&name).await? else {
                panic!("expected integer")
            };
            Ok(Response::new((StatusCode::OK, Body::from(id.to_string()))))
        })
    }
    fn transaction_cursor(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let count = transaction_cursor_probe().await?;
            Ok(Response::new((
                StatusCode::OK,
                Body::from(count.to_string()),
            )))
        })
    }
    fn transaction_tags(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let count = transaction_tags_probe().await?;
            Ok(Response::new((
                StatusCode::OK,
                Body::from(count.to_string()),
            )))
        })
    }
    let mut router = Router::new();
    router.get("/database", query);
    router.get("/database/dump", dump);
    router.get("/db-scope/{connection}", scoped);
    router.get("/db-transaction-cursor", transaction_cursor);
    router.get("/db-transaction-tags", transaction_tags);
    router.get("/replica/{mode}", replica);
    router.get("/model-reload", model_reload);
    router.get("/model-find-or-create", model_find_or_create);
    router.get("/model-replica/{mode}", model_replica);

    Ok(router)
}

const DUMP_SQL: &str = "select * from \"probe\" where \"id\" = 42";

fn dump_query() -> Result<std::convert::Infallible, DatabaseError> {
    Db::connection(None)?
        .table("probe")
        .r#where("id", "=", 42)
        .dd_raw_sql()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body) = incoming.into_parts();
    let mut request = Request::from_parts(parts, body);
    let (parts, body) = kernel.handle(&mut request).await.into_parts();
    axum::response::Response::from_parts(parts, body)
}

async fn prepare(root: &Root, id: i64) {
    let db = DatabaseManager::new(Arc::new(Repository::new(BTreeMap::new())), &root.0);
    let conn = db.connection(None).unwrap();
    let reader = root.0.join("database/reader.sqlite");
    fs::File::create(&reader).unwrap();
    let split = manager(
        root,
        json!({"connections":{"reader":{"driver":"sqlite","database":reader}}}),
    );
    let replica = split.connection(Some("reader")).unwrap();
    replica
        .statement(
            "CREATE TABLE probe (id INTEGER PRIMARY KEY, marker TEXT)",
            &[],
        )
        .await
        .unwrap();
    replica
        .insert(
            "INSERT INTO probe (id, marker) VALUES (?, NULL), (1000, 'reader')",
            &[(id * 10).into()],
        )
        .await
        .unwrap();
    conn.statement(
        "CREATE TABLE probe (id INTEGER PRIMARY KEY, marker TEXT)",
        &[],
    )
    .await
    .unwrap();
    conn.insert(
        "INSERT INTO probe (id, marker) VALUES (?, NULL), (1000, 'writer')",
        &[id.into()],
    )
    .await
    .unwrap();
}

async fn server(
    root: &Root,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<TransactionRecorder>,
    Arc<EstablishmentListener>,
) {
    let mut app = Application::configure_at(root.0.clone())
        .with_config(config)
        .with_route_files(Routing::new(routes))
        .create();
    app.boot().await.unwrap();
    let recorder = transaction_recorder(&app);
    let established = establishment_listener(&app, false, false);
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    (
        address,
        tokio::spawn(async move { axum::serve(listener, service).await.unwrap() }),
        recorder,
        established,
    )
}

async fn send(address: std::net::SocketAddr, path: &'static str, expected: &str) {
    send_with_status(address, path, 200, expected).await;
}

async fn send_with_status(
    address: std::net::SocketAddr,
    path: &'static str,
    status: u16,
    expected: &str,
) {
    let expected = expected.to_owned();
    tokio::task::spawn_blocking(move || {
        let timeout = Duration::from_secs(5);
        let mut stream = std::net::TcpStream::connect_timeout(&address, timeout).unwrap();
        stream.set_read_timeout(Some(timeout)).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let (header, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(
            header.starts_with(&format!("HTTP/1.1 {status} ")),
            "{path}: {header}\n{body}"
        );
        assert_eq!(body, expected);
    })
    .await
    .unwrap()
}

struct DatabaseCommand(CommandDefinition);
impl Command for DatabaseCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            if input.option("dump") == Some(json!(true)) {
                match dump_query()? {}
            }
            if input.option("transaction-cursor") == Some(json!(true)) {
                let count = transaction_cursor_probe()
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                output
                    .stdout
                    .push_str(&format!("transaction cursor {count}\n"));
                return Ok(0);
            }
            if input.option("transaction-tags") == Some(json!(true)) {
                let count = transaction_tags_probe()
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                output
                    .stdout
                    .push_str(&format!("transaction tags {count}\n"));
                return Ok(0);
            }
            let value = if input.option("reporting") == Some(json!(true)) {
                scoped_probe("reporting").await
            } else {
                probe_value().await
            }
            .map_err(|error| ConsoleError::new(error.to_string()))?;
            let Value::Integer(id) = value else {
                return Err(ConsoleError::new("expected integer"));
            };
            output.stdout.push_str(&format!("database probe {id}\n"));
            Ok(0)
        })
    }
}

fn commands(artisan: &mut openrust::console::Application) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(DatabaseCommand(CommandDefinition::new(
        clap::Command::new("db:probe")
            .arg(
                clap::Arg::new("dump")
                    .long("dump")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("reporting")
                    .long("reporting")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("transaction-cursor")
                    .long("transaction-cursor")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                clap::Arg::new("transaction-tags")
                    .long("transaction-tags")
                    .action(clap::ArgAction::SetTrue),
            ),
    ))))
}

async fn transaction_cursor_probe() -> Result<u64, DatabaseError> {
    Db::transaction(
        |_| {
            Box::pin(async {
                Db::statement(
                    "CREATE TEMP TABLE cursor_probe (id bigint) ON COMMIT DROP",
                    &[],
                )
                .await?;
                let connection = Db::default_connection()?;
                let mut abandoned = connection.cursor("SELECT generate_series(1, 2)", &[]);
                assert!(abandoned.try_next().await?.is_some());
                drop(abandoned);
                let limit = [1002.into()];
                let mut cursor = connection.cursor(
                    "SELECT id FROM generate_series(1, ?::integer) AS source(id) ORDER BY id",
                    &limit,
                );
                while let Some(row) = cursor.try_next().await? {
                    let id = row.get("id").ok_or(DatabaseError::InvalidScalar)?;
                    Db::statement(
                        "INSERT INTO cursor_probe VALUES ($1)",
                        std::slice::from_ref(id),
                    )
                    .await?;
                }
                Db::table("cursor_probe")?.count_column("*").await
            })
        },
        1,
    )
    .await
}

async fn transaction_tags_probe() -> openrust::Result<i64> {
    let connection = Db::default_connection()?;
    let mut transaction = connection.begin_transaction().await?;
    transaction
        .statement(
            "CREATE TEMP TABLE native_probe (tags text[]) ON COMMIT DROP",
            &[],
        )
        .await?;
    transaction
        .query("INSERT INTO native_probe (tags) VALUES ($1)")
        .bind(openrust::database::PgTextArray(&["http", "artisan"]))
        .insert()
        .await?;
    let count = transaction
        .query("SELECT cardinality(tags)::bigint FROM native_probe")
        .scalar::<i64>()
        .await?
        .unwrap();
    assert_eq!(
        transaction.table("native_probe").count_column("*").await?,
        1
    );
    let matching = transaction
        .query("SELECT tags FROM native_probe WHERE tags && $1")
        .bind(openrust::database::PgTextArray(&["http"]))
        .scalar::<Vec<String>>()
        .await?;
    assert_eq!(matching, Some(vec!["http".into(), "artisan".into()]));
    let tag = "http";
    let has_tag =
        openrust::database::query!(transaction, "SELECT {tag} = ANY(tags) FROM native_probe")
            .scalar::<bool>()
            .await?;
    assert_eq!(has_tag, Some(true));
    let minimum = 1_i64;
    assert_eq!(
        transaction
            .table("native_probe")
            .filter(openrust::database::raw!("cardinality(tags) > {minimum}"))
            .count_column("*")
            .await?,
        1
    );
    transaction.commit().await?;
    Ok(count)
}

#[tokio::test]
async fn postgres_transaction_cursor_runs_through_http_and_artisan() {
    const CHILD: &str = "TEST_TRANSACTION_CURSOR_CHILD";
    let Ok(_) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    fn config(
        _: &Path,
        _: &Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
        let url = std::env::var("TEST_POSTGRES_URL").unwrap();
        Ok(BTreeMap::from([
            ("app".into(), json!({"locale":"en"})),
            (
                "database".into(),
                json!({"default":"pg", "connections":{
                    "pg":{"url":url}
                }}),
            ),
        ]))
    }
    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone())
        .with_config(config)
        .with_artisan_commands(commands)
        .with_route_files(Routing::new(routes))
        .create();
    app.boot().await.unwrap();
    if let Ok(option) = std::env::var(CHILD) {
        assert_eq!(
            app.handle_command(&["db:probe".into(), option.into()])
                .await
                .unwrap(),
            0
        );
        return;
    }
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    send(address, "/db-transaction-cursor", "1002").await;
    send(address, "/db-transaction-tags", "2").await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    for (option, expected) in [
        ("--transaction-cursor", "transaction cursor 1002"),
        ("--transaction-tags", "transaction tags 2"),
    ] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "postgres_transaction_cursor_runs_through_http_and_artisan",
                "--nocapture",
            ])
            .env(CHILD, option)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{option}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.ends_with(expected))
        );
        assert!(output.stderr.is_empty());
    }
}

#[tokio::test]
async fn db_facade_reads_sqlite_through_real_http_and_artisan() {
    const CHILD: &str = "TEST_DATABASE_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        let mut app = Application::configure_at(PathBuf::from(&root))
            .with_config(config)
            .with_artisan_commands(commands)
            .create();
        app.boot().await.unwrap();
        let recorder = transaction_recorder(&app);
        let established = establishment_listener(&app, false, false);
        assert_eq!(app.handle_command(&["db:probe".into()]).await.unwrap(), 0);
        assert_eq!(established.calls.load(Ordering::SeqCst), 1);
        assert!(recorder.query_calls.load(Ordering::SeqCst) >= 2);
        assert_eq!(
            recorder.take(),
            [
                (TransactionBeginning::NAME, 1),
                (TransactionCommitting::NAME, 1),
                (TransactionCommitted::NAME, 0),
            ]
        );
        let app = Application::configure_at(PathBuf::from(&root))
            .with_config(config)
            .with_artisan_commands(commands)
            .create();
        assert_eq!(
            app.handle_command(&["db:probe".into(), "--reporting".into()])
                .await
                .unwrap(),
            0
        );
        let mut app = Application::configure_at(root.into())
            .with_artisan_commands(commands)
            .create();
        app.boot().await.unwrap();
        assert_eq!(
            app.handle_command(&["db:probe".into(), "--dump".into()])
                .await
                .unwrap(),
            1,
        );
        return;
    }
    let first = Root::new();
    let second = Root::new();
    tokio::join!(prepare(&first, 17), prepare(&second, 42));
    let ((a, x, events_a, established_a), (b, y, events_b, established_b)) =
        tokio::join!(server(&first), server(&second));
    tokio::join!(
        send(a, "/database", "17"),
        send(b, "/database", "42"),
        send(a, "/database", "17")
    );
    send(a, "/replica/read", "170").await;
    send(a, "/model-reload", "writer").await;
    send(a, "/model-find-or-create", "updated").await;
    tokio::join!(
        send(a, "/replica/write", "18"),
        send(b, "/replica/read", "420")
    );
    send(a, "/replica/read", "170").await;
    send(a, "/replica/primary", "18").await;
    send(a, "/model-replica/read", "170").await;
    send(a, "/model-replica/primary", "18").await;
    assert_eq!(established_a.calls.load(Ordering::SeqCst), 1);
    assert_eq!(established_b.calls.load(Ordering::SeqCst), 1);
    assert!(events_a.query_calls.load(Ordering::SeqCst) >= 4);
    assert!(events_b.query_calls.load(Ordering::SeqCst) >= 2);
    let mut observed = events_a.take();
    observed.sort_unstable();
    assert_eq!(
        observed,
        [
            (TransactionBeginning::NAME, 1),
            (TransactionBeginning::NAME, 1),
            (TransactionCommitted::NAME, 0),
            (TransactionCommitted::NAME, 0),
            (TransactionCommitting::NAME, 1),
            (TransactionCommitting::NAME, 1),
        ]
    );
    assert_eq!(
        events_b.take(),
        [
            (TransactionBeginning::NAME, 1),
            (TransactionCommitting::NAME, 1),
            (TransactionCommitted::NAME, 0),
        ]
    );
    tokio::join!(
        send(a, "/db-scope/reporting", "170"),
        send(a, "/db-scope/split", "18"),
        send(b, "/db-scope/reporting", "420")
    );
    send_with_status(b, "/database/dump", 500, DUMP_SQL).await;
    for server in [x, y] {
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "db_facade_reads_sqlite_through_real_http_and_artisan",
            "--nocapture",
        ])
        .env(CHILD, &second.0)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.ends_with("database probe 42"))
            .count(),
        1,
        "{stdout}"
    );
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.ends_with("database probe 420"))
            .count(),
        1,
        "{stdout}"
    );
    assert_eq!(stdout.matches(DUMP_SQL).count(), 1);
    assert!(output.stderr.is_empty());
}

#[tokio::test]
async fn observers_follow_savepoints_and_finish_before_callbacks()
-> openrust::db::DatabaseResult<()> {
    use openrust::db::{
        TransactionOutcome::{Committed, RolledBack},
        observe_transaction,
    };
    let root = Root::new();
    let mut configurations = vec![json!("sqlite::memory:")];
    for key in ["TEST_MYSQL_URL", "TEST_POSTGRES_URL"] {
        if let Ok(url) = std::env::var(key) {
            configurations.push(json!({"url":url}));
        }
    }
    for config in configurations {
        let db = manager(
            &root,
            json!({"default":"test","connections":{"test":config}}),
        )
        .connection(None)?;
        assert!(observe_transaction().is_none());
        let mut tx = db.begin().await?;
        let outer = tx.observe();
        let mut child = tx.begin().await?;
        let parent = child.observe();
        let nested = child
            .scope(async |tx| {
                let nested = tx.begin().await?;
                let observed = observe_transaction().unwrap();
                nested.rollback().await?;
                Ok(observed)
            })
            .await?;
        assert_eq!(nested.outcome(), Some(RolledBack));
        child.commit().await?;
        let mut sibling = tx.begin().await?;
        let inner = sibling.begin().await?;
        let released = inner.observe();
        inner.commit().await?;
        assert_eq!(released.outcome(), None);
        sibling.rollback().await?;
        assert_eq!(released.outcome(), Some(RolledBack));
        assert_eq!(parent.outcome(), None);
        let copy = parent.clone();
        tx.after_commit(move || async move {
            assert_eq!(copy.outcome(), Some(Committed));
            Err(DatabaseError::InvalidQuery("测试提交后失败"))
        })
        .await?;
        let (result, outcome) = tokio::join!(
            tx.commit(),
            tokio::time::timeout(Duration::from_secs(5), outer.wait())
        );
        assert!(matches!(result, Err(DatabaseError::AfterCommit { .. })));
        assert_eq!(outcome.unwrap(), Committed);
        assert_eq!(parent.wait().await, Committed);
        let tx = db.begin().await?;
        let dropped = tx.observe();
        drop(tx);
        assert_eq!(dropped.outcome(), Some(RolledBack));
    }
    Ok(())
}

#[tokio::test]
async fn postgres_unknown_commit_reaches_released_savepoint_observers()
-> openrust::db::DatabaseResult<()> {
    use openrust::db::TransactionOutcome::Unknown;
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"test","connections":{"test":{"url":url,"max_connections":1}}}),
    )
    .connection(None)?;
    let mut tx = db.begin().await?;
    let outer = tx.observe();
    let child = tx.begin().await?;
    let nested = child.observe();
    child.commit().await?;
    tx.unprepared("create temp table observer_probe (id integer);
        create function pg_temp.uncertain() returns trigger language plpgsql as $$
        begin raise exception using errcode = '40003', message = 'statement completion unknown'; end $$;
        create constraint trigger uncertain after insert on observer_probe
        deferrable initially deferred for each row execute function pg_temp.uncertain();
        insert into observer_probe values (1)").await?;
    let error = tx.commit().await.unwrap_err();
    assert_eq!(
        error.as_server_error().and_then(|s| s.code.as_deref()),
        Some("40003")
    );
    assert_eq!(outer.outcome(), Some(Unknown));
    drop(tx);
    assert_eq!(nested.wait().await, Unknown);
    db.begin().await?.rollback().await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_manual_transactions_savepoints_and_cancellation_keep_the_writer_consistent() {
    let root = Root::new();
    let manager = manager(
        &root,
        json!({
            "default":"memory","connections":{"memory":"sqlite::memory:"}
        }),
    );
    let connection = manager.connection(None).unwrap();
    connection
        .statement("CREATE TABLE txn (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    let mut transaction = connection.begin_transaction().await.unwrap();
    transaction
        .insert("INSERT INTO txn VALUES (1)", &[])
        .await
        .unwrap();
    transaction.begin_transaction().await.unwrap();
    transaction
        .insert("INSERT INTO txn VALUES (2)", &[])
        .await
        .unwrap();
    transaction.begin_transaction().await.unwrap();
    transaction
        .insert("INSERT INTO txn VALUES (3)", &[])
        .await
        .unwrap();
    assert_eq!(transaction.transaction_level(), 3);
    transaction.roll_back(Some(1)).await.unwrap();
    assert_eq!(transaction.transaction_level(), 1);
    assert_eq!(
        transaction
            .scalar("SELECT COUNT(*) FROM txn", &[])
            .await
            .unwrap(),
        1.into()
    );
    transaction.commit().await.unwrap();
    assert!(matches!(
        transaction.scalar("SELECT 1", &[]).await,
        Err(DatabaseError::TransactionClosed)
    ));

    let error = connection
        .transaction_boxed(
            |tx| {
                Box::pin(async {
                    tx.insert("INSERT INTO txn VALUES (4)", &[]).await?;
                    tx.insert("INSERT INTO txn VALUES (1)", &[]).await?;
                    Ok(())
                })
            },
            3,
        )
        .await
        .unwrap_err();
    assert!(error.is_unique_violation());
    let mut transaction = connection.begin_transaction().await.unwrap();
    transaction
        .insert("INSERT INTO txn VALUES (5)", &[])
        .await
        .unwrap();
    transaction.begin_transaction().await.unwrap();
    transaction
        .insert("INSERT INTO txn VALUES (6)", &[])
        .await
        .unwrap();
    drop(transaction);
    assert_eq!(
        connection
            .scalar("SELECT COUNT(*) FROM txn", &[])
            .await
            .unwrap(),
        1.into()
    );
}

#[tokio::test]
async fn real_mysql_transactions_retry_lock_failure_and_retire_cancelled_sessions() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"writer","connections":{
            "writer":{"url":url,"max_connections":1,"acquire_timeout":5},
            "locker":{"url":url,"max_connections":1,"acquire_timeout":5}
        }}),
    );
    fn writer_config(
        _: &Path,
        _: &Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
        let url = std::env::var("TEST_MYSQL_URL").unwrap();
        Ok([("database".into(), json!({
            "default":"writer","connections":{"writer":{"url":url,"max_connections":1,"acquire_timeout":5}}
        }))].into())
    }
    let (_app, writer, events) =
        record_transactions(Application::configure_at(root.0.clone()).with_config(writer_config))
            .await;
    writer.unprepared("DROP TABLE IF EXISTS rust_txn; CREATE TABLE rust_txn (id INT PRIMARY KEY, n INT); INSERT INTO rust_txn VALUES (1, 0)").await.unwrap();
    let mut locker = db
        .connection(Some("locker"))
        .unwrap()
        .begin_transaction()
        .await
        .unwrap();
    locker
        .update("UPDATE rust_txn SET n = 100 WHERE id = 1", &[])
        .await
        .unwrap();
    let (release, released) = tokio::sync::oneshot::channel();
    let release = Arc::new(std::sync::Mutex::new(Some(release)));
    let locker = tokio::spawn(async move {
        released.await.unwrap();
        locker.roll_back(None).await.unwrap();
    });
    let attempts = Arc::new(AtomicUsize::new(0));
    let rollbacks = Arc::new(AtomicUsize::new(0));
    let before_calls = Arc::new(AtomicUsize::new(0));
    let starts = before_calls.clone();
    writer.before_starting_transaction_with_context(move |_, _| {
        let starts = starts.clone();
        Box::pin(async move {
            starts.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    });
    writer
        .transaction_boxed(
            |tx| {
                let release = release.clone();
                let attempts = attempts.clone();
                let rollbacks = rollbacks.clone();
                Box::pin(async move {
                    tx.after_roll_back(move || {
                        Box::pin(async move {
                            rollbacks.fetch_add(1, Ordering::SeqCst);
                            Ok(())
                        })
                    })?;
                    let attempt = attempts.fetch_add(1, Ordering::SeqCst);
                    tx.unprepared("SET SESSION innodb_lock_wait_timeout = 1")
                        .await?;
                    let result = tx
                        .update("UPDATE rust_txn SET n = n + 1 WHERE id = 1", &[])
                        .await;
                    if attempt == 0 {
                        assert!(result.is_err(), "the competing lock must force a retry");
                        release.lock().unwrap().take().unwrap().send(()).unwrap();
                    }
                    result
                })
            },
            2,
        )
        .await
        .unwrap();
    locker.await.unwrap();
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert_eq!(before_calls.load(Ordering::SeqCst), 2);
    assert_eq!(rollbacks.load(Ordering::SeqCst), 1);
    assert_eq!(
        events.take(),
        [
            (TransactionBeginning::NAME, 1),
            (TransactionRolledBack::NAME, 0),
            (TransactionBeginning::NAME, 1),
            (TransactionCommitting::NAME, 1),
            (TransactionCommitted::NAME, 0),
        ]
    );
    assert_eq!(
        writer
            .scalar("SELECT n FROM rust_txn WHERE id = 1", &[])
            .await
            .unwrap(),
        1.into()
    );

    let mut tx = writer.begin_transaction().await.unwrap();
    let before = tx.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    tx.update("UPDATE rust_txn SET n = 900 WHERE id = 1", &[])
        .await
        .unwrap();
    let nested: Result<(), _> = tx
        .transaction(|nested| {
            Box::pin(async {
                nested
                    .update("UPDATE rust_txn SET n = 800 WHERE id = 1", &[])
                    .await?;
                nested
                    .scalar("SELECT * FROM rust_missing_txn_table", &[])
                    .await?;
                Ok(())
            })
        })
        .await;
    assert!(nested.is_err());
    assert_eq!(
        tx.scalar("SELECT n FROM rust_txn WHERE id = 1", &[])
            .await
            .unwrap(),
        900.into()
    );
    assert!(
        tokio::time::timeout(
            Duration::from_millis(100),
            tx.scalar("SELECT SLEEP(2)", &[])
        )
        .await
        .is_err()
    );
    assert!(matches!(
        tx.commit().await,
        Err(DatabaseError::TransactionInterrupted)
    ));
    drop(tx);
    assert_ne!(
        writer.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(),
        before
    );
    assert_eq!(
        writer
            .scalar("SELECT n FROM rust_txn WHERE id = 1", &[])
            .await
            .unwrap(),
        1.into()
    );
}

#[tokio::test]
async fn sqlite_direct_alias_uses_the_writer_and_reports_its_own_name() {
    let root = Root::new();
    fs::File::create(root.0.join("database/reader.sqlite")).unwrap();
    fs::File::create(root.0.join("database/writer.sqlite")).unwrap();
    let db = manager(
        &root,
        json!({"default":"split","connections":{
            "split":{"driver":"sqlite","database":"database/database.sqlite",
                     "read":{"database":"database/reader.sqlite"},
                     "write":{"database":"database/writer.sqlite"}}
        }}),
    );
    let direct = db.connection(Some("split::direct")).unwrap();
    assert_eq!(direct.get_name(), "split::direct");
    direct.enable_query_log();
    direct.unprepared("PRAGMA user_version = 21").await.unwrap();
    assert_eq!(
        direct.scalar("PRAGMA user_version", &[]).await.unwrap(),
        21.into()
    );
    assert!(
        direct
            .get_query_log()
            .iter()
            .all(|entry| entry.read_write_type == QueryRole::Direct)
    );
    let regular = db.connection(None).unwrap();
    assert_eq!(
        regular.scalar("PRAGMA user_version", &[]).await.unwrap(),
        0.into()
    );
    assert_eq!(
        regular
            .select_from_write_connection("PRAGMA user_version", &[])
            .await
            .unwrap()[0]
            .get_at(0),
        Some(&21.into())
    );
    let reconnected = db.reconnect(Some("split::direct")).await.unwrap();
    assert_eq!(reconnected.get_name(), "split::direct");
    assert_eq!(
        reconnected
            .scalar("PRAGMA user_version", &[])
            .await
            .unwrap(),
        21.into()
    );
}

#[tokio::test]
async fn postgres_direct_endpoint_and_migration_role_resolve_without_connecting() {
    use openrust::database::migrations::{MigrationRegistry, Migrator};

    let root = Root::new();
    let manager = Arc::new(manager(
        &root,
        json!({"default":"split","connections":{
            "split":{
                "url":"postgresql://base_user@localhost/base_db", "prefix":"app_",
                "read":{"database":"read_db"},
                "write":{"database":"write_db"},
                "direct":{"url":"postgresql://direct_user@localhost/direct_db"}
            },
            "fallback":{"driver":"pgsql","database":"fallback_db","direct":{}},
            "empty_url":{"driver":"pgsql","database":"base_db",
                         "write":{"database":"only_writer"},"direct":""},
            "invalid":{"driver":"pgsql","direct":{"url":"mysql://localhost/wrong_driver"}}
        }}),
    ));
    let base = manager.connection(None).unwrap();
    assert!(base.has_direct_connection());
    assert_eq!(base.get_database_name(), "write_db");
    let direct = manager.connection(Some("split::direct")).unwrap();
    assert!(direct.has_direct_connection());
    assert_eq!(direct.get_name(), "split::direct");
    assert_eq!(direct.get_database_name(), "direct_db");
    assert_eq!(direct.get_table_prefix(), "app_");

    let migrator = Migrator::new(
        manager.clone(),
        Arc::new(MigrationRegistry(&[])),
        "migrations".into(),
        root.0.clone(),
    );
    for (name, database) in [
        (None, "direct_db"),
        (Some("split"), "direct_db"),
        (Some("split::direct"), "direct_db"),
        (Some("split::write"), "write_db"),
        (Some("split::read"), "read_db"),
        (Some("fallback"), "fallback_db"),
        (Some("fallback::direct"), "fallback_db"),
        (Some("empty_url::direct"), "only_writer"),
    ] {
        assert_eq!(
            migrator
                .resolve_connection(name)
                .unwrap()
                .get_database_name(),
            database
        );
    }
    assert!(
        !manager
            .connection(Some("fallback"))
            .unwrap()
            .has_direct_connection()
    );
    assert!(matches!(
        migrator.resolve_connection(Some("invalid")),
        Err(DatabaseError::InvalidConfiguration("direct driver"))
    ));
    assert_eq!(manager.get_default_connection().unwrap(), "split");
}

#[tokio::test]
async fn mysql_read_write_routing_recovers_after_a_server_disconnect() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"split","connections":{
            "split":{"url":url,"read":{"host":["127.0.0.1","127.0.0.2"]},"sticky":true,
                     "direct":{"url":"postgresql://localhost/unused"},
                     "max_connections":1,"acquire_timeout":2},
            "control":{"url":url,"max_connections":1,"acquire_timeout":2}
        }}),
    );
    let direct = db.connection(Some("split::direct")).unwrap();
    assert_eq!(direct.get_name(), "split::direct");
    assert!(!direct.has_direct_connection());
    direct
        .statement("SET @direct_connection_probe = 23", &[])
        .await
        .unwrap();
    assert_eq!(
        direct
            .scalar("SELECT CAST(@direct_connection_probe AS SIGNED)", &[])
            .await
            .unwrap(),
        23.into()
    );
    let mut split = db.connection(None).unwrap();
    let writer = split
        .select_from_write_connection("SELECT CONNECTION_ID()", &[])
        .await
        .unwrap();
    let writer_id = writer[0].get_at(0).unwrap().clone();
    let reader_id = split.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    assert_ne!(writer_id, reader_id);
    let mut transaction = split.begin_transaction().await.unwrap();
    assert_eq!(
        transaction
            .scalar("SELECT CONNECTION_ID()", &[])
            .await
            .unwrap(),
        writer_id
    );
    transaction.roll_back(None).await.unwrap();
    let role_probe = "SELECT CONNECTION_ID()";
    for (read, expected) in [(true, &reader_id), (false, &writer_id)] {
        let connection: &mut dyn ConnectionInterface = &mut split;
        assert_eq!(
            &connection
                .scalar(role_probe, (&[]).into(), read)
                .await
                .unwrap(),
            expected
        );
        let rows: Vec<_> = connection
            .cursor(role_probe, (&[]).into(), read)
            .try_collect()
            .await
            .unwrap();
        assert_eq!(rows[0].get_at(0), Some(expected));
    }
    let mut transaction = split.begin_transaction().await.unwrap();
    let connection: &mut dyn ConnectionInterface = &mut transaction;
    assert_eq!(connection.get_database_name(), split.get_database_name());
    assert_eq!(
        connection
            .scalar(role_probe, (&[]).into(), true)
            .await
            .unwrap(),
        writer_id
    );
    transaction.roll_back(None).await.unwrap();

    split
        .statement("CREATE TABLE IF NOT EXISTS rust_split_probe (id INT)", &[])
        .await
        .unwrap();
    let mut transaction = split.begin_transaction().await.unwrap();
    let connection: &mut dyn ConnectionInterface = &mut transaction;
    assert!(
        connection
            .get_schema_builder()
            .has_table("rust_split_probe")
            .await
            .unwrap()
    );
    assert!(
        connection
            .insert(
                "INSERT INTO rust_split_probe (id) VALUES (:id)",
                Bindings::Named(&[("id", 31.into())]),
            )
            .await
            .unwrap()
    );
    let expression = connection.raw("q.id + 1 as incremented");
    let row = connection
        .table("rust_split_probe", Some("q"))
        .select([expression])
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("incremented"), Some(&32.into()));
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        split
            .table("rust_split_probe")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        split.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(),
        writer_id
    );
    split.forget_record_modification_state();
    assert_eq!(
        split
            .update("UPDATE rust_split_probe SET id = 1 WHERE 1 = 0", &[])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        split.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(),
        reader_id
    );
    split.use_write_connection_when_reading(true);
    assert_eq!(
        split.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(),
        writer_id
    );
    split.use_write_connection_when_reading(false);

    let reader_number = match reader_id {
        Value::Unsigned(value) => value,
        Value::Integer(value) => u64::try_from(value).unwrap(),
        _ => panic!("expected numeric MySQL connection id"),
    };
    let control = db.connection(Some("control")).unwrap();
    control
        .unprepared(&format!("KILL CONNECTION {reader_number}"))
        .await
        .unwrap();
    let recovered = split.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    assert_ne!(recovered, reader_id);
    assert_ne!(recovered, writer_id);

    assert_ne!(
        db.connection(Some("split::read"))
            .unwrap()
            .scalar("SELECT CONNECTION_ID()", &[])
            .await
            .unwrap(),
        db.connection(Some("split::write"))
            .unwrap()
            .scalar("SELECT CONNECTION_ID()", &[])
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn postgres_recovers_after_a_server_disconnect_without_replaying_a_transaction() {
    let Ok(url) = std::env::var("TEST_POSTGRES_RECONNECT_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_RECONNECT").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"writer","connections":{
            "writer":{"url":url,"max_connections":1,"acquire_timeout":3},
            "control":{"url":url,"max_connections":1,"acquire_timeout":3}
        }}),
    );
    let writer = db.default_connection().unwrap();
    let control = db.connection(Some("control")).unwrap();
    assert!(writer.uses_native_driver());
    let backend_query = "SELECT pg_backend_pid()";
    let terminate = "SELECT pg_terminate_backend($1::integer, 3000)";
    let original = writer.scalar(backend_query, &[]).await.unwrap();
    assert_eq!(
        control
            .scalar(terminate, std::slice::from_ref(&original))
            .await
            .unwrap(),
        true.into()
    );
    let replacement = writer.scalar(backend_query, &[]).await.unwrap();
    assert_ne!(replacement, original);

    writer
        .statement(
            "CREATE TABLE reconnect_transaction_probe (id INTEGER PRIMARY KEY)",
            &[],
        )
        .await
        .unwrap();
    let mut transaction = writer.begin_transaction().await.unwrap();
    transaction
        .statement("INSERT INTO reconnect_transaction_probe VALUES (1)", &[])
        .await
        .unwrap();
    let active = transaction.scalar(backend_query, &[]).await.unwrap();
    assert_eq!(
        control
            .scalar(terminate, std::slice::from_ref(&active))
            .await
            .unwrap(),
        true.into()
    );
    assert!(transaction.scalar(backend_query, &[]).await.is_err());
    drop(transaction);

    assert_ne!(writer.scalar(backend_query, &[]).await.unwrap(), active);
    assert_eq!(
        writer
            .table("reconnect_transaction_probe")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn mysql_retries_a_nested_deadlock_from_the_outer_transaction() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"writer","connections":{
            "writer":{"url":url,"max_connections":1,"acquire_timeout":5},
            "locker":{"url":url,"max_connections":1,"acquire_timeout":5}
        }}),
    );
    let writer = db.connection(None).unwrap();
    writer.unprepared("DROP TABLE IF EXISTS rust_deadlock; CREATE TABLE rust_deadlock (id INT PRIMARY KEY, n INT); INSERT INTO rust_deadlock VALUES (1,0),(2,0),(3,0),(4,0),(5,0),(6,0),(7,0),(8,0)").await.unwrap();
    let mut locker = db
        .connection(Some("locker"))
        .unwrap()
        .begin_transaction()
        .await
        .unwrap();
    locker
        .update("UPDATE rust_deadlock SET n = 100 WHERE id >= 2", &[])
        .await
        .unwrap();
    let locked = Arc::new(Notify::new());
    let attempts = Arc::new(AtomicUsize::new(0));
    let rollbacks = Arc::new(AtomicUsize::new(0));
    let competing = async {
        locked.notified().await;
        locker
            .update("UPDATE rust_deadlock SET n = 100 WHERE id = 1", &[])
            .await
            .unwrap();
        locker.roll_back(None).await.unwrap();
    };
    let run = writer.transaction_boxed(
        |tx| {
            let locked = locked.clone();
            let attempts = attempts.clone();
            let rollbacks = rollbacks.clone();
            Box::pin(async move {
                tx.after_roll_back(move || {
                    Box::pin(async move {
                        rollbacks.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                })?;
                let first = attempts.fetch_add(1, Ordering::SeqCst) == 0;
                tx.update("UPDATE rust_deadlock SET n = n + 1 WHERE id = 1", &[])
                    .await?;
                if first {
                    locked.notify_one();
                }
                let nested = tx
                    .transaction(|savepoint| {
                        Box::pin(async {
                            savepoint
                                .update("UPDATE rust_deadlock SET n = n + 1 WHERE id = 2", &[])
                                .await
                        })
                    })
                    .await;
                if first {
                    let code = nested
                        .as_ref()
                        .unwrap_err()
                        .as_server_error()
                        .unwrap()
                        .mysql_errno;
                    assert_eq!(
                        code,
                        Some(1213),
                        "the first nested write must hit a database deadlock"
                    );
                }
                nested
            })
        },
        2,
    );
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(run, competing)
    })
    .await
    .unwrap();
    assert_eq!(result.unwrap(), 1);
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert_eq!(rollbacks.load(Ordering::SeqCst), 1);
    assert_eq!(
        writer
            .scalar("SELECT SUM(n) FROM rust_deadlock WHERE id IN (1, 2)", &[])
            .await
            .unwrap(),
        "2".into()
    );
}

#[tokio::test]
async fn mariadb_snapshot_conflict_retries_only_the_outer_transaction() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let Ok(url) = std::env::var("TEST_MARIADB_SNAPSHOT_URL") else {
        assert!(std::env::var_os("REQUIRE_MARIADB_SNAPSHOT").is_none());
        return;
    };
    let root = Root::new();
    {
        let databases = manager(
            &root,
            json!({"default":"writer","connections":{
                "writer":{"url":url,"max_connections":1},
                "competitor":{"url":url,"max_connections":1}
            }}),
        );
        let writer = databases.connection(None).unwrap();
        let competitor = databases.connection(Some("competitor")).unwrap();
        assert_eq!(writer.get_driver_name(), "mariadb");
        assert_eq!(
            writer
                .query("select @@innodb_snapshot_isolation")
                .scalar::<i64>()
                .await
                .unwrap(),
            Some(1)
        );
        writer
            .unprepared("create table snapshot_retry_probe (id bigint primary key)")
            .await
            .unwrap();
        for (id, attempts) in [(10_i64, 1), (20, 2)] {
            let runs = Arc::new(AtomicUsize::new(0));
            let rollbacks = Arc::new(AtomicUsize::new(0));
            let result = writer.transaction_boxed(
                |tx| {
                    let competitor = competitor.clone();
                    let rollbacks = rollbacks.clone();
                    let count = runs.clone();
                    Box::pin(async move {
                        tx.after_roll_back(move || Box::pin(async move {
                            rollbacks.fetch_add(1, Ordering::SeqCst);
                            Ok(())
                        }))?;
                        let first = count.fetch_add(1, Ordering::SeqCst) == 0;
                        let initial = tx.query("select id from snapshot_retry_probe where id = ?")
                            .bind(id).scalar::<i64>().await?;
                        assert_eq!(initial, (!first).then_some(id));
                        tx.query("insert into snapshot_retry_probe values (?)")
                            .bind(id + 1).insert().await?;
                        if first {
                            competitor.query("insert into snapshot_retry_probe values (?)")
                                .bind(id).insert().await?;
                        }
                        let result = tx.transaction(|nested| Box::pin(async move {
                            nested.query("select id from snapshot_retry_probe where id = ? lock in share mode")
                                .bind(id).scalar::<i64>().await
                        })).await;
                        if first {
                            let code = result.as_ref().unwrap_err().as_server_error().unwrap().mysql_errno;
                            assert_eq!(code, Some(1020), "{result:?}");
                            let interrupted = tx.query("select 1").scalar::<i64>().await.unwrap_err();
                            assert!(matches!(
                                interrupted.original(),
                                DatabaseError::TransactionInterrupted | DatabaseError::TransactionClosed
                            ), "{interrupted:?}");
                        }
                        result
                    })
                },
                attempts,
            ).await;
            if attempts == 1 {
                assert!(result.is_err());
            } else {
                assert_eq!(result.unwrap(), Some(id));
            }
            assert_eq!(runs.load(Ordering::SeqCst), attempts as usize);
            assert_eq!(rollbacks.load(Ordering::SeqCst), 1);
            assert_eq!(
                writer
                    .query("select id from snapshot_retry_probe where id = ?")
                    .bind(id + 1)
                    .scalar::<i64>()
                    .await
                    .unwrap(),
                (attempts == 2).then_some(id + 1)
            );
        }
        writer
            .unprepared("drop table snapshot_retry_probe")
            .await
            .unwrap();
    }
}

async fn verify_named_bindings(db: &Connection) {
    db.statement("DROP TABLE IF EXISTS named_binding_items", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE named_binding_items (id INTEGER PRIMARY KEY, note VARCHAR(80))",
        &[],
    )
    .await
    .unwrap();

    let note = Value::from("héllo :literal ? ' ;");
    db.insert(
        "INSERT INTO named_binding_items VALUES (:id, :note)",
        Bindings::Named(&[("note", note.clone()), (":id", 7.into())]),
    )
    .await
    .unwrap();
    let integer_key = [("id", 7.into())];
    let key = Bindings::Named(&integer_key);
    let row = db.select_from_write_connection(
        "SELECT ':literal ? café' AS literal, note AS `:alias` /* :comment ? */ FROM named_binding_items WHERE id = :id -- :trailing ?",
        key,
    ).await.unwrap();
    assert_eq!(row[0].get("literal"), Some(&":literal ? café".into()));
    assert_eq!(row[0].get(":alias"), Some(&note));

    let mut tx = db.begin_transaction().await.unwrap();
    assert_eq!(
        tx.update(
            "UPDATE named_binding_items SET note = :note WHERE id = :id",
            Bindings::Named(&[("id", 7.into()), ("note", "changed".into())]),
        )
        .await
        .unwrap(),
        1
    );
    let mut cursor = tx.cursor("SELECT note FROM named_binding_items WHERE id = :id", key);
    assert_eq!(
        cursor.try_next().await.unwrap().unwrap().get_at(0),
        Some(&"changed".into())
    );
    assert!(cursor.try_next().await.unwrap().is_none());
    drop(cursor);
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        db.scalar("SELECT note FROM named_binding_items WHERE id = :id", key)
            .await
            .unwrap(),
        note,
    );
    let mut cursor = db.cursor("SELECT note FROM named_binding_items WHERE id = :id", key);
    assert_eq!(
        cursor.try_next().await.unwrap().unwrap().get_at(0),
        Some(&note)
    );
    assert!(cursor.try_next().await.unwrap().is_none());
    assert_eq!(
        db.delete("DELETE FROM named_binding_items WHERE id = :id", key)
            .await
            .unwrap(),
        1
    );

    for (sql, params, reason) in [
        ("SELECT :missing", key, "missing binding key"),
        ("SELECT 1", key, "unused binding key"),
        (
            "SELECT :id, ?",
            key,
            "cannot mix named and positional placeholders",
        ),
        (
            "SELECT :id",
            Bindings::Named(&[("id", 1.into()), (":id", 2.into())]),
            "duplicate binding key",
        ),
    ] {
        assert!(matches!(
            db.select(sql, params).await,
            Err(DatabaseError::InvalidNamedBindings(failure)) if failure == reason
        ));
    }
    db.statement("DROP TABLE named_binding_items", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_supports_named_bindings_and_reused_parameters() {
    let root = Root::new();
    let config = json!({"default":"sqlite", "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}}});
    let db = manager(&root, config).connection(None).unwrap();
    verify_named_bindings(&db).await;
    let rows = db
        .select(
            r#"SELECT :value AS ":name", :value AS [:brackets], 'it''s :text ?' AS text"#,
            Bindings::Named(&[("value", 12.into())]),
        )
        .await
        .unwrap();
    assert_eq!(rows[0].get(":name"), Some(&12.into()));
    assert_eq!(rows[0].get(":brackets"), Some(&12.into()));
    assert_eq!(rows[0].get("text"), Some(&"it's :text ?".into()));
}

#[tokio::test]
async fn mysql_supports_named_bindings_in_prepared_procedures() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(
            std::env::var_os("REQUIRE_MYSQL").is_none(),
            "MySQL acceptance requires an isolated database"
        );
        return;
    };
    let root = Root::new();
    let config = json!({"default":"mysql", "connections":{"mysql":{"url":url}}});
    let db = manager(&root, config).connection(None).unwrap();
    verify_named_bindings(&db).await;
    let param = [("value", 12.into())];
    let value = Bindings::Named(&param);
    let rows = db
        .select(
            r"SELECT 'it\'s :text ?' AS txt, :value AS bound # :comment ?",
            value,
        )
        .await
        .unwrap();
    assert_eq!(rows[0].get("txt"), Some(&"it's :text ?".into()));
    assert_eq!(rows[0].get("bound"), Some(&12.into()));
    assert!(matches!(
        db.select("SELECT :value, :value", value).await,
        Err(DatabaseError::InvalidNamedBindings(
            "repeated placeholder on MySQL"
        ))
    ));
    db.unprepared("DROP PROCEDURE IF EXISTS named_rowsets")
        .await
        .unwrap();
    db.unprepared(
        "CREATE PROCEDURE named_rowsets(IN n INT) BEGIN SELECT n AS value; SELECT n + 1 AS value; END",
    ).await.unwrap();
    let results = db
        .select_result_sets("CALL named_rowsets(:value)", value, true)
        .await
        .unwrap();
    assert_eq!(results.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 0]);
    assert_eq!(results[0][0].get("value"), Some(&12.into()));
    assert_eq!(results[1][0].get("value"), Some(&13.into()));
    db.unprepared("DROP PROCEDURE named_rowsets").await.unwrap();
}

#[tokio::test]
#[ignore = "需要隔离 MySQL 的 TLS 证书夹具，使用独立验收目标 database_tls 的 mysql 用例"]
async fn mysql_tls_distinguishes_ca_and_server_identity() {
    let url = std::env::var("TEST_MYSQL_TLS_URL")
        .expect("请用独立验收目标 database_tls 的 mysql 用例提供隔离 MySQL 连接");
    // 夹具的证书仅将 127.0.0.1 列为有效身份。
    let root = Root::new();
    let connect = |url: &str| {
        manager(
            &root,
            json!({"default":"mysql","connections":{"mysql":{"url":url}}}),
        )
        .connection(None)
        .unwrap()
    };
    let mut mismatch = url::Url::parse(&url).unwrap();
    mismatch.set_host(Some("localhost")).unwrap();
    let matching_identity = connect(&url);
    assert!(matching_identity.uses_native_driver());
    assert_eq!(
        matching_identity.scalar("SELECT 1", &[]).await.unwrap(),
        1.into()
    );
    assert!(matches!(
        connect(mismatch.as_str()).scalar("SELECT 1", &[]).await,
        Err(DatabaseError::Mysql { .. })
    ));

    mismatch
        .query_pairs_mut()
        .append_pair("ssl-mode", "verify_ca");
    let ca_only = connect(mismatch.as_str());
    assert!(ca_only.uses_native_driver());
    assert_eq!(ca_only.scalar("SELECT 1", &[]).await.unwrap(), 1.into());

    let wrong_ca = std::env::var("TEST_MYSQL_TLS_WRONG_CA")
        .expect("the MySQL TLS fixture must supply an unrelated CA");
    mismatch.query_pairs_mut().append_pair("ssl-ca", &wrong_ca);
    assert!(matches!(
        connect(mismatch.as_str()).scalar("SELECT 1", &[]).await,
        Err(DatabaseError::Mysql { .. })
    ));
}

#[derive(Default)]
struct TransactionRecorder {
    query_calls: AtomicUsize,
    calls: Mutex<Vec<(&'static str, u32)>>,
    fail: Mutex<Option<&'static str>>,
}

impl TransactionRecorder {
    fn take(&self) -> Vec<(&'static str, u32)> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Listener for TransactionRecorder {
    fn handle<'a>(
        &'a self,
        event: &'a dyn EventPayload,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if event.downcast_ref::<QueryExecuted>().is_some() {
                self.query_calls.fetch_add(1, Ordering::SeqCst);
                return Ok(None);
            }
            macro_rules! payload {
                ($kind:ty) => {
                    event
                        .downcast_ref::<$kind>()
                        .map(|event| (<$kind>::NAME, &event.connection, event.level))
                };
            }
            let (name, connection, level) = payload!(TransactionBeginning)
                .or_else(|| payload!(TransactionCommitting))
                .or_else(|| payload!(TransactionCommitted))
                .or_else(|| payload!(TransactionRolledBack))
                .ok_or(EventError::InvalidPayload)?;
            assert_eq!(
                context.transaction().map(|tx| tx.transaction_level()),
                (level > 0).then_some(level)
            );
            let scoped = Db::connection(None).map_err(EventError::Transaction)?;
            assert_eq!(connection.get_name(), scoped.get_name());
            assert_eq!(connection.get_database_name(), scoped.get_database_name());
            self.calls.lock().unwrap().push((name, level));
            if *self.fail.lock().unwrap() == Some(name) {
                return Err(EventError::Listener {
                    source: std::io::Error::other("transaction event probe").into(),
                });
            }
            Ok(None)
        })
    }
}

fn transaction_recorder(app: &Application) -> Arc<TransactionRecorder> {
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    let recorder = Arc::new(TransactionRecorder::default());
    dispatcher
        .listen(
            r"OpenRust\Database\Events\Transaction*",
            recorder.clone(),
            Delivery::Sync,
        )
        .unwrap();
    dispatcher
        .listen(QueryExecuted::NAME, recorder.clone(), Delivery::Sync)
        .unwrap();
    recorder
}

async fn record_transactions(
    builder: ApplicationBuilder,
) -> (Application, Connection, Arc<TransactionRecorder>) {
    let mut app = builder.create();
    app.boot().await.unwrap();
    let recorder = transaction_recorder(&app);
    let connection = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    (app, connection, recorder)
}

async fn verify_transaction_lifecycle(db: &Connection, recorder: &Arc<TransactionRecorder>) {
    use openrust::database::events::{
        TransactionBeginning as Began, TransactionCommitted as Committed,
        TransactionCommitting as Committing, TransactionRolledBack as RolledBack,
    };
    db.statement("DROP TABLE IF EXISTS transaction_event_records", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE transaction_event_records (id INTEGER PRIMARY KEY)",
        &[],
    )
    .await
    .unwrap();

    let mut tx = db.begin_transaction().await.unwrap();
    tx.begin_transaction().await.unwrap();
    tx.insert("INSERT INTO transaction_event_records VALUES (1)", &[])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    tx.begin_transaction().await.unwrap();
    tx.begin_transaction().await.unwrap();
    tx.insert("INSERT INTO transaction_event_records VALUES (2)", &[])
        .await
        .unwrap();
    tx.roll_back(Some(1)).await.unwrap();
    tx.roll_back(Some(1)).await.unwrap();
    let callbacks = recorder.clone();
    tx.after_commit_boxed(move || {
        Box::pin(async move {
            callbacks.calls.lock().unwrap().push(("afterCommit", 0));
            Ok(())
        })
    })
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        recorder.take(),
        [
            (Began::NAME, 1),
            (Began::NAME, 2),
            (Committed::NAME, 1),
            (Began::NAME, 2),
            (Began::NAME, 3),
            (RolledBack::NAME, 1),
            (Committing::NAME, 1),
            ("afterCommit", 0),
            (Committed::NAME, 0),
        ]
    );
    assert_eq!(
        db.scalar("SELECT count(*) FROM transaction_event_records", &[])
            .await
            .unwrap(),
        1.into()
    );

    *recorder.fail.lock().unwrap() = Some(Committing::NAME);
    let result = db
        .transaction_boxed(
            |tx| {
                Box::pin(async move {
                    tx.insert("INSERT INTO transaction_event_records VALUES (3)", &[])
                        .await
                })
            },
            2,
        )
        .await;
    assert!(matches!(result, Err(DatabaseError::ConnectionEvent(_))));
    assert_eq!(
        recorder.take(),
        [
            (Began::NAME, 1),
            (Committing::NAME, 1),
            (RolledBack::NAME, 0)
        ]
    );
    assert_eq!(
        db.scalar("SELECT count(*) FROM transaction_event_records", &[])
            .await
            .unwrap(),
        1.into()
    );

    *recorder.fail.lock().unwrap() = Some(Committed::NAME);
    let result = db
        .transaction_boxed(
            |tx| {
                Box::pin(async move {
                    tx.insert("INSERT INTO transaction_event_records VALUES (4)", &[])
                        .await
                })
            },
            2,
        )
        .await;
    assert!(matches!(result, Err(DatabaseError::AfterCommit { .. })));
    assert_eq!(
        recorder.take(),
        [
            (Began::NAME, 1),
            (Committing::NAME, 1),
            (Committed::NAME, 0)
        ]
    );
    assert_eq!(
        db.scalar("SELECT count(*) FROM transaction_event_records", &[])
            .await
            .unwrap(),
        2.into()
    );

    db.statement("DROP TABLE transaction_event_records", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_transaction_events_are_ordered_and_application_local() {
    fn sqlite_config(
        _: &Path,
        _: &Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
        Ok(BTreeMap::new())
    }
    let root = Root::new();
    let other_root = Root::new();
    let (_app, connection, events) =
        record_transactions(Application::configure_at(root.0.clone()).with_config(sqlite_config))
            .await;
    let (_other_app, other, other_events) = record_transactions(
        Application::configure_at(other_root.0.clone()).with_config(sqlite_config),
    )
    .await;
    verify_transaction_lifecycle(&connection, &events).await;
    assert!(other_events.take().is_empty());
    other
        .begin_transaction()
        .await
        .unwrap()
        .roll_back(None)
        .await
        .unwrap();
    assert_eq!(
        other_events.take(),
        [
            (TransactionBeginning::NAME, 1),
            (TransactionRolledBack::NAME, 0)
        ]
    );
    assert!(events.take().is_empty());
}

#[tokio::test]
async fn mysql_transactions_deliver_events_after_confirmed_driver_operations() {
    fn mysql_config(
        _: &Path,
        _: &Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
        let url = std::env::var("TEST_MYSQL_URL").unwrap();
        Ok([(
            "database".into(),
            json!({"default":"mysql","connections":{"mysql":{"url":url}}}),
        )]
        .into())
    }
    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    let root = Root::new();
    let (_app, connection, events) =
        record_transactions(Application::configure_at(root.0.clone()).with_config(mysql_config))
            .await;
    verify_transaction_lifecycle(&connection, &events).await;
}

struct EstablishmentListener {
    calls: AtomicUsize,
    initialize: bool,
    fail: bool,
}

impl Listener for EstablishmentListener {
    fn handle<'a>(
        &'a self,
        event: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = event
                .downcast_ref::<ConnectionEstablished>()
                .ok_or(EventError::InvalidPayload)?;
            self.calls.fetch_add(1, Ordering::SeqCst);
            let resolved = Db::connection(None).map_err(EventError::Transaction)?;
            assert_eq!(
                event.connection.get_database_name(),
                resolved.get_database_name()
            );
            assert_eq!(
                resolved
                    .scalar("SELECT 1", &[])
                    .await
                    .map_err(EventError::Transaction)?,
                1.into()
            );
            if self.initialize {
                event
                    .connection
                    .statement(
                        "CREATE TABLE establishment_probe (id INTEGER NOT NULL)",
                        &[],
                    )
                    .await
                    .map_err(EventError::Transaction)?;
                event
                    .connection
                    .insert("INSERT INTO establishment_probe VALUES (?)", &[9.into()])
                    .await
                    .map_err(EventError::Transaction)?;
            }
            if self.fail {
                return Err(EventError::Listener {
                    source: std::io::Error::other("establishment listener probe").into(),
                });
            }
            Ok(None)
        })
    }
}

fn establishment_listener(
    app: &Application,
    initialize: bool,
    fail: bool,
) -> Arc<EstablishmentListener> {
    let listener = Arc::new(EstablishmentListener {
        calls: AtomicUsize::new(0),
        initialize,
        fail,
    });
    app.container()
        .make::<Dispatcher>()
        .unwrap()
        .listen(
            ConnectionEstablished::NAME,
            listener.clone(),
            Delivery::Sync,
        )
        .unwrap();
    listener
}

async fn verify_establishment(root: &Root, builder: ApplicationBuilder) {
    let mut app = builder.create();
    app.boot().await.unwrap();
    let first_listener = establishment_listener(&app, true, false);
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let first = manager.connection(None).unwrap();
    let second = manager.connection(None).unwrap();
    assert_eq!(first_listener.calls.load(Ordering::SeqCst), 0);
    let (a, b) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(
            first.scalar("SELECT id FROM establishment_probe", &[]),
            second.scalar("SELECT id FROM establishment_probe", &[]),
        )
    })
    .await
    .expect("an asynchronous listener may query its own connection");
    assert_eq!(a.unwrap(), 9.into());
    assert_eq!(b.unwrap(), 9.into());
    first.establish().await.unwrap();
    assert_eq!(first_listener.calls.load(Ordering::SeqCst), 1);
    first
        .statement("DROP TABLE establishment_probe", &[])
        .await
        .unwrap();

    let mut second_app = Application::configure_at(root.0.clone()).create();
    second_app.boot().await.unwrap();
    let second_listener = establishment_listener(&second_app, false, true);
    let manager = second_app.container().make::<DatabaseManager>().unwrap();
    let connection = manager.connection(None).unwrap();
    assert!(matches!(
        connection.establish().await,
        Err(DatabaseError::ConnectionEvent(_))
    ));
    assert_eq!(connection.scalar("SELECT 1", &[]).await.unwrap(), 1.into());
    assert_eq!(second_listener.calls.load(Ordering::SeqCst), 1);
    assert_eq!(first_listener.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn sqlite_connection_established_runs_once_before_concurrent_queries() {
    let root = Root::new();
    let second = Root::new();
    verify_establishment(&second, Application::configure_at(root.0.clone())).await;
}

#[tokio::test]
async fn mysql_connection_established_can_initialize_its_own_connection() {
    fn config(
        _: &Path,
        _: &Environment,
    ) -> Result<BTreeMap<String, serde_json::Value>, ConfigError> {
        let url = std::env::var("TEST_MYSQL_URL").unwrap();
        Ok([(
            "database".into(),
            json!({"default":"mysql","connections":{"mysql":{"url":url}}}),
        )]
        .into())
    }
    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    let root = Root::new();
    let second = Root::new();
    verify_establishment(
        &second,
        Application::configure_at(root.0.clone()).with_config(config),
    )
    .await;
}

#[tokio::test]
async fn canceled_establishment_allows_the_next_operation_to_dispatch() {
    #[derive(Default)]
    struct PauseFirst(AtomicUsize);
    impl Listener for PauseFirst {
        fn handle<'a>(
            &'a self,
            _: &'a dyn EventPayload,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    std::future::pending::<()>().await;
                }
                Ok(None)
            })
        }
    }

    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone()).create();
    app.boot().await.unwrap();
    let listener = Arc::new(PauseFirst::default());
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    dispatcher
        .listen(
            ConnectionEstablished::NAME,
            listener.clone(),
            Delivery::Sync,
        )
        .unwrap();
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let connection = manager.connection(None).unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(30), connection.establish())
            .await
            .is_err()
    );
    assert_eq!(listener.0.load(Ordering::SeqCst), 1);
    assert_eq!(connection.scalar("SELECT 1", &[]).await.unwrap(), 1.into());
    assert_eq!(listener.0.load(Ordering::SeqCst), 2);
}

async fn verify_query_preview(connection: Connection) {
    connection
        .unprepared("CREATE TABLE query_preview_probe (n BIGINT)")
        .await
        .unwrap();
    connection.forget_record_modification_state();
    connection.enable_query_log();
    connection.scalar("SELECT 1", &[]).await.unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    connection.before_executing_with_transaction(move |sql, _, _, _| {
        let seen = seen.clone();
        Box::pin(async move {
            if sql.starts_with("INSERT INTO query_preview_probe") {
                seen.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        })
    });

    let (preview, real) = tokio::join!(
        connection.pretend(|db| Box::pin(async move {
            assert!(db.clone().pretending());
            tokio::task::yield_now().await;
            assert!(
                db.statement("INSERT INTO query_preview_probe VALUES (?)", &[8.into()])
                    .await?
            );
            assert!(!db.has_modified_records());
            assert_eq!(
                db.affecting_statement("DELETE FROM query_preview_probe", &[])
                    .await?,
                0
            );
            assert_eq!(db.scalar("SELECT ? AS n", &[16.into()]).await?, Value::Null);
            assert!(
                db.cursor("SELECT 26", &[])
                    .try_collect::<Vec<_>>()
                    .await?
                    .is_empty()
            );
            assert!(matches!(
                db.begin_transaction().await,
                Err(DatabaseError::UnsupportedOperation(_))
            ));
            let nested = db
                .pretend(|db| {
                    Box::pin(async move {
                        db.unprepared("INSERT INTO query_preview_probe VALUES (100)")
                            .await?;
                        Ok(())
                    })
                })
                .await?;
            assert_eq!(nested.len(), 1);
            assert!(db.pretending());
            assert_eq!(
                db.without_pretending(async {
                    assert!(!db.pretending());
                    db.scalar("SELECT 12", &[]).await
                })
                .await?,
                12.into()
            );
            assert!(db.pretending());
            Ok(())
        })),
        async {
            assert!(!connection.pretending());
            connection.scalar("SELECT 7", &[]).await
        }
    );
    assert_eq!(real.unwrap(), 7.into());
    let preview = preview.unwrap();
    assert_eq!(
        preview
            .iter()
            .map(|entry| entry.query.as_str())
            .collect::<Vec<_>>(),
        [
            "INSERT INTO query_preview_probe VALUES (8)",
            "DELETE FROM query_preview_probe",
            "SELECT 16 AS n",
            "SELECT 26",
            "SELECT 12",
        ]
    );
    assert!(
        matches!(&preview[0].bindings, QueryBindings::Positional(values) if values == &[8.into()])
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(!connection.pretending());
    assert_eq!(
        connection
            .get_query_log()
            .iter()
            .map(|entry| entry.query.as_str())
            .collect::<Vec<_>>(),
        ["SELECT 1", "SELECT 7", "SELECT 12"]
    );
    assert_eq!(
        connection
            .scalar("SELECT COUNT(*) FROM query_preview_probe", &[])
            .await
            .unwrap(),
        0.into()
    );

    assert!(matches!(
        connection
            .pretend(|_| Box::pin(async {
                Err(DatabaseError::InvalidConfiguration("preview interrupted"))
            }))
            .await,
        Err(DatabaseError::InvalidConfiguration("preview interrupted"))
    ));
    let mut preview = std::pin::pin!(connection.pretend(|_| Box::pin(std::future::pending())));
    assert!(futures_util::poll!(&mut preview).is_pending());
    assert!(!connection.pretending());

    let mut transaction = connection.begin_transaction().await.unwrap();
    let held = connection
        .pretend(move |_| {
            Box::pin(async move {
                transaction
                    .statement("INSERT INTO query_preview_probe VALUES (99)", &[])
                    .await?;
                assert!(
                    transaction
                        .cursor("SELECT 2", &[])
                        .try_collect::<Vec<_>>()
                        .await?
                        .is_empty()
                );
                assert!(matches!(
                    transaction.commit().await,
                    Err(DatabaseError::UnsupportedOperation(_))
                ));
                Ok(())
            })
        })
        .await
        .unwrap();
    assert_eq!(held.len(), 2);
    connection
        .unprepared("DROP TABLE query_preview_probe")
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_query_preview_scopes_capture_to_the_current_future() {
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"driver":"sqlite","max_connections":1},
            "missing":{"driver":"sqlite","database":"missing.sqlite"}
        }}),
    );
    verify_query_preview(db.connection(None).unwrap()).await;
    let missing = db.connection(Some("missing")).unwrap();
    let preview = missing
        .pretend(|db| {
            Box::pin(async move {
                assert!(
                    db.select("SELECT * FROM missing_table", &[])
                        .await?
                        .is_empty()
                );
                Ok(())
            })
        })
        .await
        .unwrap();
    assert_eq!(preview.len(), 1);
    assert!(
        missing
            .select("SELECT * FROM missing_table", &[])
            .await
            .is_err()
    );
}

#[tokio::test]
async fn mysql_query_preview_scopes_capture_to_the_current_future() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"url":url,"max_connections":1}
        }}),
    );
    verify_query_preview(db.connection(None).unwrap()).await;
}

async fn verify_before_executing(connection: Connection) {
    connection
        .unprepared("CREATE TABLE query_hook_probe (n BIGINT)")
        .await
        .unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    connection.before_executing_with_transaction(move |sql, bindings, connection, transaction| {
        let recorded = recorded.clone();
        Box::pin(async move {
            assert_eq!(connection.get_name(), "fixture");
            recorded.lock().unwrap().push(format!("first {sql}"));
            if sql == "INSERT INTO query_hook_probe VALUES (99)" {
                return Err(DatabaseError::InvalidConfiguration(
                    "query rejected by hook",
                ));
            }
            if sql == "SELECT :bound AS marker" {
                assert!(matches!(
                    bindings,
                    Bindings::Named([("bound", Value::Integer(23))])
                ));
            }
            if sql == "SELECT 41 AS marker" {
                let transaction = transaction.expect("the query runs inside a transaction");
                assert_eq!(
                    transaction
                        .scalar("SELECT n FROM query_hook_probe", &[])
                        .await?,
                    41.into()
                );
            }
            Ok(())
        })
    });
    let recorded = calls.clone();
    connection.before_executing_with_transaction(move |sql, _, _, _| {
        let recorded = recorded.clone();
        Box::pin(async move {
            recorded.lock().unwrap().push(format!("second {sql}"));
            Ok(())
        })
    });
    let clone = connection.clone();
    connection.enable_query_log();
    let sql = "SELECT :bound AS marker";
    let named = [("bound", 23.into())];
    let cursor = clone.cursor(sql, Bindings::Named(&named));
    assert!(calls.lock().unwrap().is_empty());
    assert_eq!(
        cursor.try_collect::<Vec<_>>().await.unwrap()[0].get_at(0),
        Some(&23.into())
    );
    assert_eq!(
        *calls.lock().unwrap(),
        [format!("first {sql}"), format!("second {sql}")]
    );

    let rejected = "INSERT INTO query_hook_probe VALUES (99)";
    assert!(matches!(
        clone.unprepared(rejected).await,
        Err(DatabaseError::InvalidConfiguration(
            "query rejected by hook"
        ))
    ));
    assert_eq!(connection.get_query_log().len(), 1);
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert_eq!(
        clone
            .scalar("SELECT COUNT(*) FROM query_hook_probe", &[])
            .await
            .unwrap(),
        0.into()
    );

    let mut transaction = clone.begin_transaction().await.unwrap();
    assert!(transaction.unprepared(rejected).await.is_err());
    transaction
        .unprepared("INSERT INTO query_hook_probe VALUES (41)")
        .await
        .unwrap();
    let sql = "SELECT 41 AS marker";
    let rows = transaction
        .cursor(sql, &[])
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(rows[0].get_at(0), Some(&41.into()));
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        clone
            .scalar("SELECT COUNT(*) FROM query_hook_probe", &[])
            .await
            .unwrap(),
        0.into()
    );
    assert!(calls.lock().unwrap().windows(4).any(|sequence| sequence
        == [
            "first SELECT 41 AS marker",
            "first SELECT n FROM query_hook_probe",
            "second SELECT n FROM query_hook_probe",
            "second SELECT 41 AS marker",
        ]));
    connection
        .unprepared("DROP TABLE query_hook_probe")
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_runs_before_executing_for_ordinary_and_transaction_queries() {
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"driver":"sqlite","max_connections":1}
        }}),
    );
    verify_before_executing(db.connection(None).unwrap()).await;
}

#[tokio::test]
async fn mysql_runs_before_executing_for_ordinary_and_transaction_queries() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"url":url,"max_connections":1}
        }}),
    );
    verify_before_executing(db.connection(None).unwrap()).await;
}

#[derive(Default)]
struct QueryRecorder {
    records: Mutex<Vec<(String, QueryRole, bool, Duration)>>,
}

impl Listener for QueryRecorder {
    fn handle<'a>(
        &'a self,
        payload: &'a dyn EventPayload,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = payload
                .downcast_ref::<QueryExecuted>()
                .ok_or(EventError::InvalidPayload)?;
            if event.sql == "SELECT :number AS n" {
                let QueryBindings::Named(values) = &event.bindings else {
                    return Err(EventError::InvalidPayload);
                };
                assert_eq!(values, &[("number".to_owned(), 11.into())]);
            }
            if event.sql == "SELECT 23 AS reentrant" {
                assert_eq!(
                    event
                        .connection
                        .scalar("SELECT 42", &[])
                        .await
                        .map_err(EventError::Transaction)?,
                    42.into()
                );
            }
            self.records.lock().unwrap().push((
                event.sql.clone(),
                event.read_write_type,
                context.transaction().is_some(),
                event.time,
            ));
            Ok(None)
        })
    }
}

async fn verify_query_observation(mut app: Application) {
    app.boot().await.unwrap();
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let db = manager.connection(None).unwrap();
    let read_alias = manager.connection(Some("main::read")).unwrap();
    let records = Arc::new(QueryRecorder::default());
    let threshold = Arc::new(QueryRecorder::default());
    db.listen_event(records.clone()).unwrap();
    db.when_querying_for_longer_than(Duration::ZERO, threshold.clone())
        .unwrap();

    let named = Bindings::Named(&[("number", 11.into())]);
    let measured = async {
        assert_eq!(
            db.scalar("SELECT :number AS n", named).await.unwrap(),
            11.into()
        );
        assert_eq!(
            db.scalar("SELECT 23 AS reentrant", &[]).await.unwrap(),
            23.into()
        );
    };
    tokio::time::timeout(Duration::from_secs(5), measured)
        .await
        .unwrap();
    assert_eq!(threshold.records.lock().unwrap().len(), 1);
    let before_error = db.total_query_duration();
    assert!(
        db.scalar("SELECT unknown_column_from_query_probe", &[])
            .await
            .is_err()
    );
    assert_eq!(db.total_query_duration(), before_error);

    let mut tx = db.begin_transaction().await.unwrap();
    assert_eq!(tx.scalar("SELECT 7", &[]).await.unwrap(), 7.into());
    tx.commit().await.unwrap();
    assert_eq!(
        read_alias
            .select_from_write_connection("SELECT 8", &[])
            .await
            .unwrap()[0]
            .get_at(0),
        Some(&8.into())
    );

    let mut cursor = db.cursor("SELECT 9", &[]);
    assert_eq!(
        cursor.try_next().await.unwrap().unwrap().get_at(0),
        Some(&9.into())
    );
    assert_eq!(records.records.lock().unwrap().len(), 6);
    assert!(cursor.try_next().await.unwrap().is_none());
    drop(cursor);

    {
        let seen = records.records.lock().unwrap();
        let actual: Vec<_> = seen
            .iter()
            .map(|(sql, role, transaction, _)| (sql.as_str(), *role, *transaction))
            .collect();
        assert_eq!(
            actual,
            [
                ("SELECT :number AS n", QueryRole::Read, false),
                ("SELECT 42", QueryRole::Read, false),
                ("SELECT 23 AS reentrant", QueryRole::Read, false),
                ("SELECT 7", QueryRole::Write, true),
                ("SELECT 8", QueryRole::Read, false),
                ("SELECT 9", QueryRole::Read, false),
            ]
        );
        let duration: Duration = seen
            .iter()
            .filter(|(sql, _, _, _)| sql != "SELECT 8")
            .map(|(_, _, _, time)| *time)
            .sum();
        assert_eq!(db.total_query_duration(), duration);
    }
    assert_eq!(threshold.records.lock().unwrap().len(), 1);
    db.reset_total_query_duration();
    assert_eq!(db.total_query_duration(), Duration::ZERO);
    db.allow_query_duration_handlers_to_run_again();
    let (a, b) = tokio::join!(db.scalar("SELECT 10", &[]), db.scalar("SELECT 11", &[]));
    assert_eq!(a.unwrap(), 10.into());
    assert_eq!(b.unwrap(), 11.into());
    assert_eq!(threshold.records.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn sqlite_reports_query_bindings_pool_role_and_cumulative_duration() {
    let root = Root::new();
    let app = Application::configure_at(root.0.clone()).with_config(|_, _| {
        Ok([("database".into(), json!({
            "default":"main","connections":{"main":{
                "driver":"sqlite","database":":memory:","read":{"database":":memory:"},"max_connections":1
            }}
        }))].into())
    }).create();
    verify_query_observation(app).await;
}

#[tokio::test]
async fn mysql_reports_query_bindings_pool_role_and_cumulative_duration() {
    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    let root = Root::new();
    let app = Application::configure_at(root.0.clone()).with_config(|_, _| {
        let url = std::env::var("TEST_MYSQL_URL").unwrap();
        Ok([("database".into(), json!({
            "default":"main","connections":{"main":{"url":url,"read":{"url":url},"max_connections":1}}
        }))].into())
    }).create();
    verify_query_observation(app).await;
}

const DIAGNOSTIC_QUERY: &str =
    "SELECT :label AS shown, ':unchanged ?' AS literal /* :ignored ? */ -- ?";

#[derive(Default)]
struct RawSqlRecorder(Mutex<Vec<(String, usize)>>);

impl Listener for RawSqlRecorder {
    fn handle<'a>(
        &'a self,
        payload: &'a dyn EventPayload,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = payload
                .downcast_ref::<QueryExecuted>()
                .ok_or(EventError::InvalidPayload)?;
            if event.sql == DIAGNOSTIC_QUERY {
                let rendered = event.to_raw_sql().map_err(EventError::Transaction)?;
                self.0
                    .lock()
                    .unwrap()
                    .push((rendered, event.connection.get_query_log().len()));
            }
            Ok(None)
        })
    }
}

async fn verify_query_diagnostics(mut app: Application, mysql: bool) {
    app.boot().await.unwrap();
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let db = manager.connection(None).unwrap();
    let other = manager.connection(Some("main::write")).unwrap();
    let recorder = Arc::new(RawSqlRecorder::default());
    db.listen_event(recorder.clone()).unwrap();
    assert!(!db.logging());
    db.select("SELECT 1", &[]).await.unwrap();
    assert!(db.get_query_log().is_empty());

    let label = r"O'Reilly\notes";
    db.enable_query_log();
    assert!(db.logging());
    let original = db
        .select(
            DIAGNOSTIC_QUERY,
            Bindings::Named(&[("label", label.into())]),
        )
        .await
        .unwrap();
    assert_eq!(original[0].get("shown"), Some(&label.into()));
    assert!(
        db.select("SELECT nonexistent_from_diagnostics_test", &[])
            .await
            .is_err()
    );
    other.select("SELECT 1", &[]).await.unwrap();
    assert!(other.get_query_log().is_empty());
    let log = db.get_query_log();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].query, DIAGNOSTIC_QUERY);
    assert_eq!(log[0].read_write_type, QueryRole::Write);
    let QueryBindings::Named(values) = &log[0].bindings else {
        panic!("expected original named bindings");
    };
    assert_eq!(values, &[("label".to_owned(), label.into())]);
    let escaped = if mysql {
        r"O''Reilly\\notes"
    } else {
        r"O''Reilly\notes"
    };
    let expected = DIAGNOSTIC_QUERY.replace(":label AS", &format!("'{escaped}' AS"));
    let rendered = db.get_raw_query_log().unwrap();
    assert_eq!(rendered[0].raw_query, expected);
    assert_eq!(rendered[0].time, log[0].time);
    assert_eq!(*recorder.0.lock().unwrap(), [(expected, 0)]);
    db.disable_query_log();
    assert_eq!(
        db.select(&rendered[0].raw_query, &[]).await.unwrap(),
        original
    );
    assert_eq!(db.get_query_log().len(), 1);
    db.flush_query_log();
    assert!(db.get_query_log().is_empty());

    db.enable_query_log();
    let original = db
        .select(
            "SELECT ? AS data_value, ? AS nil, ? AS flag_value, ? AS exact_number",
            &[
                Value::Bytes(vec![0, 255, 16]),
                Value::Null,
                true.into(),
                19.into(),
            ],
        )
        .await
        .unwrap();
    if !mysql {
        db.select(
            "SELECT ?2 AS second, ?1 AS first, ?2 AS repeated;",
            &[17.into(), 31.into()],
        )
        .await
        .unwrap();
        db.select(
            "SELECT ?2 AS second, ? AS anonymous;",
            &[17.into(), 31.into(), 53.into()],
        )
        .await
        .unwrap();
        db.select("SELECT $2 AS second, $1 AS first;", &[17.into(), 31.into()])
            .await
            .unwrap();
    }
    db.disable_query_log();
    let log = db.get_raw_query_log().unwrap();
    assert_eq!(
        log[0].raw_query,
        "SELECT x'00ff10' AS data_value, null AS nil, 1 AS flag_value, 19 AS exact_number"
    );
    let reparsed = db.select(&log[0].raw_query, &[]).await.unwrap();
    assert_eq!(reparsed[0].get("data_value"), original[0].get("data_value"));
    assert_eq!(reparsed[0].get("nil"), original[0].get("nil"));
    if !mysql {
        assert_eq!(
            log[1].raw_query,
            "SELECT 31 AS second, 17 AS first, 31 AS repeated;"
        );
        assert_eq!(log[2].raw_query, "SELECT 31 AS second, 31 AS anonymous;");
        assert_eq!(log[3].raw_query, "SELECT 31 AS second, 17 AS first;");
        for (statement, values, entry) in [
            (
                "SELECT ?2 AS second, ?1 AS first, ?2 AS repeated;",
                &[17.into(), 31.into()][..],
                &log[1],
            ),
            (
                "SELECT ?2 AS second, ? AS anonymous;",
                &[17.into(), 31.into(), 53.into()][..],
                &log[2],
            ),
            (
                "SELECT $2 AS second, $1 AS first;",
                &[17.into(), 31.into()][..],
                &log[3],
            ),
        ] {
            let rendered = db.select(&entry.raw_query, &[]).await.unwrap();
            assert_eq!(db.select(statement, values).await.unwrap(), rendered);
            assert_eq!(
                db.select_one(statement, values).await.unwrap().as_ref(),
                rendered.first(),
            );
            assert_eq!(
                db.cursor(statement, values)
                    .try_collect::<Vec<_>>()
                    .await
                    .unwrap(),
                rendered,
            );
        }
    }

    db.flush_query_log();
    db.enable_query_log();
    db.select("SELECT ?", &[Value::Text("embedded\0nul".into())])
        .await
        .unwrap();
    assert!(matches!(
        db.get_raw_query_log(),
        Err(DatabaseError::InvalidQuery(
            "text binding contains a null byte"
        ))
    ));
    assert_eq!(db.get_query_log().len(), 1);
}

#[tokio::test]
async fn sqlite_renders_the_original_bindings_in_opt_in_query_diagnostics() {
    let root = Root::new();
    let app = Application::configure_at(root.0.clone())
        .with_config(|_, _| {
            Ok([("database".into(), json!({
            "default":"main","connections":{"main":{"driver":"sqlite","database":":memory:"}}
        }))].into())
        })
        .create();
    verify_query_diagnostics(app, false).await;
}

#[tokio::test]
async fn mysql_renders_the_original_bindings_in_opt_in_query_diagnostics() {
    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    let root = Root::new();
    let app = Application::configure_at(root.0.clone())
        .with_config(|_, _| {
            let url = std::env::var("TEST_MYSQL_URL").unwrap();
            Ok([(
                "database".into(),
                json!({"default":"main","connections":{"main":{"url":url}}}),
            )]
            .into())
        })
        .create();
    verify_query_diagnostics(app, true).await;
}

#[tokio::test]
async fn sqlite_reconnect_reloads_pools_and_purge_replaces_the_logical_connection() {
    use openrust::contracts::config::Repository as _;

    let root = Root::new();
    let original = root.0.join("database/database.sqlite");
    let replacement = root.0.join("database/replacement.sqlite");
    fs::File::create(&replacement).unwrap();
    let repository = Arc::new(Repository::new(
        [(
            "database".into(),
            json!({
                "default":"main",
                "connections":{"main":{"driver":"sqlite","database":"database/database.sqlite"}}
            }),
        )]
        .into(),
    ));
    let manager = DatabaseManager::new(repository.clone(), &root.0);
    let connection = manager.connection(None).unwrap();
    connection.enable_query_log();
    connection
        .unprepared("PRAGMA user_version = 17")
        .await
        .unwrap();
    let mut active = connection.begin_transaction().await.unwrap();
    active.unprepared("PRAGMA user_version = 19").await.unwrap();

    repository
        .set(
            "database.connections.main.database",
            "database/replacement.sqlite".into(),
        )
        .unwrap();
    let reconnected = manager.reconnect(None).await.unwrap();
    assert!(reconnected.logging());
    assert_eq!(connection.get_database_name(), original.to_string_lossy());
    let (a, b) = tokio::join!(
        connection.scalar("PRAGMA user_version", &[]),
        reconnected.scalar("PRAGMA user_version", &[]),
    );
    let version = |result: Result<Value, DatabaseError>| {
        result.unwrap_or_else(|error| panic!("{error}: {:?}", std::error::Error::source(&error)))
    };
    assert_eq!(version(a), 0.into());
    assert_eq!(version(b), 0.into());
    assert_eq!(
        active.scalar("PRAGMA user_version", &[]).await.unwrap(),
        19.into()
    );
    active.commit().await.unwrap();

    let legacy = self::manager(
        &root,
        json!({"default":"legacy","connections":{"legacy":{
            "driver":"sqlite","database":"database/database.sqlite"
        }}}),
    )
    .connection(None)
    .unwrap();
    assert_eq!(
        legacy.scalar("PRAGMA user_version", &[]).await.unwrap(),
        19.into()
    );
    assert_eq!(
        connection.get_query_log().len(),
        reconnected.get_query_log().len()
    );

    manager.disconnect(None).unwrap();
    assert_eq!(
        connection.scalar("PRAGMA user_version", &[]).await.unwrap(),
        0.into()
    );
    manager.purge(None).unwrap();
    let fresh = manager.connection(None).unwrap();
    assert_eq!(fresh.get_database_name(), replacement.to_string_lossy());
    assert!(!fresh.logging());
    assert!(fresh.get_query_log().is_empty());
    assert!(connection.logging());
    assert_eq!(connection.scalar("SELECT 5", &[]).await.unwrap(), 5.into());
    assert!(fresh.get_query_log().is_empty());

    manager.disconnect(Some("unknown")).unwrap();
    manager.purge(Some("unknown")).unwrap();
    assert!(matches!(
        manager.reconnect(Some("unknown")).await,
        Err(DatabaseError::UnknownConnection(_))
    ));
}

#[tokio::test]
async fn mysql_reconnect_replaces_read_write_sessions_with_an_active_transaction() {
    if std::env::var_os("TEST_MYSQL_URL").is_none() {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    }
    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone())
        .with_config(|_, _| {
            let url = std::env::var("TEST_MYSQL_URL").unwrap();
            Ok([("database".into(), json!({
            "default":"main",
            "connections":{
                "main":{"url":url, "read":{"url":url}, "max_connections":1, "acquire_timeout":5}
            }
        }))].into())
        })
        .create();
    app.boot().await.unwrap();
    let observer = establishment_listener(&app, false, false);
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let connection = manager.connection(None).unwrap();
    let id = "SELECT CONNECTION_ID()";
    let read_id = connection.scalar(id, &[]).await.unwrap();
    let mut old_tx = connection.begin_transaction().await.unwrap();
    let old_writer = old_tx.scalar(id, &[]).await.unwrap();
    assert_ne!(read_id, old_writer);
    assert_eq!(observer.calls.load(Ordering::SeqCst), 1);

    let mut pending = Box::pin(connection.select_from_write_connection(id, &[]));
    tokio::select! {
        _ = &mut pending => panic!("the original single-connection write pool must be busy"),
        () = tokio::time::sleep(Duration::from_millis(50)) => {},
    }
    manager.disconnect(None).unwrap();
    let new_writer = tokio::time::timeout(Duration::from_secs(3), pending)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(new_writer[0].get_at(0), Some(&old_writer));
    assert_eq!(old_tx.scalar(id, &[]).await.unwrap(), old_writer);
    let new_read = connection.scalar(id, &[]).await.unwrap();
    assert_ne!(new_read, read_id);
    assert_eq!(observer.calls.load(Ordering::SeqCst), 2);

    let reconnect = manager.reconnect(None).await.unwrap();
    assert_ne!(reconnect.scalar(id, &[]).await.unwrap(), new_read);
    assert_eq!(observer.calls.load(Ordering::SeqCst), 3);
    old_tx.roll_back(None).await.unwrap();
    let old_ids = [old_writer, read_id];
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let remaining = reconnect
                .scalar(
                    "SELECT count(*) FROM information_schema.processlist WHERE ID IN (?, ?)",
                    &old_ids,
                )
                .await
                .unwrap();
            if remaining == 0.into() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("retired physical MySQL sessions must close after their leases return");
    let before = connection.scalar(id, &[]).await.unwrap();
    manager.purge(None).unwrap();
    let fresh = manager.connection(None).unwrap();
    assert_ne!(fresh.scalar(id, &[]).await.unwrap(), before);
    assert_eq!(observer.calls.load(Ordering::SeqCst), 4);
}

fn record_rollback(
    tx: &mut Transaction,
    observed: &Arc<Mutex<Vec<&'static str>>>,
    label: &'static str,
) {
    let observed = observed.clone();
    tx.after_roll_back(move || {
        Box::pin(async move {
            observed.lock().unwrap().push(label);
            Ok(())
        })
    })
    .unwrap();
}

async fn verify_transaction_callbacks(db: Connection) {
    const COUNT: &str = "SELECT count(*) FROM transaction_callbacks_test";
    db.statement("DROP TABLE IF EXISTS transaction_callbacks_test", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE transaction_callbacks_test (id INTEGER PRIMARY KEY)",
        &[],
    )
    .await
    .unwrap();
    let observed = Arc::new(Mutex::new(Vec::new()));
    let starts = Arc::new(Mutex::new(Vec::new()));
    let hook_starts = starts.clone();
    db.before_starting_transaction_with_context(move |connection, active| {
        let starts = hook_starts.clone();
        Box::pin(async move {
            let (level, rows) = if let Some(active) = active {
                (active.transaction_level(), active.scalar(COUNT, &[]).await?)
            } else {
                (0, connection.scalar(COUNT, &[]).await?)
            };
            starts.lock().unwrap().push((level, rows));
            Ok(())
        })
    });

    let mut tx = tokio::time::timeout(Duration::from_secs(5), db.begin_transaction())
        .await
        .unwrap()
        .unwrap();
    let released = db.clone();
    let result = Arc::new(Mutex::new(None));
    let visible = result.clone();
    tx.after_roll_back(move || {
        Box::pin(async move {
            let visible_count = released.scalar(COUNT, &[]).await?;
            *visible.lock().unwrap() = Some(visible_count);
            Ok(())
        })
    })
    .unwrap();
    record_rollback(&mut tx, &observed, "root");
    tx.insert("INSERT INTO transaction_callbacks_test VALUES (1)", &[])
        .await
        .unwrap();
    tx.begin_transaction().await.unwrap();
    record_rollback(&mut tx, &observed, "parent");
    tx.begin_transaction().await.unwrap();
    record_rollback(&mut tx, &observed, "committed-grandchild");
    tx.insert("INSERT INTO transaction_callbacks_test VALUES (2)", &[])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    tx.roll_back(Some(1)).await.unwrap();
    assert_eq!(
        *observed.lock().unwrap(),
        ["committed-grandchild", "parent"]
    );
    assert_eq!(tx.scalar(COUNT, &[]).await.unwrap(), 1.into());

    tx.begin_transaction().await.unwrap();
    record_rollback(&mut tx, &observed, "committed-child");
    tx.commit().await.unwrap();
    tx.begin_transaction().await.unwrap();
    record_rollback(&mut tx, &observed, "active-child");
    tokio::time::timeout(Duration::from_secs(5), tx.roll_back(Some(0)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        *observed.lock().unwrap(),
        [
            "committed-grandchild",
            "parent",
            "committed-child",
            "active-child",
            "root"
        ]
    );
    assert_eq!(*result.lock().unwrap(), Some(0.into()));
    assert_eq!(
        *starts.lock().unwrap(),
        [
            (0, 0.into()),
            (1, 1.into()),
            (2, 1.into()),
            (1, 1.into()),
            (1, 1.into())
        ]
    );
    assert!(matches!(
        tx.after_roll_back(|| Box::pin(async { Ok(()) })),
        Err(DatabaseError::TransactionClosed)
    ));

    let mut committed = db.begin_transaction().await.unwrap();
    record_rollback(&mut committed, &observed, "discarded-on-commit");
    committed.commit().await.unwrap();
    assert_eq!(observed.lock().unwrap().len(), 5);

    let mut failed = db.begin_transaction().await.unwrap();
    failed
        .insert("INSERT INTO transaction_callbacks_test VALUES (3)", &[])
        .await
        .unwrap();
    failed
        .after_roll_back(|| Box::pin(async { Err(DatabaseError::InvalidQuery("rollback probe")) }))
        .unwrap();
    assert!(matches!(
        failed.roll_back(None).await,
        Err(DatabaseError::AfterRollback { .. })
    ));
    assert_eq!(failed.transaction_level(), 0);
    assert_eq!(db.scalar(COUNT, &[]).await.unwrap(), 0.into());

    db.before_starting_transaction_with_context(|_, _| {
        Box::pin(async { Err(DatabaseError::InvalidQuery("blocked begin")) })
    });
    assert!(matches!(
        db.begin_transaction().await,
        Err(DatabaseError::InvalidQuery("blocked begin"))
    ));
    assert_eq!(db.scalar(COUNT, &[]).await.unwrap(), 0.into());
    db.statement("DROP TABLE transaction_callbacks_test", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_transaction_callbacks_observe_savepoint_ancestry() {
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"main","connections":{"main":{
            "driver":"sqlite", "database":":memory:"
        }}}),
    );
    verify_transaction_callbacks(manager.connection(None).unwrap()).await;
}

#[tokio::test]
async fn mysql_transaction_callbacks_observe_savepoint_ancestry() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"main","connections":{"main":{
            "url":url, "max_connections":1
        }}}),
    );
    verify_transaction_callbacks(manager.connection(None).unwrap()).await;
}

#[tokio::test]
async fn sqlite_rejects_callback_registration_on_interrupted_transaction() {
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"main","connections":{"main":{
            "driver":"sqlite", "database":"database/database.sqlite"
        }}}),
    );
    verify_interrupted_callback_registration(manager.connection(None).unwrap(), "SELECT 1").await;
}

#[tokio::test]
async fn mysql_rejects_callback_registration_on_interrupted_transaction() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"main","connections":{"main":{"url":url}}}),
    );
    verify_interrupted_callback_registration(manager.connection(None).unwrap(), "SELECT 1").await;
}

#[tokio::test]
async fn postgres_rejects_callback_registration_on_interrupted_transaction() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"main","connections":{"main":{"url":url}}}),
    );
    // SHOW 使用持有连接的流式读取，无需声明服务端游标。
    verify_interrupted_callback_registration(
        manager.connection(None).unwrap(),
        "SHOW transaction_isolation",
    )
    .await;
}

async fn verify_interrupted_callback_registration(db: Connection, query: &str) {
    let mut valid = db.begin_transaction().await.unwrap();
    valid.begin_transaction().await.unwrap();
    let completed = Arc::new(AtomicUsize::new(0));
    let callback_count = completed.clone();
    valid
        .after_commit_at_level(1, move || {
            Box::pin(async move {
                callback_count.fetch_add(1, Ordering::SeqCst);
                Ok(())
            })
        })
        .unwrap();
    valid.commit().await.unwrap();
    assert_eq!(completed.load(Ordering::SeqCst), 0);
    valid.commit().await.unwrap();
    assert_eq!(completed.load(Ordering::SeqCst), 1);
    assert!(matches!(
        valid.after_commit_at_level(1, || Box::pin(async { Ok(()) })),
        Err(DatabaseError::TransactionClosed)
    ));

    db.statement(
        "CREATE TABLE interrupted_callback_probe (id INTEGER PRIMARY KEY)",
        &[],
    )
    .await
    .unwrap();
    let mut tx = db.begin_transaction().await.unwrap();
    tx.insert("INSERT INTO interrupted_callback_probe VALUES (1)", &[])
        .await
        .unwrap();
    tx.begin_transaction().await.unwrap();
    tx.scope(async |tx| {
        let mut cursor = db.cursor(query, &[]);
        assert!(cursor.try_next().await?.is_some());
        assert!(matches!(
            tx.roll_back(None).await,
            Err(DatabaseError::TransactionCursorActive)
        ));
        drop(cursor);
        let ordinary = tx.after_commit(|| async { Ok(()) }).await;
        let ancestor = tx.after_commit_at_level(1, || Box::pin(async { Ok(()) }));
        let rollback = tx.after_roll_back(|| Box::pin(async { Ok(()) }));
        assert!(matches!(
            ordinary,
            Err(DatabaseError::TransactionInterrupted)
        ));
        assert!(
            matches!(ancestor, Err(DatabaseError::TransactionInterrupted))
                && matches!(rollback, Err(DatabaseError::TransactionInterrupted)),
            "提交到父级：{ancestor:?}，回滚：{rollback:?}"
        );
        Ok(())
    })
    .await
    .unwrap();
    drop(tx);
    assert_eq!(
        db.table("interrupted_callback_probe")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn sqlite_schema_rollback_callbacks_observe_restored_session_settings() {
    struct ObserveSchema(Arc<Mutex<Vec<(Value, Value)>>>);

    impl Listener for ObserveSchema {
        fn handle<'a>(
            &'a self,
            payload: &'a dyn EventPayload,
            context: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = payload
                    .downcast_ref::<TransactionBeginning>()
                    .ok_or(EventError::InvalidPayload)?;
                let transaction = context.transaction().ok_or(EventError::InvalidPayload)?;
                let connection = event.connection.clone();
                let observed = self.0.clone();
                transaction
                    .after_roll_back(move || {
                        Box::pin(async move {
                            let foreign_keys =
                                connection.scalar("PRAGMA foreign_keys", &[]).await?;
                            let legacy =
                                connection.scalar("PRAGMA legacy_alter_table", &[]).await?;
                            observed.lock().unwrap().push((foreign_keys, legacy));
                            Ok(())
                        })
                    })
                    .map_err(EventError::Transaction)?;
                Ok(None)
            })
        }
    }

    let root = Root::new();
    let mut app = Application::configure_at(root.0.clone())
        .with_config(|_, _| {
            Ok([("database".into(), json!({
            "default":"fixture","connections":{"fixture":{"driver":"sqlite","database":":memory:"}}
        }))].into())
        })
        .create();
    app.boot().await.unwrap();
    let manager = app.container().make::<DatabaseManager>().unwrap();
    let db = manager.connection(None).unwrap();
    db.unprepared(
        "CREATE TABLE callback_schema (name TEXT); INSERT INTO callback_schema VALUES (NULL)",
    )
    .await
    .unwrap();
    let observed = Arc::new(Mutex::new(Vec::new()));
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    dispatcher
        .listen(
            TransactionBeginning::NAME,
            Arc::new(ObserveSchema(observed.clone())),
            Delivery::Sync,
        )
        .unwrap();

    let mut schema = db.get_schema_builder();
    let failed = tokio::time::timeout(
        Duration::from_secs(5),
        schema.table("callback_schema", |table| {
            table.text("name").change();
        }),
    )
    .await
    .expect("the callback must not wait on the SQLite schema transaction's lease");
    assert!(matches!(failed, Err(DatabaseError::Sqlite { .. })));
    assert_eq!(*observed.lock().unwrap(), [(1.into(), 0.into())]);
    assert_eq!(
        db.scalar("SELECT count(*) FROM callback_schema", &[])
            .await
            .unwrap(),
        1.into()
    );
}

async fn terminate_running_query(control: &Connection, marker: &'static str) {
    let pattern = format!("%{marker}%");
    let id = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let id = control.scalar(
                "SELECT ID FROM information_schema.processlist WHERE ID <> CONNECTION_ID() AND COMMAND IN ('Execute', 'Query') AND INFO LIKE ? LIMIT 1",
                &[pattern.clone().into()],
            ).await.unwrap();
            match id {
                Value::Integer(id) => break id.to_string(),
                Value::Unsigned(id) => break id.to_string(),
                Value::Null => tokio::time::sleep(Duration::from_millis(20)).await,
                _ => panic!("expected a numeric MySQL session id"),
            }
        }
    }).await.expect("the fixture SQL must be executing before its session is terminated");
    control
        .unprepared(&format!("KILL CONNECTION {id}"))
        .await
        .unwrap();
}

#[tokio::test]
async fn mysql_replays_running_reads_and_writes_once_and_preserves_transaction_boundaries() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let control = manager(
        &root,
        json!({"default":"control","connections":{"control":{"url":url,"max_connections":1}}}),
    )
    .connection(None)
    .unwrap();
    let mut app =
        Application::configure_at(root.0.clone())
            .with_config(|_, _| {
                let url = std::env::var("TEST_MYSQL_URL").unwrap();
                Ok([("database".into(), json!({"default":"main","connections":{
            "main":{"url":url,"read":{"url":url},"max_connections":1,"acquire_timeout":5,"sticky":false},
                "parallel":{"url":url,"max_connections":2,"acquire_timeout":5}
        }}))].into())
            })
            .create();
    app.boot().await.unwrap();
    let listener = establishment_listener(&app, false, false);
    let db = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    db.enable_query_log();
    db.unprepared("DROP TABLE IF EXISTS sql_replay_probe; CREATE TABLE sql_replay_probe (id INTEGER PRIMARY KEY, n INTEGER NOT NULL); INSERT INTO sql_replay_probe VALUES (1, 0)").await.unwrap();

    let read_marker = "fixture_replay_running_read";
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    db.before_executing_with_transaction(move |sql, _, _, _| {
        let count = count.clone();
        Box::pin(async move {
            if sql.contains(read_marker) {
                count.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        })
    });
    let read_id = [db.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap()];
    let sql = "SELECT IF(CONNECTION_ID() = ?, SLEEP(20), 17) /* fixture_replay_running_read */";
    let (result, ()) = tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(
            db.scalar(sql, &read_id),
            terminate_running_query(&control, read_marker)
        )
    })
    .await
    .unwrap();
    assert_eq!(result.unwrap(), 17.into());
    assert_eq!(listener.calls.load(Ordering::SeqCst), 2);
    let log = db.get_query_log();
    let replayed: Vec<_> = log.iter().filter(|entry| entry.query == sql).collect();
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].read_write_type, QueryRole::Read);
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    let write_id = db
        .select_from_write_connection("SELECT CONNECTION_ID()", &[])
        .await
        .unwrap();
    let write_ids = [write_id[0].get_at(0).unwrap().clone()];
    let sql = "UPDATE sql_replay_probe SET n = n + 1 WHERE id = IF(CONNECTION_ID() = ?, SLEEP(20), 1) /* fixture_replay_running_write */";
    let (changed, ()) = tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(
            db.update(sql, &write_ids),
            terminate_running_query(&control, "fixture_replay_running_write")
        )
    })
    .await
    .unwrap();
    assert_eq!(changed.unwrap(), 1);
    assert_eq!(
        db.scalar("SELECT n FROM sql_replay_probe WHERE id = 1", &[])
            .await
            .unwrap(),
        1.into()
    );
    assert_eq!(listener.calls.load(Ordering::SeqCst), 3);

    let mut tx = db.begin_transaction().await.unwrap();
    tx.update("UPDATE sql_replay_probe SET n = 99 WHERE id = 1", &[])
        .await
        .unwrap();
    let (transaction, ()) = tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(
            tx.scalar("SELECT SLEEP(20) /* fixture_no_transaction_replay */", &[]),
            terminate_running_query(&control, "fixture_no_transaction_replay")
        )
    })
    .await
    .unwrap();
    assert!(LostConnectionDetector.caused_by_lost_connection(&transaction.unwrap_err()));
    assert!(matches!(
        tx.commit().await,
        Err(DatabaseError::TransactionInterrupted)
    ));
    drop(tx);
    assert_eq!(listener.calls.load(Ordering::SeqCst), 3);
    assert_eq!(
        db.scalar("SELECT n FROM sql_replay_probe WHERE id = 1", &[])
            .await
            .unwrap(),
        1.into()
    );

    let (failed, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(
            db.scalar("SELECT SLEEP(20) /* fixture_replay_fails_twice */", &[]),
            async {
                for _ in 0..2 {
                    terminate_running_query(&control, "fixture_replay_fails_twice").await;
                }
            }
        )
    })
    .await
    .unwrap();
    assert!(LostConnectionDetector.caused_by_lost_connection(&failed.unwrap_err()));
    assert_eq!(listener.calls.load(Ordering::SeqCst), 4);
    assert!(
        db.get_query_log()
            .iter()
            .all(|entry| !entry.query.contains("fixture_replay_fails_twice"))
    );
    let parallel = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(Some("parallel"))
        .unwrap();
    let held = "SELECT IF(SLEEP(0.05) = 0, CONNECTION_ID(), 0)";
    let (one, two) = tokio::join!(parallel.scalar(held, &[]), parallel.scalar(held, &[]));
    let sessions = [one.unwrap(), two.unwrap()];
    assert_ne!(sessions[0], sessions[1]);
    let before_parallel = listener.calls.load(Ordering::SeqCst);
    let (a, b, (), ()) = tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(
            parallel.scalar("SELECT IF(CONNECTION_ID() IN (?, ?), SLEEP(20), 12) /* fixture_parallel_replay_a */", &sessions),
            parallel.scalar("SELECT IF(CONNECTION_ID() IN (?, ?), SLEEP(20), 13) /* fixture_parallel_replay_b */", &sessions),
            terminate_running_query(&control, "fixture_parallel_replay_a"),
            terminate_running_query(&control, "fixture_parallel_replay_b"),
        )
    }).await.unwrap();
    assert_eq!(a.unwrap(), 12.into());
    assert_eq!(b.unwrap(), 13.into());
    assert_eq!(listener.calls.load(Ordering::SeqCst), before_parallel + 1);
    db.unprepared("DROP TABLE sql_replay_probe").await.unwrap();
}

#[tokio::test]
async fn mysql_abandoned_transaction_cursor_drains_remaining_result_sets() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"url":url,"max_connections":1,"native_driver":true}
        }}),
    )
    .connection(None)
    .unwrap();
    db.unprepared("CREATE PROCEDURE fixture_abandoned_cursor() BEGIN SELECT 17; SELECT 18; END")
        .await
        .unwrap();
    db.unprepared(
        "CREATE PROCEDURE fixture_cursor_drain_error() BEGIN SELECT 19; SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'cursor drain fixture'; END",
    )
    .await
    .unwrap();

    let mut tx = db.begin_transaction().await.unwrap();
    let id = tx.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap();
    let mut stream = tx.cursor("CALL fixture_abandoned_cursor()", &[]);
    assert_eq!(
        stream.try_next().await.unwrap().unwrap().get_at(0),
        Some(&17.into())
    );
    drop(stream);
    assert_eq!(tx.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(), id);

    let mut stream = tx.cursor("CALL fixture_cursor_drain_error()", &[]);
    assert_eq!(
        stream.try_next().await.unwrap().unwrap().get_at(0),
        Some(&19.into())
    );
    drop(stream);
    let error = tx.select("SELECT 20", &[]).await.unwrap_err();
    assert!(matches!(
        error,
        DatabaseError::Mysql { source: mysql_async::Error::Server(error), .. }
            if error.code == 1644
    ));
    assert_eq!(tx.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap(), id);
    tx.commit().await.unwrap();

    db.unprepared("DROP PROCEDURE fixture_cursor_drain_error")
        .await
        .unwrap();
    db.unprepared("DROP PROCEDURE fixture_abandoned_cursor")
        .await
        .unwrap();
}

#[tokio::test]
async fn mysql_cursor_only_replays_before_delivering_a_row() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let manager = manager(
        &root,
        json!({"default":"fixture","connections":{
            "fixture":{"url":url,"max_connections":1,"acquire_timeout":5},
            "control":{"url":url,"max_connections":1}
        }}),
    );
    let control = manager.connection(Some("control")).unwrap();
    let db = manager.connection(None).unwrap();
    db.enable_query_log();
    let id = [db.scalar("SELECT CONNECTION_ID()", &[]).await.unwrap()];
    let sql =
        "SELECT IF(CONNECTION_ID() = ?, SLEEP(20), 29) /* fixture_cursor_replay_before_row */";
    let (rows, ()) = tokio::time::timeout(Duration::from_secs(8), async {
        tokio::join!(
            db.cursor(sql, &id).try_collect::<Vec<_>>(),
            terminate_running_query(&control, "fixture_cursor_replay_before_row")
        )
    })
    .await
    .unwrap();
    assert_eq!(rows.unwrap()[0].get_at(0), Some(&29.into()));
    assert_eq!(
        db.get_query_log()
            .iter()
            .filter(|entry| entry.query == sql)
            .count(),
        1
    );

    let sql = "SELECT REPEAT('a', 262144) AS payload UNION ALL SELECT CONCAT('b', SLEEP(20)) /* fixture_cursor_no_replay_after_row */";
    let mut cursor = db.cursor(sql, &[]);
    let first = tokio::time::timeout(Duration::from_secs(5), cursor.try_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(matches!(first.get_at(0), Some(Value::Text(text)) if text.len() == 262144));
    terminate_running_query(&control, "fixture_cursor_no_replay_after_row").await;
    let failed = tokio::time::timeout(Duration::from_secs(5), cursor.try_next())
        .await
        .unwrap();
    assert!(LostConnectionDetector.caused_by_lost_connection(&failed.unwrap_err()));
    drop(cursor);
    assert_eq!(
        db.get_query_log()
            .iter()
            .filter(|entry| entry.query == sql)
            .count(),
        1
    );
    assert_eq!(db.scalar("SELECT 1", &[]).await.unwrap(), 1.into());

    let mut tx = db.begin_transaction().await.unwrap();
    let sql = "SELECT REPEAT('a', 262144) UNION ALL SELECT CONCAT('b', SLEEP(20)) /* fixture_transaction_cursor_disconnect */";
    let mut cursor = tx.cursor(sql, &[]);
    assert!(
        tokio::time::timeout(Duration::from_secs(5), cursor.try_next())
            .await
            .unwrap()
            .unwrap()
            .is_some()
    );
    terminate_running_query(&control, "fixture_transaction_cursor_disconnect").await;
    let failure = tokio::time::timeout(Duration::from_secs(5), cursor.try_next())
        .await
        .unwrap()
        .unwrap_err();
    assert!(LostConnectionDetector.caused_by_lost_connection(&failure));
    drop(cursor);
    assert!(matches!(
        tx.select("SELECT 1", &[]).await,
        Err(DatabaseError::TransactionInterrupted)
    ));
}
