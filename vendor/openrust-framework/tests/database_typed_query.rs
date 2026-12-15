use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
};

use futures_util::TryStreamExt as _;
use openrust::{
    config::Repository,
    database::{
        Bindings, Connection, DatabaseError, DatabaseManager, DatabaseResult, PgTextArray,
        QueryResult,
    },
};
use serde_json::{Value, json};
use sqlx::{
    MySql, Postgres, Sqlite,
    postgres::types::{PgInterval, PgRange},
};

#[derive(Debug, PartialEq)]
struct ProbeId(i64);

impl openrust::database::QueryDecode for ProbeId {
    fn decode_query_value(value: openrust::database::Value) -> DatabaseResult<Self> {
        i64::decode_query_value(value).map(Self)
    }
}

fn manager(root: &Path, connection: Value) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default": "main", "connections": {"main": connection}}),
        )]))),
        root,
    )
}

#[test]
fn database_spans_name_tables_and_report_query_failures() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "database_span_subscriber_fixture"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn database_span_subscriber_fixture() -> DatabaseResult<()> {
    use std::fmt::Debug;
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, metadata: &Metadata<'_>) -> bool {
            metadata.target() == "database"
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    let root = tempfile::tempdir().unwrap();
    let (system, options) = if let Ok(url) = std::env::var("TEST_SQL_SPAN_POSTGRES_URL") {
        ("postgresql", json!({"url":url}))
    } else if let Ok(url) = std::env::var("TEST_SQL_SPAN_MYSQL_URL") {
        ("mysql", json!({"url":url}))
    } else {
        (
            "sqlite",
            json!({"driver":"sqlite","database":":memory:","max_connections":1}),
        )
    };
    let manager = manager(root.path(), options);
    let db = manager.connection(None)?;
    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    let table = if system == "mysql" {
        "`span_orders`"
    } else {
        "\"span_orders\""
    };
    db.statement(
        &format!("CREATE TABLE {table} (id INTEGER PRIMARY KEY, label VARCHAR(80))"),
        &[],
    )
    .await?;
    db.insert(
        &format!("INSERT INTO {table} VALUES (1, 'private-value')"),
        &[],
    )
    .await?;
    let select = format!(
        "/* private-comment */ WITH rows_to_ignore AS (SELECT 2 AS n) SELECT label FROM {table}"
    );
    let mut rows = db.cursor(&select, &[]);
    assert!(rows.try_next().await?.is_some());
    assert!(rows.try_next().await?.is_none());
    drop(rows);
    if system == "postgresql" {
        let literal = format!("SELECT $text$private-value FROM private_table$text$ FROM {table}");
        assert_eq!(db.select(&literal, &[]).await?.len(), 1);
    }

    let mut transaction = db.begin_transaction().await?;
    transaction
        .update(&format!("UPDATE {table} SET label = 'private-update'"), &[])
        .await?;
    assert!(
        transaction
            .select(&format!("SELECT missing_column FROM {table}"), &[])
            .await
            .is_err()
    );
    transaction.roll_back(None).await?;
    assert_eq!(
        db.select(&format!("SELECT label FROM {table}"), &[])
            .await?
            .len(),
        1
    );
    assert_eq!(db.select("SELECT 1", &[]).await?.len(), 1);

    let spans = spans.0.lock().unwrap();
    let names: Vec<_> = spans.iter().map(|span| &span.0).collect();
    for (operation, collection, failed) in [
        ("CREATE", Some("span_orders"), false),
        ("INSERT", Some("span_orders"), false),
        ("SELECT", Some("span_orders"), false),
        ("UPDATE", Some("span_orders"), false),
        ("SELECT", Some("span_orders"), true),
        ("SELECT", None, false),
    ] {
        let name = collection.map_or_else(
            || operation.to_owned(),
            |table| format!("{operation} {table}"),
        );
        assert!(
            names.iter().any(|fields| {
                fields["sentry.name"] == name
                    && fields["db.operation.name"] == operation
                    && fields.get("db.collection.name").map(String::as_str) == collection
                    && fields.get("otel.status_code").map(String::as_str)
                        == failed.then_some("ERROR")
            }),
            "缺少 {name} 的跨度，失败状态为 {failed}"
        );
    }
    assert_eq!(
        names
            .iter()
            .filter(|fields| {
                fields["sentry.name"] == "SELECT span_orders"
                    && !fields.contains_key("otel.status_code")
            })
            .count(),
        if system == "postgresql" { 3 } else { 2 },
    );
    for fields in names {
        assert_eq!(fields["sentry.op"], "db");
        assert_eq!(fields["db.system.name"], system);
        assert!(fields.values().all(|value| !value.contains("private")));
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_typed_queries_follow_read_write_routing_and_sticky_updates() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let writer = root.path().join("writer.sqlite");
    let reader = root.path().join("reader.sqlite");
    std::fs::File::create(&writer).unwrap();
    std::fs::File::create(&reader).unwrap();
    let manager = manager(
        root.path(),
        json!({"driver": "sqlite", "database": writer, "read": {"database": reader}, "native_driver": false}),
    );
    let connection = manager.connection(None)?.typed::<Sqlite>()?;
    let replica = manager.connection(Some("main::read"))?.typed::<Sqlite>()?;
    for (db, value) in [(&connection, 10_i64), (&replica, 20_i64)] {
        db.query("CREATE TABLE routed_probe (id INTEGER PRIMARY KEY, value INTEGER)")
            .statement()
            .await?;
        db.query("INSERT INTO routed_probe VALUES (1, ?)")
            .bind(value)
            .insert()
            .await?;
    }
    connection.forget_record_modification_state();
    let sql = "SELECT value FROM routed_probe WHERE id = 1";
    assert_eq!(connection.query(sql).scalar::<i64>().await?, Some(20));
    assert_eq!(
        connection
            .query(sql)
            .use_write_connection()
            .scalar::<i64>()
            .await?,
        Some(10)
    );
    assert_eq!(
        connection
            .query("UPDATE routed_probe SET value = 99 WHERE id = ?")
            .bind(99_i64)
            .update()
            .await?,
        0
    );
    assert_eq!(connection.query(sql).scalar::<i64>().await?, Some(20));
    assert_eq!(
        connection
            .query("UPDATE routed_probe SET value = ? WHERE id = 1")
            .bind(11_i64)
            .update()
            .await?,
        1
    );
    assert_eq!(connection.query(sql).scalar::<i64>().await?, Some(11));
    let read_through = self::manager(
        root.path(),
        json!({"driver": "sqlite", "database": writer, "read": {"database": reader}, "sticky": false, "native_driver": false}),
    );
    let read_through = read_through.connection(None)?.typed::<Sqlite>()?;
    read_through
        .query("UPDATE routed_probe SET value = 12 WHERE id = 1")
        .update()
        .await?;
    assert_eq!(read_through.query(sql).scalar::<i64>().await?, Some(20));
    Ok(())
}

#[tokio::test]
async fn sqlite_typed_queries_join_transactions_and_report_native_binding_metadata()
-> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let manager = manager(
        root.path(),
        json!({"driver": "sqlite", "database": ":memory:", "max_connections": 1, "native_driver": false}),
    );
    let db = manager.connection(None)?.typed::<Sqlite>()?;
    assert!(
        manager
            .connection(None)?
            .query("SELECT ?")
            .bind(PgTextArray(&["tag"]))
            .select()
            .await
            .is_err()
    );
    assert_eq!(
        db.query("SELECT 42").scalar::<ProbeId>().await?,
        Some(ProbeId(42))
    );
    assert_eq!(
        db.query("SELECT NULL").scalar::<Option<ProbeId>>().await?,
        Some(None)
    );
    assert_eq!(
        db.query("SELECT 42 WHERE 0").scalar::<ProbeId>().await?,
        None
    );
    assert!(matches!(
        db.query("SELECT 1, 2").scalar::<ProbeId>().await,
        Err(DatabaseError::InvalidScalar)
    ));
    assert!(
        db.query("SELECT 'wrong'")
            .scalar::<ProbeId>()
            .await
            .is_err()
    );
    let rows: Vec<openrust::database::Row> = db
        .query("SELECT 41 AS n UNION ALL SELECT 42")
        .select()
        .await?;
    assert_eq!(rows[0].try_get::<i64>("n")?, 41);
    assert_eq!(rows[1].try_get::<i64>(0usize)?, 42);
    assert!(rows[0].try_get::<i64>("missing").is_err());
    assert!(db.query("SELECT 1 WHERE 0").select_one().await?.is_none());
    let _: QueryResult = db
        .query("CREATE TABLE generated_ids (id INTEGER PRIMARY KEY)")
        .unprepared()
        .await?;
    let inserted: QueryResult = db
        .query("INSERT INTO generated_ids DEFAULT VALUES")
        .insert()
        .await?;
    assert_eq!(inserted.rows_affected(), 1);
    assert_eq!(inserted.last_insert_id()?, Some(1));
    let rows: Vec<openrust::database::Row> = db
        .query("INSERT INTO generated_ids VALUES (2),(3) RETURNING id")
        .insert_returning_all()
        .await?;
    assert_eq!(rows.len(), 2);
    assert!(
        db.query("UPDATE generated_ids SET id=4 WHERE id=5 RETURNING id")
            .update_returning()
            .await?
            .is_none()
    );
    let updated = db
        .query("UPDATE generated_ids SET id=id+10 RETURNING id")
        .update_returning_all()
        .await?;
    assert_eq!(updated.len(), 3);
    let deleted = db
        .query("DELETE FROM generated_ids WHERE id=12 RETURNING id")
        .delete_returning()
        .await?
        .unwrap();
    assert_eq!(deleted.try_get::<i64>("id")?, 12);
    assert_eq!(
        db.query("DELETE FROM generated_ids RETURNING id")
            .delete_returning_all()
            .await?
            .len(),
        2
    );
    assert!(matches!(
        db.query("INSERT INTO generated_ids VALUES (1) RETURNING id,id")
            .insert_returning_id()
            .await,
        Err(DatabaseError::InvalidScalar)
    ));
    let stopped = db
        .query("SELECT id FROM generated_ids")
        .each(|_| async { Err(DatabaseError::InvalidScalar) })
        .await;
    assert!(matches!(stopped, Err(DatabaseError::InvalidScalar)));
    assert_eq!(
        db.query("SELECT id FROM generated_ids")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    db.query("CREATE TABLE typed_probe (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
        .statement()
        .await?;

    let seen = Arc::new(Mutex::new(Vec::new()));
    db.before_executing_with_transaction({
        let seen = seen.clone();
        move |sql, bindings, _, transaction| {
            if sql.starts_with("INSERT INTO typed_probe") {
                let Bindings::Typed(bindings) = bindings else {
                    panic!("查询应提供原生绑定的诊断信息");
                };
                seen.lock()
                    .unwrap()
                    .push((bindings.to_vec(), transaction.is_some()));
            }
            Box::pin(async { Ok(()) })
        }
    });

    let rolled_back: DatabaseResult<()> = db
        .transaction_boxed(
            |tx| {
                let db = db.clone();
                Box::pin(async move {
                    let id = db
                        .query("INSERT INTO typed_probe VALUES (?, ?) RETURNING id")
                        .bind_visible(41_i64)
                        .bind("secret")
                        .insert_returning_id()
                        .await?;
                    assert_eq!(id, Some(41));
                    assert_eq!(
                        tx.query("SELECT name FROM typed_probe WHERE id = ?")
                            .bind(41_i64)
                            .scalar::<String>()
                            .await?,
                        Some("secret".into()),
                    );
                    let mut rows = db.query("SELECT id FROM typed_probe").cursor();
                    assert_eq!(rows.try_next().await?.unwrap().try_get::<i64>(0usize)?, 41);
                    let error = db.query("SELECT 1").scalar::<i64>().await.unwrap_err();
                    assert!(matches!(
                        error.original(),
                        DatabaseError::TransactionCursorActive
                    ));
                    drop(rows);
                    assert_eq!(db.query("SELECT 1").scalar::<i64>().await?, Some(1));
                    tx.query("SELECT missing_column FROM typed_probe")
                        .select()
                        .await?;
                    Ok(())
                })
            },
            1,
        )
        .await;
    assert!(matches!(rolled_back, Err(DatabaseError::Driver { .. })));
    assert_eq!(
        db.query("SELECT COUNT(*) FROM typed_probe")
            .scalar::<i64>()
            .await?,
        Some(0)
    );

    let recorded = seen.lock().unwrap();
    let [(bindings, true)] = recorded.as_slice() else {
        panic!("插入应在活动事务中记录一次");
    };
    assert_eq!(bindings[0].type_name, "i64");
    assert_eq!(bindings[0].value.as_deref(), Some("41"));
    assert_eq!(bindings[1].type_name, "&str");
    assert_eq!(bindings[1].value, None);
    Ok(())
}

pub async fn read_tags(db: &Connection) -> DatabaseResult<Option<Vec<String>>> {
    db.query("SELECT $1::text[]")
        .bind(PgTextArray(&["read", "write"]))
        .scalar::<Vec<String>>()
        .await
}

#[tokio::test]
async fn postgres_typed_queries_preserve_native_array_arguments_and_rows() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    for native in [true, false] {
        let pool = manager(
            root.path(),
            json!({"url":url,"native_driver":native,"max_connections":1}),
        );
        let connection = pool.connection(None)?;
        assert_eq!(
            connection
                .query("SELECT $1::jsonb")
                .bind(vec!["read", "write"])
                .scalar::<Value>()
                .await?,
            Some(json!(["read", "write"]))
        );
        assert_eq!(read_tags(&connection).await?.unwrap(), ["read", "write"]);
        let mut tx = connection.begin().await?;
        tx.query("CREATE TEMP TABLE managed_tags(tags text[]) ON COMMIT DROP")
            .statement()
            .await?;
        let tags = vec![
            "a,b".to_owned(),
            "NULL".to_owned(),
            String::new(),
            "a\"b".to_owned(),
        ];
        let returned = tx
            .query("INSERT INTO managed_tags VALUES ($1) RETURNING tags")
            .bind(PgTextArray(&tags))
            .insert_returning()
            .await?
            .unwrap();
        assert_eq!(returned.try_get::<Vec<String>>(0usize)?, tags);
        assert_eq!(
            tx.query("SELECT tags FROM managed_tags WHERE tags && $1")
                .bind(PgTextArray(&["a,b"]))
                .scalar::<Vec<String>>()
                .await?,
            Some(tags)
        );
        assert_eq!(
            tx.query("SELECT cardinality($1)")
                .bind(PgTextArray::<String>(&[]))
                .scalar::<i32>()
                .await?,
            Some(0)
        );
        assert_eq!(
            tx.query("SELECT pg_typeof($1)::text")
                .bind(None::<PgTextArray>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("text[]")
        );
        assert_eq!(
            tx.query("SELECT $1::text[]")
                .bind(None::<PgTextArray>)
                .scalar::<Option<Vec<String>>>()
                .await?,
            Some(None)
        );
        tx.commit().await?;
        let row = connection
            .query("SELECT ARRAY['a,b','c']::varchar[] AS tags, ARRAY[]::text[] AS empty_tags, NULL::text[] AS absent, ARRAY['a',NULL]::text[] AS nullable")
            .select_one().await?.unwrap();
        assert_eq!(row.try_get::<Vec<String>>("tags")?, ["a,b", "c"]);
        assert!(row.try_get::<Vec<String>>("empty_tags")?.is_empty());
        assert_eq!(row.try_get::<Option<Vec<String>>>("absent")?, None);
        assert!(row.try_get::<Vec<String>>("nullable").is_err());
        assert_eq!(
            row.try_get::<serde_json::Value>("nullable")?,
            json!(["a", null])
        );
    }
    let manager = manager(
        root.path(),
        json!({"url": url, "native_driver":false,"max_connections":1}),
    );
    let db = manager.connection(None)?.typed::<Postgres>()?;
    assert_eq!(
        db.query("SELECT 42").scalar::<ProbeId>().await?,
        Some(ProbeId(42))
    );
    let query: openrust::database::Query<'_> = db
        .query("SELECT $1::text[] AS tags")
        .bind(PgTextArray(&["read", "write"]));
    let row: openrust::database::Row = query.select_one().await?.unwrap();
    assert_eq!(row.try_get::<Vec<String>>("tags")?, ["read", "write"]);
    let result: QueryResult = db
        .query("CREATE TEMP TABLE generated_ids (id serial)")
        .statement()
        .await?;
    assert_eq!(result.last_insert_id()?, None);
    let inserted: QueryResult = db
        .query("INSERT INTO generated_ids DEFAULT VALUES")
        .insert()
        .await?;
    assert_eq!(inserted.rows_affected(), 1);
    assert_eq!(inserted.last_insert_id()?, None);
    assert_eq!(
        read_tags(&db).await?,
        Some(vec!["read".into(), "write".into()])
    );
    let mut tx = db.begin_transaction().await?;
    tx.query("CREATE TEMP TABLE typed_probe (tags text[]) ON COMMIT DROP")
        .statement()
        .await?;
    let tags = vec![String::from("one"), String::from("two")];
    let returned = tx
        .query("INSERT INTO typed_probe VALUES ($1) RETURNING tags")
        .bind(PgTextArray(&tags))
        .insert_returning()
        .await?
        .expect("应返回新写入的数据");
    assert_eq!(returned.try_get::<Vec<String>>("tags")?, tags);
    assert_eq!(
        tx.query("SELECT tags FROM typed_probe WHERE tags && $1")
            .bind(PgTextArray(&["two"]))
            .scalar::<Vec<String>>()
            .await?,
        Some(tags.clone()),
    );
    tx.scope_boxed(move |_| {
        Box::pin(async move {
            let mut count = 0;
            db.query("SELECT $1::text[] AS tags FROM generate_series(1, 1001)")
                .bind(PgTextArray(&tags))
                .each(|row| {
                    count += 1;
                    let first = count == 1;
                    let db = db.clone();
                    let expected = &tags;
                    async move {
                        assert_eq!(&row.try_get::<Vec<String>>("tags")?, expected);
                        if first {
                            assert_eq!(
                                db.query("SELECT 42::bigint").scalar::<i64>().await?,
                                Some(42)
                            );
                        }
                        Ok(())
                    }
                })
                .await?;
            assert_eq!(count, 1001);
            Ok(())
        })
    })
    .await?;
    tx.commit().await
}

#[tokio::test]
async fn postgres_query_bindings_preserve_types_through_cache_and_cursors() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let manager = manager(
        root.path(),
        json!({"url": url, "native_driver": false, "max_connections": 1}),
    );
    let connection = manager.connection(None)?;
    let db = connection.typed::<Postgres>()?;
    let sql = "SELECT pg_typeof($1)::text";
    for _ in 0..2 {
        assert_eq!(
            db.query(sql)
                .bind(None::<i32>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("integer"),
        );
        assert_eq!(
            db.query(sql)
                .bind(None::<i64>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("bigint"),
        );
        assert_eq!(
            db.query(sql)
                .bind(None::<PgTextArray>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("text[]"),
        );
    }

    let interval = PgInterval {
        months: 2,
        days: -3,
        microseconds: 123_456,
    };
    let range: PgRange<i32> = (4..9).into();
    let numbers = vec![Some(11), None, Some(23)];
    let mut transaction = db.begin_transaction().await?;
    transaction
        .query("CREATE TEMP TABLE binding_probe (span interval, bounds int4range, numbers integer[]) ON COMMIT DROP")
        .statement()
        .await?;
    let span = "2 months -3 days 123456 microseconds";
    let row = transaction
        .query(
            "INSERT INTO binding_probe VALUES ($1::text::interval, int4range($2, $3), ARRAY(SELECT jsonb_array_elements_text($4::jsonb)::int)) RETURNING span = $1::text::interval AS same_span, bounds::text AS bounds, to_jsonb(numbers) AS numbers",
        )
        .bind(span)
        .bind(4_i32)
        .bind(9_i32)
        .bind(json!(numbers))
        .insert_returning()
        .await?
        .unwrap();
    assert!(row.try_get::<bool>("same_span")?);
    assert_eq!(row.try_get::<String>("bounds")?, "[4,9)");
    assert_eq!(row.try_get::<Value>("numbers")?, json!(numbers));
    {
        let mut lease = transaction.native::<Postgres>().await?;
        let raw: (PgInterval, PgRange<i32>, Vec<Option<i32>>) =
            sqlx::query_as("SELECT span, bounds, numbers FROM binding_probe")
                .fetch_one(&mut *lease)
                .await
                .expect("应能从同一事务读取 PostgreSQL 原始类型");
        assert_eq!(raw, (interval, range, numbers.clone()));
    }
    let mut cursor = transaction
        .query(
            "SELECT bounds::text AS bounds FROM binding_probe WHERE span = $1::text::interval AND to_jsonb(numbers) = $2::jsonb",
        )
        .bind(span)
        .bind(json!(numbers))
        .cursor();
    let row = cursor.try_next().await?.unwrap();
    assert_eq!(row.try_get::<String>("bounds")?, "[4,9)");
    assert!(cursor.try_next().await?.is_none());
    drop(cursor);
    transaction.commit().await
}

#[tokio::test]
async fn postgres_result_sets_use_framework_rows() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    for native in [true, false] {
        let manager = manager(root.path(), json!({"url":url,"native_driver":native}));
        let db = manager.connection(None)?;
        let mut tx = db.begin_transaction().await?;
        let sets = tx
            .query("SELECT 42::bigint AS n")
            .select_result_sets()
            .await?;
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].rows[0].try_get::<i64>("n")?, 42);
        assert_eq!(sets[0].result.rows_affected(), 1);
        assert_eq!(sets[0].result.last_insert_id()?, None);
        let empty = tx
            .query("SELECT 42 WHERE false")
            .select_result_sets()
            .await?;
        assert_eq!(empty.len(), 1);
        assert!(empty[0].rows.is_empty());
        tx.commit().await?;
    }
    Ok(())
}

#[tokio::test]
async fn mysql_typed_queries_preserve_native_binary_arguments_and_rows() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let native = manager(root.path(), json!({"url": url, "max_connections": 1}));
    let manager = manager(
        root.path(),
        json!({"url": url, "max_connections": 1, "native_driver": false}),
    );
    let db = manager.connection(None)?.typed::<MySql>()?;
    assert!(
        manager
            .connection(None)?
            .query("SELECT ?")
            .bind(PgTextArray(&["tag"]))
            .select()
            .await
            .is_err()
    );
    assert_eq!(
        db.query("SELECT 42").scalar::<ProbeId>().await?,
        Some(ProbeId(42))
    );
    let _: QueryResult = db
        .query("CREATE TEMPORARY TABLE generated_ids (id BIGINT AUTO_INCREMENT PRIMARY KEY)")
        .statement()
        .await?;
    let inserted: QueryResult = db
        .query("INSERT INTO generated_ids VALUES (NULL)")
        .insert()
        .await?;
    assert_eq!(inserted.rows_affected(), 1);
    assert_eq!(inserted.last_insert_id()?, Some(1));
    let data = [0_u8, 0xff, 0x80, 7];
    let rows: Vec<openrust::database::Row> = db
        .query("SELECT CAST(? AS BINARY) AS data")
        .bind(data.as_slice())
        .select()
        .await?;
    assert_eq!(rows[0].try_get::<Vec<u8>>("data")?, data);
    let result = db
        .query("SELECT CAST(? AS BINARY) AS data")
        .bind(data.as_slice())
        .scalar::<Vec<u8>>()
        .await?;
    assert_eq!(result.as_deref(), Some(data.as_slice()));
    db.query("CREATE PROCEDURE typed_result_sets() BEGIN SELECT CAST(X'00FF' AS BINARY) AS data; SELECT CAST(42 AS SIGNED) AS number; END")
        .unprepared().await?;
    let sets = manager
        .connection(None)?
        .query("CALL typed_result_sets()")
        .select_result_sets()
        .await;
    let native_sets = native
        .connection(None)?
        .query("CALL typed_result_sets()")
        .select_result_sets()
        .await;
    db.query("DROP PROCEDURE typed_result_sets")
        .unprepared()
        .await
        .unwrap_or_else(|error| {
            panic!(
                "清理 MySQL 验收过程失败: {error}: {:?}",
                std::error::Error::source(&error)
            )
        });
    for sets in [sets?, native_sets?] {
        assert_eq!(sets.len(), 3);
        assert_eq!(sets[0].rows[0].try_get::<Vec<u8>>("data")?, [0, 0xff]);
        assert_eq!(sets[1].rows[0].try_get::<i64>("number")?, 42);
        assert!(sets[2].rows.is_empty());
        assert_eq!(sets[2].result.rows_affected(), 0);
    }
    Ok(())
}
