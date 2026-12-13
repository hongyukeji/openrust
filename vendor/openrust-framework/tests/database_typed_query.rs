use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
};

use futures_util::TryStreamExt as _;
use openrust::{
    config::Repository,
    database::{Bindings, DatabaseError, DatabaseManager, DatabaseResult, TypedConnection},
};
use serde_json::{Value, json};
use sqlx::{
    MySql, Postgres, Row as _, Sqlite,
    postgres::types::{PgInterval, PgRange},
};

fn manager(root: &Path, connection: Value) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default": "main", "connections": {"main": connection}}),
        )]))),
        root,
    )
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
        .transaction(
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
                        tx.typed_query::<Sqlite>("SELECT name FROM typed_probe WHERE id = ?")
                            .bind(41_i64)
                            .scalar::<String>()
                            .await?,
                        Some("secret".into()),
                    );
                    let mut rows = db.query("SELECT id FROM typed_probe").cursor();
                    assert_eq!(rows.try_next().await?.unwrap().get::<i64, _>(0), 41);
                    let error = db.query("SELECT 1").scalar::<i64>().await.unwrap_err();
                    assert!(matches!(
                        error.original(),
                        DatabaseError::TransactionCursorActive
                    ));
                    drop(rows);
                    assert_eq!(db.query("SELECT 1").scalar::<i64>().await?, Some(1));
                    tx.typed_query::<Sqlite>("SELECT missing_column FROM typed_probe")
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

pub async fn read_tags(db: &TypedConnection<Postgres>) -> DatabaseResult<Option<Vec<String>>> {
    db.query("SELECT $1::text[]")
        .bind(vec!["read", "write"])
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
    let manager = manager(
        root.path(),
        json!({"url": url, "native_driver":false,"max_connections":1}),
    );
    let db = manager.connection(None)?.typed::<Postgres>()?;
    assert_eq!(
        read_tags(&db).await?,
        Some(vec!["read".into(), "write".into()])
    );
    let mut tx = db.begin_transaction().await?;
    tx.typed_query::<Postgres>("CREATE TEMP TABLE typed_probe (tags text[]) ON COMMIT DROP")
        .statement()
        .await?;
    let tags = vec![String::from("one"), String::from("two")];
    let returned = tx
        .typed_query::<Postgres>("INSERT INTO typed_probe VALUES ($1) RETURNING tags")
        .bind(tags.as_slice())
        .insert_returning()
        .await?
        .expect("应返回新写入的数据");
    assert_eq!(returned.get::<Vec<String>, _>("tags"), tags);
    assert_eq!(
        tx.typed_query::<Postgres>("SELECT tags FROM typed_probe WHERE tags && $1")
            .bind(vec!["two"])
            .scalar::<Vec<String>>()
            .await?,
        Some(tags.clone()),
    );
    tx.scope(move |_| {
        Box::pin(async move {
            let mut count = 0;
            db.query("SELECT $1::text[] AS tags FROM generate_series(1, 1001)")
                .bind(tags.as_slice())
                .each(|row| {
                    count += 1;
                    let first = count == 1;
                    let db = db.clone();
                    let expected = &tags;
                    async move {
                        assert_eq!(&row.get::<Vec<String>, _>("tags"), expected);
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
async fn postgres_sqlx_bindings_preserve_specialized_types_through_cache_and_cursors()
-> DatabaseResult<()> {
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
                .bind(None::<PgInterval>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("interval"),
        );
        assert_eq!(
            db.query(sql)
                .bind(None::<PgRange<i32>>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("int4range"),
        );
        assert_eq!(
            db.query(sql)
                .bind(None::<Vec<Option<i32>>>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("integer[]"),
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
        .typed_query::<Postgres>("CREATE TEMP TABLE binding_probe (span interval, bounds int4range, numbers integer[]) ON COMMIT DROP")
        .statement()
        .await?;
    let row = transaction
        .typed_query::<Postgres>(
            "INSERT INTO binding_probe VALUES ($1, $2, $3) RETURNING span, bounds, numbers",
        )
        .bind(interval)
        .bind(range.clone())
        .bind(numbers.as_slice())
        .insert_returning()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<PgInterval, _>("span").unwrap(), interval);
    assert_eq!(row.try_get::<PgRange<i32>, _>("bounds").unwrap(), range);
    assert_eq!(
        row.try_get::<Vec<Option<i32>>, _>("numbers").unwrap(),
        numbers
    );
    let mut cursor = transaction
        .typed_query::<Postgres>(
            "SELECT bounds FROM binding_probe WHERE span = $1 AND numbers = $2",
        )
        .bind(interval)
        .bind(numbers.as_slice())
        .cursor();
    let row = cursor.try_next().await?.unwrap();
    assert_eq!(row.try_get::<PgRange<i32>, _>("bounds").unwrap(), range);
    assert!(cursor.try_next().await?.is_none());
    drop(cursor);
    transaction.commit().await
}

#[tokio::test]
async fn mysql_typed_queries_preserve_native_binary_arguments_and_rows() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let manager = manager(
        root.path(),
        json!({"url": url, "max_connections": 1, "native_driver": false}),
    );
    let db = manager.connection(None)?.typed::<MySql>()?;
    let data = [0_u8, 0xff, 0x80, 7];
    let result = db
        .query("SELECT CAST(? AS BINARY) AS data")
        .bind(data.as_slice())
        .scalar::<Vec<u8>>()
        .await?;
    assert_eq!(result.as_deref(), Some(data.as_slice()));
    db.query("CREATE PROCEDURE typed_result_sets() BEGIN SELECT CAST(X'00FF' AS BINARY) AS data; SELECT CAST(42 AS SIGNED) AS number; END")
        .unprepared().await?;
    let sets = db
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
    let sets = sets.unwrap_or_else(|error| {
        panic!(
            "读取 MySQL 多结果集失败: {error}: {:?}",
            std::error::Error::source(&error)
        )
    });
    assert_eq!(sets.len(), 3);
    assert_eq!(sets[0].rows[0].get::<Vec<u8>, _>("data"), [0, 0xff]);
    assert_eq!(sets[1].rows[0].get::<i64, _>("number"), 42);
    assert!(sets[2].rows.is_empty());
    Ok(())
}
