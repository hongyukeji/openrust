use std::{collections::BTreeMap, path::Path, sync::Arc};

use futures_util::TryStreamExt as _;
use openrust::{
    config::{ConfigError, Environment, Repository},
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, Query, QueryResult,
        ResultSet, Row,
    },
    foundation::Application,
    model::{Model, model},
    numeric::Decimal,
};
use serde_json::{Value, json};

async fn exercise_query_contract(connection: &Connection) -> DatabaseResult<()> {
    use openrust::db::{AssertSqlSafe, SqlSafeStr, SqlStr};
    const SELECT: SqlStr = SqlStr::from_static("SELECT 7");
    assert_eq!(connection.query(SELECT).scalar::<i64>().await?, Some(7));
    assert!(!connection.server_version().await?.is_empty());
    let text = "雪\\'quoted'";
    let bytes = vec![0_u8, 39, 92, 255];
    let binary: database::Literal<'_> = bytes.as_slice().into();
    let sql = format!(
        "SELECT {} AS label, {} AS payload, 10-{} AS difference",
        connection.escape(text)?.as_str(),
        connection.escape(binary)?.as_str(),
        connection.escape(-7_i64)?.as_str(),
    );
    let trusted: SqlStr = AssertSqlSafe(sql).into_sql_str();
    let row = connection.query(trusted).select_one().await?.unwrap();
    assert_eq!(row.try_get::<String>("label")?, text);
    assert_eq!(row.try_get::<Vec<u8>>("payload")?, bytes);
    assert_eq!(row.try_get::<i64>("difference")?, 17);
    assert_eq!(connection.escape(None::<i32>)?.as_str(), "NULL");
    assert_eq!(connection.escape(-0.0_f64)?.as_str(), "(-0)");
    assert!(connection.escape("invalid\0text").is_err());
    assert!(connection.escape(f64::INFINITY).is_err());
    assert!(connection.escape(f64::NAN).is_err());
    let queries = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = queries.clone();
    connection.listen(move |info| observed.lock().unwrap().push(info.sql.clone()));
    let depths = Arc::new(std::sync::Mutex::new(Vec::new()));
    let started = depths.clone();
    connection.before_starting_transaction(move |_, depth| {
        started.lock().unwrap().push(depth);
        Ok(())
    });
    let preview: database::Sql = connection
        .table("unified_query_probe")
        .filter(database::col("id").eq(7_i64))
        .filter(database::col("note").eq("preview-secret"))
        .to_sql()?;
    assert_eq!(
        preview.bindings(),
        &[
            database::Value::from(7_i64),
            database::Value::from("preview-secret")
        ]
    );
    assert!(!format!("{preview:?}").contains("preview-secret"));
    if connection.driver() == database::Driver::Postgres {
        assert!(preview.text().find("$1").unwrap() < preview.text().find("$2").unwrap());
    } else {
        assert_eq!(preview.text().matches('?').count(), 2);
    }
    let mut tx = connection.begin().await?;
    assert_eq!(tx.level(), 1);
    let (schema, insert, generated) = match connection.get_driver_name() {
        "sqlite" => (
            "CREATE TEMP TABLE unified_query_probe (id INTEGER PRIMARY KEY, note TEXT)",
            "INSERT INTO unified_query_probe (note) VALUES (?)",
            Some(1),
        ),
        "mysql" | "mariadb" => (
            "CREATE TEMPORARY TABLE unified_query_probe (id BIGINT AUTO_INCREMENT PRIMARY KEY, note TEXT)",
            "INSERT INTO unified_query_probe (note) VALUES (?)",
            Some(1),
        ),
        "pgsql" => (
            "CREATE TEMP TABLE unified_query_probe (id BIGINT GENERATED ALWAYS AS IDENTITY, note TEXT) ON COMMIT DROP",
            "INSERT INTO unified_query_probe (note) VALUES ($1)",
            None,
        ),
        driver => panic!("未知验收驱动 {driver}"),
    };
    tx.query(schema).statement().await?;
    let json_sql = match connection.get_driver_name() {
        "pgsql" => "SELECT CAST($1 AS JSON) AS payload",
        _ => "SELECT ? AS payload",
    };
    let json_row = tx
        .query(json_sql)
        .bind(database::Value::json(vec![1_u8, 2]))
        .select_one()
        .await?
        .unwrap();
    assert_eq!(
        json_row.try_get::<database::Json<Vec<u8>>>("payload")?.0,
        [1, 2]
    );
    let invalid = database::Value::json(BTreeMap::from([((1, 2), true)]));
    assert!(tx.query(insert).bind(invalid).insert().await.is_err());
    assert_eq!(
        tx.query("SELECT COUNT(*) FROM unified_query_probe")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let result: QueryResult = tx.query(insert).bind("writer").insert().await?;
    assert_eq!(result.rows_affected(), 1);
    {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = calls.clone();
        let query = tx
            .table("unified_query_probe")
            .select(["id"])
            .before_query(move |query| {
                observed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(query.filter(database::col("note").eq("missing")))
            });
        let statements = queries.lock().unwrap().len();
        let preview: database::Sql = query.to_sql()?;
        assert_eq!(preview.bindings(), &["missing".into()]);
        assert_eq!(query.to_sql()?, preview);
        assert_eq!(queries.lock().unwrap().len(), statements);
        assert!(query.get::<i64>().await?.is_empty());
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 3);
    }
    {
        let selected = tx.table("unified_query_probe").order_by_raw(
            "CASE WHEN note = ? THEN 0 ELSE 1 END",
            vec!["writer".into()],
        );
        let before = selected.to_sql()?;
        assert!(selected.exists().await?);
        assert!(!selected.doesnt_exist().await?);
        assert_eq!(selected.count().await?, 1);
        let after = selected.to_sql()?;
        assert_eq!(before.text(), after.text());
        assert_eq!(before.bindings(), after.bindings());
        assert_eq!(selected.first::<Note>().await?.unwrap().text, "writer");
        assert_eq!(selected.sole::<Note>().await?.id, 1);
        assert_eq!(selected.find::<Note>(1_i64).await?.unwrap().text, "writer");
        assert_eq!(selected.get::<Note>().await?.len(), 1);
        assert_eq!(
            selected.value::<String>("note").await?.as_deref(),
            Some("writer")
        );
        assert_eq!(selected.pluck::<i64>("id").await?, [1]);
        let mut rows = selected.cursor::<Note>();
        assert_eq!(rows.try_next().await?.unwrap().text, "writer");
        drop(rows);
        assert_eq!(selected.get_rows().await?.len(), 1);
    }
    {
        let ranked = tx
            .table("unified_query_probe")
            .select(["id"])
            .distinct()
            .before_query(|query| {
                Ok(query.order_by_raw(
                    "CASE WHEN note = ? THEN 0 ELSE 1 END",
                    vec!["writer".into()],
                ))
            });
        let before = queries.lock().unwrap().len();
        assert!(ranked.exists().await?);
        assert!(!ranked.doesnt_exist().await?);
        let queries = queries.lock().unwrap();
        let statements = &queries[before..];
        assert_eq!(statements.len(), 2);
        assert!(statements.iter().all(|sql| {
            let sql = sql.to_ascii_lowercase();
            sql.contains("select exists(") && !sql.contains("order by")
        }));
    }
    {
        let ranked = tx
            .table("unified_query_probe")
            .order_by_raw(
                "CASE WHEN note = ? THEN 0 ELSE 1 END",
                vec!["writer".into()],
            )
            .before_query(|query| Ok(query.group_limit(1, "id")));
        assert!(ranked.exists().await?);
        let queries = queries.lock().unwrap();
        let sql = queries.last().unwrap().to_ascii_lowercase();
        assert!(sql.contains("row_number()") && sql.contains("order by case when note"));
    }
    {
        let query = tx
            .table("unified_query_probe")
            .select(["id"])
            .before_query(|query| {
                let mut branch = query.subquery("unified_query_probe").select(["id"]);
                query.union_all(&mut branch)
            });
        let before = queries.lock().unwrap().len();
        let error = query
            .lazy_by_id_column(1, Some("id"), None)
            .try_next()
            .await
            .unwrap_err();
        assert!(matches!(
            error.original(),
            DatabaseError::InvalidQuery(
                "chunkById requires a single query source; wrap the union in a subquery"
            )
        ));
        assert_eq!(queries.lock().unwrap().len(), before);

        let query = tx.table("unified_query_probe").before_query(|query| {
            let first = query.subquery("unified_query_probe").select(["id"]);
            let mut second = query
                .subquery("unified_query_probe")
                .from_raw("(select 2 as id) as marker", Vec::new())
                .select(["id"]);
            let mut union = first.union(&mut second)?;
            query.from_sub(&mut union, "combined")
        });
        let ids = query
            .lazy_by_id_column(1, Some("id"), None)
            .and_then(|row| std::future::ready(row.try_get::<i64>("id")))
            .try_collect::<Vec<_>>()
            .await?;
        assert_eq!(ids, [1, 2]);
    }
    assert_eq!(result.last_insert_id()?, generated);
    {
        let mut nested = tx.begin().await?;
        assert_eq!(nested.level(), 2);
        let mut child = nested.begin().await?;
        assert_eq!(child.level(), 3);
        child
            .query("UPDATE unified_query_probe SET note = 'changed'")
            .update()
            .await?;
        child.commit().await?;
        assert_eq!(
            nested
                .query("SELECT note FROM unified_query_probe")
                .scalar::<String>()
                .await?,
            Some("changed".into())
        );
        nested.rollback().await?;
    }
    {
        let mut abandoned = tx.begin().await?;
        abandoned
            .query("DELETE FROM unified_query_probe")
            .delete()
            .await?;
    }
    assert_eq!(tx.level(), 1);
    let never = "never";
    let sets: Vec<ResultSet> = database::query!(
        tx,
        "SELECT id FROM unified_query_probe WHERE note = {never}"
    )
    .select_result_sets()
    .await?;
    assert_eq!(sets.len(), 1);
    assert!(sets[0].rows.is_empty());
    let row: Row = tx
        .query("SELECT id AS item, id + 1 AS item, NULL AS absent_value FROM unified_query_probe")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.column_names(), ["item", "item", "absent_value"]);
    assert_eq!(row.try_get::<i64>("item")?, 1);
    assert_eq!(row.try_get::<i64>(1usize)?, 2);
    assert_eq!(row.try_get::<Option<String>>("absent_value")?, None);
    assert!(row.try_get::<String>("absent_value").is_err());
    assert!(row.try_get::<Option<String>>("missing").is_err());
    assert_eq!(row.columns()?.len(), 3);
    let ordinary: Row = tx
        .select_one("SELECT id, note FROM unified_query_probe", &[])
        .await?
        .unwrap();
    assert_eq!(ordinary.try_get::<i64>("id")?, 1);
    assert_eq!(ordinary.try_get::<String>("note")?, "writer");
    let query: Query<'_> = tx.query("SELECT id, note FROM unified_query_probe");
    let mut notes = Vec::new();
    query
        .each_as::<Note, _, _>(|row| {
            notes.push(row);
            std::future::ready(Ok(()))
        })
        .await?;
    assert_eq!(
        notes,
        [Note {
            id: 1,
            text: "writer".into()
        }]
    );
    let delayed = tx.table("unified_query_probe").first::<Note>();
    let delayed_delete = tx.table("unified_query_probe").delete();
    assert!(
        tx.query("SELECT missing FROM unified_query_probe")
            .select()
            .await
            .is_err()
    );
    tx.roll_back(None).await?;
    let stale = delayed.await.unwrap_err();
    assert!(matches!(
        delayed_delete.await.unwrap_err().original(),
        DatabaseError::TransactionClosed | DatabaseError::TransactionInterrupted
    ));
    assert!(matches!(
        stale.original(),
        DatabaseError::TransactionClosed | DatabaseError::TransactionInterrupted
    ));
    assert_eq!(*depths.lock().unwrap(), [0, 1, 2, 1]);
    {
        let queries = queries.lock().unwrap();
        assert!(!queries.iter().any(|sql| sql.contains("SELECT missing")));
        let controls: Vec<_> = queries
            .iter()
            .filter_map(|sql| {
                let verb = sql.split_whitespace().next()?;
                match verb {
                    "BEGIN" | "START" => Some("begin"),
                    "SAVEPOINT" => Some("save"),
                    "RELEASE" => Some("release"),
                    "ROLLBACK" if sql.contains(" TO ") => Some("undo"),
                    "ROLLBACK" => Some("rollback"),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(
            controls,
            [
                "begin", "save", "save", "release", "undo", "save", "rollback"
            ]
        );
    }
    assert_eq!(connection.query("SELECT 1").scalar::<i64>().await?, Some(1));
    Ok(())
}

#[tokio::test]
async fn transaction_retries_stop_at_savepoints_and_successful_commits() -> DatabaseResult<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root = tempfile::tempdir().unwrap();
    let make = |name| {
        database::connectors::ConnectionFactory.make(
            name,
            json!({"url":"sqlite://busy.sqlite?mode=rwc&busy_timeout=0","max_connections":1}),
            root.path(),
        )
    };
    let holder = make("holder")?;
    let writer = make("writer")?;
    holder.unprepared("CREATE TABLE locks (id INTEGER)").await?;
    writer.unprepared("DELETE FROM locks").await?;
    let mut lock = holder.begin_transaction().await?;
    lock.query("INSERT INTO locks VALUES (1)").insert().await?;
    let mut failures = Vec::new();
    for _ in 0..5 {
        let error = writer
            .query("INSERT INTO locks VALUES (2)")
            .insert()
            .await
            .unwrap_err();
        assert_eq!(
            error.as_server_error().unwrap().kind,
            database::ErrorKind::Busy
        );
        failures.push(error);
    }
    lock.roll_back(None).await?;
    let failures = std::sync::Mutex::new(failures);
    let busy = move || failures.lock().unwrap().pop().unwrap();
    let first = std::sync::Mutex::new(Some(busy()));
    let db = database::connectors::ConnectionFactory.make(
        "attempts",
        json!({"driver":"sqlite","database":":memory:","max_connections":1}),
        root.path(),
    )?;
    db.unprepared("CREATE TABLE attempts (id INTEGER)").await?;
    let starts = Arc::new(AtomicUsize::new(0));
    let counter = starts.clone();
    db.before_starting_transaction(move |_, depth| {
        if depth == 0 && counter.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(first.lock().unwrap().take().unwrap());
        }
        Ok(())
    });
    db.transaction_boxed(|_| Box::pin(async { Ok(()) }), 2)
        .await?;
    assert_eq!(starts.load(Ordering::SeqCst), 2);

    let nested = AtomicUsize::new(0);
    let result = db
        .transaction_with_attempts(3, async |tx| {
            let inner: DatabaseResult<()> = db
                .transaction_with_attempts(3, async |_| {
                    nested.fetch_add(1, Ordering::SeqCst);
                    Err(busy())
                })
                .await;
            assert!(inner.is_err());
            tx.query("INSERT INTO attempts VALUES (1)").insert().await?;
            let failure = busy();
            tx.after_commit(move || async move { Err(failure) }).await
        })
        .await;
    assert!(matches!(result, Err(DatabaseError::AfterCommit { .. })));
    assert_eq!(nested.load(Ordering::SeqCst), 1);
    assert_eq!(starts.load(Ordering::SeqCst), 3);
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let attempts = AtomicUsize::new(0);
        let value = database::transaction_with_attempts(2, async |_| {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(busy().into());
            }
            Ok(42)
        })
        .await
        .unwrap();
        assert_eq!(value, 42);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);

        let after = AtomicUsize::new(0);
        let error = database::transaction_with_attempts(3, async |tx| {
            after.fetch_add(1, Ordering::SeqCst);
            let failure = busy();
            tx.after_commit(move || async move { Err(failure) }).await?;
            Ok(())
        })
        .await
        .unwrap_err();
        assert!(matches!(
            error.downcast_ref::<DatabaseError>(),
            Some(DatabaseError::AfterCommit { .. })
        ));
        assert_eq!(after.load(Ordering::SeqCst), 1);
        let error = database::transaction_with_attempts(0, async |_| Ok(()))
            .await
            .unwrap_err();
        assert!(matches!(
            error.downcast_ref::<DatabaseError>(),
            Some(DatabaseError::InvalidTransactionAttempts)
        ));
    })
    .await;
    assert_eq!(
        db.query("SELECT COUNT(*) FROM attempts")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}

#[tokio::test]
async fn replaced_connection_queries_keep_the_active_transaction_settings() -> DatabaseResult<()> {
    use openrust::{config::database::ConnectionConfig, db::col};

    let root = tempfile::tempdir().unwrap();
    for (url, driver) in [
        ("mysql://fixture@127.0.0.1:1/fixture", "mysql"),
        ("postgres://fixture@127.0.0.1:1/fixture", "pgsql"),
    ] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"primary","connections":{"primary":{
                "driver":"sqlite","database":":memory:","max_connections":1,"prefix":"saved_"
            }}}),
        )]));
        let manager = DatabaseManager::new(Arc::new(config), root.path());
        let connection = manager.default_connection()?;
        connection
            .statement(
                "CREATE TABLE saved_replacement_probe (id INTEGER PRIMARY KEY)",
                &[],
            )
            .await?;
        let mut transaction = connection.begin().await?;
        transaction
            .statement("INSERT INTO saved_replacement_probe VALUES (41)", &[])
            .await?;

        manager.add_connection("primary", ConnectionConfig::new(url))?;
        let replacement = manager.default_connection()?;
        assert_eq!(replacement.get_driver_name(), driver);
        transaction
            .scope(async |_| {
                let expected = 41_i64;
                let query = replacement
                    .table("replacement_probe")
                    .select(["id"])
                    .filter(col("id").eq(expected));
                let preview = query.to_sql()?;
                assert!(preview.text().contains("\"saved_replacement_probe\""));
                assert_eq!(preview.bindings(), &[expected.into()]);
                assert_eq!(query.get::<i64>().await?, [expected]);
                assert_eq!(
                    database::query!(replacement, "SELECT {expected}")
                        .scalar::<i64>()
                        .await?,
                    Some(expected)
                );
                let independent = replacement
                    .clone()
                    .outside_transaction()
                    .table("replacement_probe")
                    .to_sql()?;
                assert!(!independent.text().contains("saved_replacement_probe"));
                Ok(())
            })
            .await?;
        transaction.roll_back(None).await?;
        assert_eq!(connection.table("replacement_probe").count().await?, 0);
        assert_eq!(replacement.get_driver_name(), driver);
    }
    Ok(())
}

#[tokio::test]
async fn shutdown_tracks_retired_and_on_demand_connections() -> DatabaseResult<()> {
    use futures_util::FutureExt as _;
    use openrust::config::database::{ConnectionConfig, SqliteOptions};

    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"primary","connections":{"primary":{
            "driver":"sqlite","database":":memory:","native_driver":false,"max_connections":1
        }}}),
    )]));
    let manager = DatabaseManager::new(Arc::new(config), directory.path());
    let original = manager.default_connection()?;
    assert_eq!(original.configuration().max_connections, 1);
    assert_eq!(original.driver_name(), "SQLite");
    let cloned = original.clone();
    let borrowed = original.begin().await?;
    assert!(cloned.close().now_or_never().is_none());
    assert!(original.server_version().await.is_err());
    drop(borrowed);
    cloned.close().await;
    assert!(original.server_version().await.is_err());
    original.disconnect();
    cloned.close().await;
    assert!(original.server_version().await.is_err());
    cloned.disconnect();
    assert!(!original.server_version().await?.is_empty());
    let lease = original.begin().await?;
    original.disconnect();
    assert_eq!(original.query("SELECT 1").scalar::<i64>().await?, Some(1));
    let memory = || ConnectionConfig::sqlite(SqliteOptions::new());
    let isolated = manager.connect(memory())?;
    let mut transaction = isolated.begin().await?;
    manager.add_connection("primary", memory())?;
    let replacement = manager.default_connection()?;
    let closing = manager.shutdown();
    assert!(replacement.query("SELECT 1").scalar::<i64>().await.is_err());
    assert!(closing.now_or_never().is_none());
    manager.add_connection("late", memory())?;
    let late = manager.connection(Some("late"))?;
    assert!(late.query("SELECT 1").scalar::<i64>().await.is_err());
    original.disconnect();
    assert!(original.query("SELECT 1").scalar::<i64>().await.is_err());
    assert_eq!(
        transaction.query("SELECT 42").scalar::<i64>().await?,
        Some(42)
    );
    transaction.commit().await?;
    assert!(manager.shutdown().now_or_never().is_none());
    drop(lease);
    tokio::time::timeout(std::time::Duration::from_secs(5), manager.shutdown())
        .await
        .expect("归还全部连接后应能完成关闭");
    manager.shutdown().await;
    Ok(())
}

fn settings(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([(
        "database".into(),
        json!({
            "default": "primary",
            "connections": {
                "primary": {"driver": "sqlite", "database": ":memory:", "max_connections": 1},
                "reporting": {"driver": "sqlite", "database": ":memory:", "max_connections": 1}
            }
        }),
    )]
    .into())
}

struct Profile<'a> {
    note: &'a str,
}
struct Record<'a> {
    id: i64,
    profile: Profile<'a>,
}

#[derive(Debug, PartialEq, Eq, database::FromRow)]
struct Note {
    id: i64,
    #[db(rename = "note")]
    text: String,
}

#[model(table = "template_model_notes", connection = "primary")]
struct TemplateNote {
    id: i64,
    #[column("note")]
    text: Option<String>,
}

async fn load_model_note(
    connection: &database::Connection,
    id: i64,
) -> DatabaseResult<Option<TemplateNote>> {
    database::query!(
        connection,
        "SELECT id, note FROM template_model_notes WHERE id = {id}"
    )
    .select_one_as::<TemplateNote>()
    .await
}

async fn exercise_model_rows(connection: &database::Connection) -> DatabaseResult<()> {
    connection
        .query("CREATE TABLE template_model_notes (id BIGINT PRIMARY KEY, note TEXT)")
        .statement()
        .await?;
    connection
        .query("INSERT INTO template_model_notes VALUES (1, NULL)")
        .insert()
        .await?;

    let mut note = load_model_note(connection, 1).await?.unwrap();
    assert_eq!(note.id, 1);
    assert_eq!(note.text, None);
    assert!(note.state().exists());
    assert!(!note.state().was_recently_created());
    assert_eq!(note.get_connection_name(), Some(connection.get_name()));
    assert!(load_model_note(connection, 999).await?.is_none());
    assert!(
        connection
            .query("SELECT id FROM template_model_notes")
            .select_one_as::<TemplateNote>()
            .await
            .is_err()
    );
    assert!(
        connection
            .query("SELECT id, id AS note FROM template_model_notes")
            .select_one_as::<TemplateNote>()
            .await
            .is_err()
    );
    let query_all = || connection.query("SELECT note, id, 9 AS extra FROM template_model_notes");
    let rows = query_all().select_as::<TemplateNote>().await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_connection_name(), Some(connection.get_name()));
    let mut cursor = query_all().cursor_as::<TemplateNote>();
    let item = cursor.try_next().await?.unwrap();
    assert_eq!(item.get_connection_name(), Some(connection.get_name()));
    assert!(cursor.try_next().await?.is_none());
    drop(cursor);

    note.text = Some("saved on the query connection".into());
    assert!(note.save().await?);
    let saved = load_model_note(connection, 1).await?.unwrap();
    assert_eq!(saved.text, note.text);

    let mut transaction = connection.begin_transaction().await?;
    database::query!(
        transaction,
        "UPDATE template_model_notes SET note = NULL WHERE id = 1"
    )
    .update()
    .await?;
    let query = database::query!(
        transaction,
        "SELECT id, note FROM template_model_notes WHERE id = 1"
    );
    let inside = query.select_one_as::<TemplateNote>().await?.unwrap();
    assert_eq!(inside.text, None);
    assert_eq!(inside.get_connection_name(), Some(connection.get_name()));
    transaction.roll_back(None).await?;
    assert_eq!(
        load_model_note(connection, 1).await?.unwrap().text,
        note.text
    );
    Ok(())
}

async fn exercise_model_returning(connection: &database::Connection) -> DatabaseResult<()> {
    let check_connection = |note: &TemplateNote| {
        assert_eq!(note.get_connection_name(), Some(connection.get_name()));
        assert!(note.state().exists());
    };
    let one = connection
        .query("INSERT INTO template_model_notes VALUES (2, NULL) RETURNING id, note")
        .insert_returning_as::<TemplateNote>()
        .await?
        .unwrap();
    check_connection(&one);
    let all = connection
        .query("INSERT INTO template_model_notes VALUES (3, NULL), (4, NULL) RETURNING id, note")
        .insert_returning_all_as::<TemplateNote>()
        .await?;
    assert_eq!(all.len(), 2);
    all.iter().for_each(check_connection);
    let one = connection
        .query("UPDATE template_model_notes SET note = 'a' WHERE id = 2 RETURNING id, note")
        .update_returning_as::<TemplateNote>()
        .await?
        .unwrap();
    check_connection(&one);
    assert_eq!(one.text.as_deref(), Some("a"));
    let all = connection
        .query("UPDATE template_model_notes SET note = 'b' WHERE id > 2 RETURNING id, note")
        .update_returning_all_as::<TemplateNote>()
        .await?;
    assert_eq!(all.len(), 2);
    all.iter().for_each(check_connection);
    let one = connection
        .query("DELETE FROM template_model_notes WHERE id = 2 RETURNING id, note")
        .delete_returning_as::<TemplateNote>()
        .await?
        .unwrap();
    check_connection(&one);
    let all = connection
        .query("DELETE FROM template_model_notes WHERE id > 2 RETURNING id, note")
        .delete_returning_all_as::<TemplateNote>()
        .await?;
    assert_eq!(all.len(), 2);
    all.iter().for_each(check_connection);
    Ok(())
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Preference {
    enabled: bool,
}

#[derive(Debug, PartialEq, Eq, database::FromRow)]
struct Preferences {
    #[db(rename = "settings", json)]
    value: Preference,
    #[db(json)]
    json_null: Option<Preference>,
    #[db(json)]
    sql_null: Option<Preference>,
}

pub async fn load_note(id: i64) -> DatabaseResult<Option<String>> {
    database::query!("SELECT note FROM template_records WHERE id = {id}")
        .scalar::<String>()
        .await
}

#[tokio::test]
async fn sqlite_reads_decimal_arithmetic_at_fifteen_significant_digits() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let connection = manager(directory.path(), "sqlite::memory:").connection(None)?;
    connection
        .query("CREATE TABLE decimal_probe (amount DECIMAL)")
        .statement()
        .await?;
    let amount: Decimal = "0.1".parse().unwrap();
    database::query!(connection, "INSERT INTO decimal_probe VALUES ({amount})")
        .insert()
        .await?;
    connection
        .query("UPDATE decimal_probe SET amount = amount + 0.2")
        .update()
        .await?;
    let expected: Decimal = "0.3".parse().unwrap();
    let row = connection
        .select_one("SELECT amount FROM decimal_probe", &[])
        .await?
        .unwrap();
    assert_eq!(row.try_get::<Decimal>("amount")?, expected);
    assert_eq!(row.try_get::<f64>("amount")?, 0.1_f64 + 0.2);
    assert_eq!(
        connection
            .table("decimal_probe")
            .value::<Decimal>("amount")
            .await?,
        Some(expected.clone())
    );
    assert_eq!(
        database::query!(connection, "SELECT amount FROM decimal_probe")
            .scalar::<Option<Decimal>>()
            .await?,
        Some(Some(expected))
    );
    let row = connection
        .query("SELECT -0.1 - 0.2 AS negative, 0.0 AS zero, '123456789.1234567890123456789' AS exact_text, NULL AS missing")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<Decimal>("negative")?.to_string(), "-0.3");
    assert_eq!(row.try_get::<Decimal>("zero")?.fractional_digit_count(), 0);
    assert_eq!(
        row.try_get::<Decimal>("exact_text")?.to_string(),
        "123456789.1234567890123456789"
    );
    assert_eq!(row.try_get::<Option<Decimal>>("missing")?, None);
    Ok(())
}

#[tokio::test]
async fn decimal_template_preserves_scale_on_database_roundtrip() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let mut configs = vec![json!({"url":"sqlite::memory:"})];
    match std::env::var("TEST_TYPED_POSTGRES_URL") {
        Ok(url) => {
            for cache in [100, 0] {
                configs.push(json!({
                    "url":url,
                    "statement_cache_capacity":cache,
                }));
            }
        }
        Err(_) => assert!(std::env::var_os("REQUIRE_POSTGRES").is_none()),
    }
    match std::env::var("TEST_TYPED_MYSQL_URL") {
        Ok(url) => configs.push(json!({"url":url})),
        Err(_) => assert!(std::env::var_os("REQUIRE_MYSQL").is_none()),
    }
    for mut config in configs {
        config["max_connections"] = json!(1);
        let settings = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":config}}),
        )]));
        let connection =
            DatabaseManager::new(Arc::new(settings), directory.path()).connection(None)?;
        let schema = if connection.get_driver_name() == "sqlite" {
            "CREATE TEMPORARY TABLE decimal_text_probe (amount TEXT)"
        } else {
            "CREATE TEMPORARY TABLE decimal_text_probe (amount DECIMAL(14,8))"
        };
        let mut transaction = connection.begin_transaction().await?;
        transaction.query(schema).statement().await?;
        for input in ["0.00000000", "0.00000001", "3.05000000"] {
            let amount: Decimal = input.parse().unwrap();
            database::query!(
                transaction,
                "INSERT INTO decimal_text_probe VALUES ({amount})"
            )
            .insert()
            .await?;
        }
        let rows = transaction
            .query("SELECT amount FROM decimal_text_probe ORDER BY amount")
            .select()
            .await?;
        for (row, expected) in rows.iter().zip(["0.00000000", "0.00000001", "3.05000000"]) {
            assert_eq!(
                row.try_get::<database::Value>("amount")?,
                database::Value::from(expected)
            );
            assert_eq!(
                serde_json::to_value(row.try_get::<Decimal>("amount")?).unwrap(),
                json!(expected)
            );
        }
        assert_eq!(rows.len(), 3);
        transaction.roll_back(None).await?;
    }
    Ok(())
}

#[tokio::test]
async fn postgres_template_retains_nullable_parameter_types() -> DatabaseResult<()> {
    const TYPES: &str = "SELECT pg_typeof($1)::text AS small, pg_typeof($2)::text AS integer_value, pg_typeof($3)::text AS big, pg_typeof($4)::text AS boolean_value, pg_typeof($5)::text AS amount, $6 IS NULL AS missing";
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    for cache in [100, 0] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{
                "url":url,"statement_cache_capacity":cache,"max_connections":1
            }}}),
        )]));
        let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
        async fn verify(query: Query<'_>, present: bool) -> DatabaseResult<()> {
            let amount: Decimal = "0.00000001".parse().unwrap();
            let row = query
                .bind(present.then_some(2_i16))
                .bind(present.then_some(3_i32))
                .bind(present.then_some(4_i64))
                .bind(present.then_some(true))
                .bind(present.then_some(amount))
                .bind(None::<i32>)
                .select_one()
                .await?
                .unwrap();
            assert_eq!(row.try_get::<String>("small")?, "smallint");
            assert_eq!(row.try_get::<String>("integer_value")?, "integer");
            assert_eq!(row.try_get::<String>("big")?, "bigint");
            assert_eq!(row.try_get::<String>("boolean_value")?, "boolean");
            assert_eq!(row.try_get::<String>("amount")?, "numeric");
            assert!(row.try_get::<bool>("missing")?);
            Ok(())
        }
        verify(db.query(TYPES), false).await?;
        verify(db.query(TYPES), true).await?;
        const SINGLE_TYPE: &str = "SELECT pg_typeof($1)::text";
        assert_eq!(
            db.query(SINGLE_TYPE)
                .bind(None::<i32>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("integer")
        );
        assert_eq!(
            db.query(SINGLE_TYPE)
                .bind(None::<i64>)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("bigint")
        );
        let mut tx = db.begin_transaction().await?;
        verify(tx.query(TYPES), true).await?;
        verify(tx.query(TYPES), false).await?;
        if cache != 0 {
            let cached = tx
                .query("SELECT statement FROM pg_prepared_statements ORDER BY name")
                .select()
                .await?;
            let cached = cached
                .iter()
                .map(|row| row.try_get::<String>("statement"))
                .collect::<DatabaseResult<Vec<_>>>()?;
            assert_eq!(
                cached
                    .iter()
                    .filter(|sql| sql.contains(" AS boolean_value, pg_typeof("))
                    .count(),
                1,
                "{cached:?}"
            );
            assert_eq!(
                cached
                    .iter()
                    .filter(|sql| sql.lines().next() == Some(SINGLE_TYPE))
                    .count(),
                2,
                "{cached:?}"
            );
        }
        tx.roll_back(None).await?;
    }
    Ok(())
}

#[tokio::test]
async fn postgres_templates_infer_polymorphic_parameters_from_sql_context() -> DatabaseResult<()> {
    async fn exercise() -> DatabaseResult<()> {
        use openrust::{database::Vector, str::Ulid};

        let Ok(url) = std::env::var("TEST_PGVECTOR_URL") else {
            assert!(std::env::var_os("REQUIRE_PGVECTOR").is_none());
            return Ok(());
        };
        let directory = tempfile::tempdir().unwrap();
        for cache in [100, 0] {
            let config = Repository::new(BTreeMap::from([(
                "database".into(),
                json!({"default":"main","connections":{"main":{
                    "url":url,"statement_cache_capacity":cache,"max_connections":1
                }}}),
            )]));
            let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
            let mut tx = db.begin_transaction().await?;
            tx.query("CREATE TYPE template_state AS ENUM ('ready')")
                .statement()
                .await?;
            tx.query("CREATE TEMP TABLE template_inferred (key CHAR(26), state template_state, label CITEXT, raw JSON, document_jsonb JSONB, embedding VECTOR(2))").statement().await?;
            let key = Ulid::new();
            let text = "ready";
            let label = "MiXeD";
            let document = json!({"status":"ready"});
            let embedding = Vector::from(vec![1.0, 0.25]);
            database::query!(tx, "INSERT INTO template_inferred VALUES ({key}, {text}, {label}, {document}, {document}, {embedding})").insert().await?;
            let lookup = "mixed";
            let row = database::query!(tx, "SELECT CAST(key AS TEXT) AS key, CAST(state AS TEXT) AS state, raw, document_jsonb, embedding FROM template_inferred WHERE label = {lookup}")
            .select_one().await?.unwrap();
            assert_eq!(row.try_get::<String>("key")?, key.to_string());
            assert_eq!(row.try_get::<String>("state")?, "ready");
            assert_eq!(row.try_get::<Value>("raw")?, document);
            assert_eq!(row.try_get::<Value>("document_jsonb")?, document);
            assert_eq!(*row.try_get::<Vector>("embedding")?, [1.0, 0.25]);
            let missing: Option<Vector> = None;
            for parameter in [Some(&embedding), None] {
                assert_eq!(
                    tx.query("SELECT pg_typeof($1)::text")
                        .bind(parameter)
                        .scalar::<String>()
                        .await?
                        .as_deref(),
                    Some("vector")
                );
            }
            database::query!(tx, "UPDATE template_inferred SET embedding = {missing}")
                .update()
                .await?;
            let missing = tx
                .query("SELECT embedding FROM template_inferred")
                .scalar::<Option<Vector>>()
                .await?;
            assert_eq!(missing, Some(None));
            assert_eq!(
                tx.query("SELECT concat('prefix-', $1::text)")
                    .bind("label")
                    .scalar::<String>()
                    .await?
                    .as_deref(),
                Some("prefix-label")
            );
            tx.roll_back(None).await?;
        }
        Ok(())
    }
    exercise().await.inspect_err(|error| {
        let mut source = std::error::Error::source(error);
        while let Some(error) = source {
            eprintln!("{error}");
            source = error.source();
        }
    })
}

#[tokio::test]
async fn postgres_cached_select_refreshes_after_external_schema_change() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    exercise_postgres_schema_change(&url).await
}

async fn exercise_postgres_schema_change(url: &str) -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"reader","connections":{
            "reader":{"url":url,"max_connections":1,"statement_cache_capacity":100},
            "migration":{"url":url,"max_connections":1}
        }}),
    )]));
    let manager = DatabaseManager::new(Arc::new(config), directory.path());
    let reader = manager.connection(None)?;
    let migration = manager.connection(Some("migration"))?;
    migration
        .statement("CREATE TABLE rolling_select (id BIGINT PRIMARY KEY)", &[])
        .await?;

    let result: DatabaseResult<()> = async {
        migration
            .statement("INSERT INTO rolling_select VALUES (1)", &[])
            .await?;
        let sql = "SELECT * FROM rolling_select WHERE id = $1";
        let row = reader.query(sql).bind(1_i64).select_one().await?.unwrap();
        assert_eq!(row.column_names(), ["id"]);
        migration
            .statement(
                "ALTER TABLE rolling_select ADD COLUMN label TEXT DEFAULT 'migrated'",
                &[],
            )
            .await?;
        let row = reader.query(sql).bind(1_i64).select_one().await?.unwrap();
        assert_eq!(row.column_names(), ["id", "label"]);
        assert_eq!(row.try_get::<String>("label")?, "migrated");
        let rows = reader.query(sql).bind(1_i64).select().await?;
        assert_eq!(rows[0].column_names(), ["id", "label"]);
        Ok(())
    }
    .await;
    let cleanup = migration.statement("DROP TABLE rolling_select", &[]).await;
    result?;
    cleanup?;
    Ok(())
}

#[tokio::test]
async fn postgres_cached_select_recovers_from_server_deallocation() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    exercise_postgres_server_deallocation(&url).await
}

async fn exercise_postgres_server_deallocation(url: &str) -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let config = Arc::new(Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":url, "max_connections":1, "statement_cache_capacity":100
        }}}),
    )])));
    let db = DatabaseManager::new(config, directory.path()).connection(None)?;
    let sql = "SELECT $1::bigint + 1";
    let pid = db.query("SELECT pg_backend_pid()").scalar::<i32>().await?;
    assert_eq!(db.query(sql).bind(4_i64).scalar::<i64>().await?, Some(5));
    db.unprepared("DEALLOCATE ALL").await?;

    assert_eq!(db.query(sql).bind(8_i64).scalar::<i64>().await?, Some(9));
    assert_eq!(
        db.query("SELECT pg_backend_pid()").scalar::<i32>().await?,
        pid
    );

    db.unprepared("DEALLOCATE ALL").await?;
    let mut tx = db.begin_transaction().await?;
    let error = tx.query(sql).bind(4_i64).select_one().await.unwrap_err();
    assert_eq!(
        error.as_server_error().unwrap().code.as_deref(),
        Some("26000")
    );
    tx.roll_back(None).await?;
    assert_eq!(db.query(sql).bind(4_i64).scalar::<i64>().await?, Some(5));
    Ok(())
}

#[tokio::test]
async fn postgres_native_caches_by_parameter_type_and_evicts_the_oldest_statement()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let config = Arc::new(Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":format!("{url}{}native_driver=true", if url.contains('?') { "&" } else { "?" }),
            "max_connections":1, "statement_cache_capacity":3
        }}}),
    )])));
    let db = DatabaseManager::new(config, directory.path()).connection(None)?;
    let sql = "SELECT pg_typeof($1)::text AS cache_probe";
    for _ in 0..2 {
        assert_eq!(
            db.query(sql)
                .bind(7_i32)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("integer")
        );
        assert_eq!(
            db.query(sql)
                .bind(8_i64)
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("bigint")
        );
    }
    let inspect = "SELECT string_agg(parameter_types[1]::text, ',' ORDER BY parameter_types[1]::text) FROM pg_prepared_statements WHERE statement = 'SELECT pg_typeof($1)::text AS cache_probe'";
    assert_eq!(
        db.query(inspect).scalar::<String>().await?.as_deref(),
        Some("bigint,integer")
    );
    assert_eq!(
        db.query(sql)
            .bind(8_i64)
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("bigint")
    );
    db.query("SELECT 43 AS extra_cache_entry")
        .select_one()
        .await?;
    assert_eq!(
        db.query(inspect).scalar::<String>().await?.as_deref(),
        Some("bigint")
    );

    for (parameter_count, sql) in [
        (
            16,
            "SELECT pg_typeof($1)::text AS cache_probe WHERE 0 IN \
             ($2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        ),
        (
            17,
            "SELECT pg_typeof($1)::text AS cache_probe WHERE 0 IN \
             ($2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
        ),
    ] {
        let execute = || async {
            let mut query = db.query(sql).bind(7_i32);
            for _ in 2..=parameter_count {
                query = query.bind(0_i32);
            }
            query.scalar::<String>().await
        };
        let prepared_names = || async {
            db.query("SELECT string_agg(name, ',' ORDER BY name) FROM pg_prepared_statements WHERE statement = $1")
                .bind(sql)
                .scalar::<String>()
                .await
        };
        assert_eq!(execute().await?.as_deref(), Some("integer"));
        let prepared = prepared_names().await?.expect("应有已准备的语句");
        assert!(!prepared.contains(','), "{prepared}");
        assert_eq!(execute().await?.as_deref(), Some("integer"));
        assert_eq!(prepared_names().await?.as_deref(), Some(prepared.as_str()));
    }
    Ok(())
}

#[tokio::test]
async fn postgres_url_preparation_options_select_the_effective_driver() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let connection = |options| {
        let separator = if url.contains('?') { "&" } else { "?" };
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{
                "url":format!("{url}{separator}{options}"),"max_connections":1
            }}}),
        )]));
        DatabaseManager::new(Arc::new(config), directory.path()).connection(None)
    };
    let sql = "SELECT $1::bigint";
    for (options, cached) in [
        ("", 1),
        ("pooled=true", 0),
        ("pooled=true&statement_cache_capacity=3", 1),
        ("pooled=true&native_driver=true", 0),
        (
            "pooled=true&native_driver=true&statement_cache_capacity=3",
            1,
        ),
        ("emulate_prepares=false", 1),
        ("native_driver=true", 1),
        ("statement_cache_capacity=0", 0),
    ] {
        let db = connection(options)?;
        assert!(db.uses_native_driver(), "{options}");
        assert_eq!(db.query(sql).bind(42_i64).scalar::<i64>().await?, Some(42));
        let statements = db
            .query("SELECT statement FROM pg_prepared_statements")
            .select()
            .await?
            .iter()
            .map(|row| row.try_get::<String>("statement"))
            .collect::<DatabaseResult<Vec<_>>>()?;
        let matching = statements
            .iter()
            .filter(|statement| statement.lines().next() == Some(sql))
            .count();
        assert_eq!(matching, cached, "{options}: {statements:?}");
    }
    assert!(matches!(
        connection("native_driver=false"),
        Err(DatabaseError::InvalidConfiguration("native_driver"))
    ));
    assert!(matches!(
        connection("pooled=true&native_driver=false"),
        Err(DatabaseError::InvalidConfiguration("native_driver"))
    ));
    assert!(matches!(
        connection("emulate_prepares=true"),
        Err(DatabaseError::InvalidConfiguration("emulate_prepares"))
    ));
    Ok(())
}

#[tokio::test]
async fn postgres_template_encodes_contextual_inet_and_uuid_strings() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    for cache in [100, 0] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{
                "url":url,"statement_cache_capacity":cache,
                "max_connections":1
            }}}),
        )]));
        let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
        exercise_contextual_strings(&db).await?;
        if cache == 0 {
            assert_eq!(
                db.query("SELECT host($1::text::inet)")
                    .bind("192.0.2.17/24")
                    .scalar::<String>()
                    .await?
                    .as_deref(),
                Some("192.0.2.17")
            );
            assert_eq!(
                db.query("SELECT count(*) FROM pg_prepared_statements")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
        }
    }
    Ok(())
}

async fn exercise_contextual_strings(db: &Connection) -> DatabaseResult<()> {
    let id = "9eabbda8-1975-4c32-9d8d-68b3bf14823c";
    let plain_host = "192.0.2.17";
    assert_eq!(
        db.query("SELECT host($1::inet)")
            .bind(plain_host)
            .scalar::<String>()
            .await?
            .as_deref(),
        Some(plain_host)
    );
    let bounds = db
        .query("SELECT $1::cidr::text AS network, $2::numeric::text AS amount, $3::integer + 1 AS next")
        .bind("2001:db8::/64")
        .bind("9007199254740993.0100")
        .bind(6_i32)
        .select_one()
        .await?
        .expect("上下文参数应返回一行");
    assert_eq!(bounds.try_get::<String>("network")?, "2001:db8::/64");
    assert_eq!(bounds.try_get::<String>("amount")?, "9007199254740993.0100");
    assert_eq!(bounds.try_get::<i32>("next")?, 7);
    let mut tx = db.begin_transaction().await?;
    tx.query("CREATE TEMP TABLE contextual_values (id UUID, host INET, label TEXT)")
        .statement()
        .await?;
    for (host, label) in [("192.0.2.17/24", "v4"), ("2001:db8::17/64", "v6")] {
        database::query!(
            tx,
            "INSERT INTO contextual_values VALUES ({id}, {host}, {label})"
        )
        .insert()
        .await?;
    }
    let missing: Option<&str> = None;
    database::query!(
        tx,
        "INSERT INTO contextual_values VALUES ({missing}, {missing}, 'missing')"
    )
    .insert()
    .await?;
    let rows = database::query!(
        tx,
        "SELECT id::text AS id, host::text AS host, label FROM contextual_values WHERE id = {id} ORDER BY label"
    )
    .select()
    .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].try_get::<String>("id")?, id);
    assert_eq!(rows[0].try_get::<String>("host")?, "192.0.2.17/24");
    assert_eq!(rows[1].try_get::<String>("host")?, "2001:db8::17/64");
    let mut cursor = tx
        .query("SELECT label FROM contextual_values WHERE id = $1 ORDER BY label")
        .bind(id)
        .cursor();
    let mut labels = Vec::new();
    while let Some(row) = cursor.try_next().await? {
        labels.push(row.try_get::<String>("label")?);
    }
    drop(cursor);
    assert_eq!(labels, ["v4", "v6"]);
    let row = tx
        .query("SELECT id IS NULL AND host IS NULL FROM contextual_values WHERE label = 'missing'")
        .scalar::<bool>()
        .await?;
    assert_eq!(row, Some(true));
    let invalid_host = tx
        .query("SELECT $1::inet::text")
        .bind("192.0.2.17/33")
        .scalar::<String>()
        .await;
    assert!(invalid_host.is_err());
    tx.roll_back(None).await?;
    Ok(())
}

#[tokio::test]
async fn postgres_native_clients_share_one_transaction_pool_backend() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_SINGLE_BACKEND_PGBOUNCER_URL") else {
        assert!(std::env::var_os("REQUIRE_SINGLE_BACKEND_PGBOUNCER").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"connections":{
            "first":{"url":url,"pooled":true,"native_driver":true,"max_connections":1},
            "second":{"url":url,"pooled":true,"max_connections":1}
        }}),
    )]));
    let manager = DatabaseManager::new(Arc::new(config), directory.path());
    let first = manager.connection(Some("first"))?;
    let second = manager.connection(Some("second"))?;
    let mut backend = None;
    for (index, db) in [&first, &second, &first, &second].into_iter().enumerate() {
        assert!(db.uses_native_driver());
        let id = db
            .query("SELECT pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .unwrap();
        assert_eq!(*backend.get_or_insert(id), id);
        let value = index as i64;
        assert_eq!(
            db.query("SELECT $1::bigint")
                .bind(value)
                .scalar::<i64>()
                .await?,
            Some(value)
        );
        assert_eq!(
            db.query("SELECT count(*) FROM pg_prepared_statements")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
    }
    Ok(())
}

#[tokio::test]
async fn postgres_unnamed_contextual_strings_through_pgbouncer() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_SINGLE_BACKEND_PGBOUNCER_URL") else {
        assert!(std::env::var_os("REQUIRE_SINGLE_BACKEND_PGBOUNCER").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":url,"statement_cache_capacity":0,"max_connections":1
        }}}),
    )]));
    let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
    exercise_contextual_strings(&db).await?;
    assert_eq!(
        db.query("SELECT count(*) FROM pg_prepared_statements")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[tokio::test]
async fn postgres_template_string_results_follow_the_column_type() -> DatabaseResult<()> {
    #[derive(Debug, PartialEq, Eq, database::FromRow)]
    struct TextProjection {
        value: String,
    }

    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    for cache in [100, 0] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{
                "url":url,"statement_cache_capacity":cache,"max_connections":1
            }}}),
        )]));
        let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
        let mut tx = db.begin_transaction().await?;
        for sql in [
            "CREATE EXTENSION IF NOT EXISTS hstore",
            "CREATE EXTENSION IF NOT EXISTS ltree",
            "CREATE EXTENSION IF NOT EXISTS citext",
            "CREATE TYPE template_text_state AS ENUM ('ready')",
            "CREATE DOMAIN template_text_domain AS varchar(12)",
        ] {
            tx.query(openrust::db::AssertSqlSafe(sql))
                .statement()
                .await?;
        }
        for (sql, expected) in [
            ("SELECT 'Taylor'::citext", "Taylor"),
            ("SELECT 'ready'::template_text_state", "ready"),
            ("SELECT 'domain'::template_text_domain", "domain"),
            ("SELECT '<root/>'::xml", "<root/>"),
            ("SELECT '[1]'::json", "[1]"),
            ("SELECT '[1]'::jsonb", "[1]"),
            ("SELECT inet '127.0.0.1'::text", "127.0.0.1/32"),
        ] {
            let text = tx
                .query(openrust::db::AssertSqlSafe(sql))
                .scalar::<String>()
                .await
                .unwrap_or_else(|error| panic!("cache={cache}, {sql}: {error:?}"));
            assert_eq!(text.as_deref(), Some(expected), "cache={cache}, {sql}");
        }
        for sql in [
            "SELECT '127.0.0.1'::inet",
            "SELECT ARRAY[1, 2]",
            "SELECT 'a=>b'::hstore",
            "SELECT 'a.b'::ltree",
            "SELECT 12.50::numeric",
            "SELECT '9eabbda8-1975-4c32-9d8d-68b3bf14823c'::uuid",
        ] {
            let row = tx
                .query(openrust::db::AssertSqlSafe(sql))
                .select_one()
                .await?
                .unwrap();
            assert!(
                row.try_get::<Option<String>>(0usize).is_err(),
                "cache={cache}, {sql}"
            );
            assert!(
                tx.query(openrust::db::AssertSqlSafe(sql))
                    .scalar::<String>()
                    .await
                    .is_err(),
                "cache={cache}, {sql}"
            );
        }
        assert_eq!(
            tx.query("SELECT NULL::text")
                .scalar::<Option<String>>()
                .await?,
            Some(None)
        );
        assert_eq!(
            tx.query("SELECT '127.0.0.1'::inet::text AS value")
                .select_one_as::<TextProjection>()
                .await?,
            Some(TextProjection {
                value: "127.0.0.1/32".into()
            })
        );
        assert!(matches!(
            tx.query("SELECT '127.0.0.1'::inet AS value")
                .select_one_as::<TextProjection>()
                .await,
            Err(DatabaseError::ColumnDecode { column, .. }) if column == "value"
        ));
        let uuid = "9eabbda8-1975-4c32-9d8d-68b3bf14823c"
            .parse::<uuid::Uuid>()
            .unwrap();
        let query = tx.query("SELECT $1::uuid").bind(uuid);
        assert_eq!(query.scalar::<uuid::Uuid>().await?, Some(uuid));
        tx.roll_back(None).await?;
    }
    Ok(())
}

#[tokio::test]
async fn mariadb_template_reuses_the_vector_statement_for_present_and_null() -> DatabaseResult<()> {
    async fn exercise() -> DatabaseResult<()> {
        use openrust::database::Vector;

        let Ok(url) = std::env::var("TEST_MARIADB_VECTOR_URL") else {
            assert!(std::env::var_os("REQUIRE_MARIADB_VECTOR").is_none());
            return Ok(());
        };
        let directory = tempfile::tempdir().unwrap();
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{"driver":"mariadb","url":url,"max_connections":1}}}),
        )]));
        let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
        let mut tx = db.begin_transaction().await?;
        tx.query(
            "CREATE TEMPORARY TABLE template_vector (id INT PRIMARY KEY, embedding VECTOR(2) NULL)",
        )
        .statement()
        .await?;
        let embedding = Vector::from(vec![1.0, 0.25]);
        const INSERT: &str = "INSERT INTO template_vector VALUES (?, ?)";
        tx.query(INSERT)
            .bind(1_i32)
            .bind(Some(&embedding))
            .insert()
            .await?;
        const PREPARES: &str = "SHOW SESSION STATUS LIKE 'Com_stmt_prepare'";
        let before = tx
            .query(PREPARES)
            .select_one()
            .await?
            .unwrap()
            .try_get::<String>("Value")?;
        tx.query(INSERT)
            .bind(2_i32)
            .bind(None::<Vector>)
            .insert()
            .await?;
        let after = tx
            .query(PREPARES)
            .select_one()
            .await?
            .unwrap()
            .try_get::<String>("Value")?;
        assert_eq!(before, after);
        let rows = tx
            .query("SELECT embedding FROM template_vector ORDER BY id")
            .select()
            .await?;
        assert_eq!(*rows[0].try_get::<Vector>("embedding")?, [1.0, 0.25]);
        assert!(rows[1].try_get::<Option<Vector>>("embedding")?.is_none());
        tx.roll_back(None).await?;
        Ok(())
    }
    exercise().await.inspect_err(|error| {
        let mut source = std::error::Error::source(error);
        while let Some(error) = source {
            eprintln!("{error}");
            source = error.source();
        }
    })
}

#[tokio::test]
async fn sqlite_template_uses_bound_values_and_captures_the_default_connection()
-> openrust::Result<()> {
    let outside = database::query!("SELECT 1");
    let directory = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(directory.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        assert!(outside.scalar::<i64>().await.is_err());
        let data = [
            Record {
                id: 1,
                profile: Profile { note: "首库" },
            },
            Record {
                id: 2,
                profile: Profile {
                    note: "某个 ' 引号；--",
                },
            },
        ];
        use openrust::config::database::{ConnectionConfig, SqliteOptions};
        let manager = database::manager();
        assert_eq!(manager.connection_names(), ["primary", "reporting"]);
        assert_eq!(manager.default_connection_name(), "primary");
        let (primary, reporting) = tokio::join!(
            manager.using_connection("primary", async {
                tokio::task::yield_now().await;
                manager.default_connection_name()
            }),
            manager.using_connection("reporting", async {
                manager
                    .using_connection("missing", async {
                        assert!(manager.default_connection().is_err());
                    })
                    .await;
                manager.default_connection_name()
            }),
        );
        assert_eq!(primary, "primary");
        assert_eq!(reporting, "reporting");
        assert_eq!(manager.connection("reporting")?.name(), "reporting");
        assert_eq!(manager.connection(None)?.name(), "primary");
        manager.disconnect("reporting")?;
        manager.purge("reporting")?;
        let mut copied = manager.configuration("primary")?;
        assert_eq!(copied.max_connections, 1);
        let original_primary = manager.default_connection()?;
        copied.max_connections = 2;
        assert_eq!(manager.configuration("primary")?.max_connections, 1);
        manager.add_connection("primary", copied.clone())?;
        assert_eq!(
            manager
                .default_connection()?
                .configuration()
                .max_connections,
            2
        );
        assert_eq!(original_primary.configuration().max_connections, 1);
        manager.add_connection("copy", copied)?;
        assert_eq!(manager.configuration("copy")?.max_connections, 2);
        assert_eq!(
            database::connection("copy")?.driver(),
            database::Driver::Sqlite
        );
        manager.remove_connection("copy");
        assert!(manager.configuration("copy").is_err());
        manager.add_connection("invalid", ConnectionConfig::new("invalid-secret-url"))?;
        let invalid = manager.configuration("invalid")?;
        assert!(!format!("{invalid:?}").contains("invalid-secret-url"));
        assert!(database::connection("invalid").is_err());
        manager.remove_connection("invalid");
        let options = ConnectionConfig::sqlite(SqliteOptions::new());
        let first = manager.connect(options.clone())?;
        let second = manager.connect(options)?;
        first
            .query("CREATE TABLE isolated (id INTEGER)")
            .statement()
            .await?;
        second
            .query("CREATE TABLE isolated (id INTEGER)")
            .statement()
            .await?;
        first
            .query("INSERT INTO isolated VALUES (1)")
            .insert()
            .await?;
        assert_eq!(
            second
                .query("SELECT COUNT(*) FROM isolated")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        assert_eq!(manager.connection_names(), ["primary", "reporting"]);
        assert!(database::connection("on-demand").is_err());
        let memory = || ConnectionConfig::sqlite(SqliteOptions::new());
        manager.add_connection("runtime", memory())?;
        let original = database::connection("runtime")?;
        original
            .query("CREATE TABLE registry_probe (id INTEGER)")
            .statement()
            .await?;
        original
            .transaction(async |tx| {
                tx.query("INSERT INTO registry_probe VALUES (3)")
                    .insert()
                    .await?;
                manager.purge(Some("runtime"))?;
                let fresh = database::connection("runtime")?;
                assert_eq!(
                    fresh
                        .query("SELECT id FROM registry_probe")
                        .scalar::<i64>()
                        .await?,
                    Some(3)
                );
                Ok(())
            })
            .await?;
        let purged = database::connection("runtime")?;
        original.set_record_modification_state(true);
        assert!(purged.has_modified_records());
        purged
            .query("CREATE TABLE registry_probe (id INTEGER)")
            .statement()
            .await?;
        assert_eq!(
            original
                .query("SELECT id FROM registry_probe")
                .scalar::<i64>()
                .await?,
            Some(3)
        );
        original
            .query("DELETE FROM registry_probe")
            .delete()
            .await?;
        original
            .transaction(async |_| {
                manager.add_connection("runtime", memory())?;
                database::connection("runtime")?
                    .query("INSERT INTO registry_probe VALUES (7)")
                    .insert()
                    .await?;
                Ok(())
            })
            .await?;
        let replacement = database::connection("runtime")?;
        replacement
            .query("CREATE TABLE registry_probe (id INTEGER)")
            .statement()
            .await?;
        assert_eq!(
            original
                .query("SELECT id FROM registry_probe")
                .scalar::<i64>()
                .await?,
            Some(7)
        );
        replacement
            .transaction(async |_| {
                manager.remove_connection("runtime");
                assert!(database::connection("runtime").is_err());
                manager.add_connection("runtime", memory())?;
                database::connection("runtime")?
                    .query("CREATE TABLE registry_probe (id INTEGER)")
                    .statement()
                    .await?;
                Ok(())
            })
            .await?;
        manager.remove_connection("runtime");
        assert_eq!(manager.connection_names(), ["primary", "reporting"]);
        assert_eq!(
            replacement
                .query("SELECT COUNT(*) FROM registry_probe")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        let base = database::default_connection()?;
        assert_eq!(base.driver(), database::Driver::Sqlite);
        exercise_query_contract(&base).await?;
        database::query!("CREATE TABLE template_records (id BIGINT PRIMARY KEY, note TEXT)")
            .statement()
            .await?;
        assert_eq!(
            database::query!(
                base,
                "INSERT INTO template_records VALUES {...data(id, profile.note)}"
            )
            .insert()
            .await?
            .rows_affected(),
            2
        );
        let (sent, mut received) = tokio::sync::oneshot::channel();
        let mut notification = database::transaction(async move |tx| {
            assert_eq!(tx.driver(), database::Driver::Sqlite);
            database::after_commit(move || async move {
                sent.send(()).unwrap();
                Ok(())
            })
            .await?;
            let result: openrust::Result<()> =
                database::transaction_with_attempts(2, async |inner| {
                    assert_eq!(inner.level(), 2);
                    inner.query("DELETE FROM template_records").delete().await?;
                    assert_eq!(load_note(1).await?, None);
                    Err(DatabaseError::InvalidQuery("取消本层修改").into())
                })
                .await;
            assert!(matches!(
                result.unwrap_err().downcast_ref::<DatabaseError>(),
                Some(DatabaseError::InvalidQuery("取消本层修改"))
            ));
            assert_eq!(load_note(1).await?.as_deref(), Some("首库"));
            assert!(matches!(
                received.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            ));
            Ok(received)
        })
        .await?;
        notification.try_recv().unwrap();
        let mut manual = base.begin().await?;
        let (sent, mut discarded) = tokio::sync::oneshot::channel();
        manual
            .scope(async move |tx| {
                tx.query("DELETE FROM template_records").delete().await?;
                assert_eq!(load_note(1).await?, None);
                let aliased = tx.table("template_records AS destination");
                let row = database::Values::new()
                    .set("id", 71_i64)
                    .set("note", "original");
                assert_eq!(aliased.insert_get_id(row.clone(), "id").await?, 71);
                let preserve =
                    database::Values::new().set("note", database::col("destination.note"));
                assert_eq!(
                    aliased
                        .upsert(row.set("note", "ignored"), ["id"], preserve)
                        .await?,
                    1
                );
                assert_eq!(
                    aliased
                        .value::<String>("destination.note")
                        .await?
                        .as_deref(),
                    Some("original")
                );
                let records = tx.table("template_records");
                assert_eq!(records.delete().await?, 1);
                struct NoteBatch(Vec<(i64, &'static str)>);
                impl database::IntoRows for NoteBatch {
                    fn into_rows(self) -> Vec<database::Values> {
                        self.0
                            .into_iter()
                            .map(|(id, note)| {
                                database::Values::new().set("id", id).set("note", note)
                            })
                            .collect()
                    }
                }
                assert_eq!(records.insert(NoteBatch(vec![(61, "old")])).await?, 1);
                assert_eq!(
                    records
                        .insert_or_ignore(NoteBatch(vec![(61, "duplicate")]))
                        .await?,
                    0
                );
                let batch = NoteBatch(vec![(61, "updated"), (62, "inserted")]);
                assert_eq!(records.upsert(batch, ["id"], ["note"]).await?, 2);
                assert_eq!(
                    records.upsert(NoteBatch(vec![]), ["id"], ["note"]).await?,
                    0
                );
                assert_eq!(
                    records.min::<String>("note").await?.as_deref(),
                    Some("inserted")
                );
                assert_eq!(
                    records.max::<String>("note").await?.as_deref(),
                    Some("updated")
                );
                assert_eq!(records.delete().await?, 2);
                let named = database::Values::new()
                    .set("id", 81_i64)
                    .set("note", "named");
                assert_eq!(records.insert_get_id(named, "id").await?, 81);
                let source = || {
                    records
                        .subquery("template_records")
                        .select([database::col("id") + 1_i64, database::col("note")])
                        .filter(database::col("id").eq(81_i64))
                };
                assert!(records.insert_using(["*"], source()).await.is_err());
                assert!(
                    records
                        .insert_using(["id", "note->path"], source())
                        .await
                        .is_err()
                );
                assert_eq!(
                    records
                        .insert_using(["template_records.id", "note"], source())
                        .await?,
                    1
                );
                let changed = database::Values::new()
                    .set("id", 82_i64)
                    .set("note", "changed");
                assert_eq!(records.upsert(changed, ["id"], ["note"]).await?, 1);
                assert_eq!(
                    records.min::<String>("note").await?.as_deref(),
                    Some("changed")
                );
                assert_eq!(records.max::<i64>("id").await?, Some(82));
                assert_eq!(records.delete().await?, 2);
                for id in [31_i64, 32] {
                    records
                        .update_or_insert(
                            database::Values::new().set("id", id).set("note", "old"),
                            database::Values::new().set("note", "shared"),
                        )
                        .await?;
                }
                let matching = database::Values::new().set("note", "shared");
                records
                    .update_or_insert(matching.clone(), database::Values::new())
                    .await?;
                records
                    .update_or_insert(matching, database::Values::new().set("note", "both"))
                    .await?;
                assert_eq!(records.pluck::<String>("note").await?, ["both", "both"]);
                assert_eq!(records.delete().await?, 2);
                let first = database::Values::new().set("id", 11_i64).set("note", "a");
                let second = database::Values::new().set("note", "b").set("id", 12_i64);
                assert_eq!(records.insert(Vec::<database::Values>::new()).await?, 0);
                assert!(
                    records
                        .insert([first.clone(), database::Values::new().set("id", 12_i64)])
                        .await
                        .is_err()
                );
                assert_eq!(records.insert([first.clone(), second.clone()]).await?, 2);
                assert_eq!(records.insert_or_ignore(first).await?, 0);
                assert_eq!(records.insert_or_ignore(vec![second]).await?, 0);
                assert_eq!(
                    records
                        .order_by_column("id", "asc")
                        .pluck::<String>("note")
                        .await?,
                    ["a", "b"]
                );
                let ids = tx
                    .table("template_records")
                    .select(["id"])
                    .order_by_column("id", "asc");
                assert_eq!(ids.min::<i64>("id").await?, Some(11));
                assert_eq!(ids.max::<i64>("id").await?, Some(12));
                assert_eq!(ids.sum::<i64>("id").await?, Some(23));
                assert_eq!(ids.avg("id").await?, Some(11.5));
                let expected = vec![vec![11_i64], vec![12_i64]];
                assert_eq!(ids.chunk::<i64>(1).try_collect::<Vec<_>>().await?, expected);
                assert_eq!(
                    ids.chunk_by_id::<i64>(1, "id")
                        .try_collect::<Vec<_>>()
                        .await?,
                    expected
                );
                let numbered = ids.paginate::<i64>(1).page(2).await?;
                assert_eq!(numbered.total(), 2);
                assert_eq!(numbered.items(), &[12]);
                assert_eq!(ids.simple_paginate::<i64>(1).page(2).await?.items(), &[12]);
                assert_eq!(ids.cursor_paginate::<i64>(1).await?.items(), &[11]);
                assert_eq!(ids.offset(1).limit(1).sum::<i64>("id").await?, Some(12));
                let joined = tx
                    .table("template_records as a")
                    .cross_join("template_records as b")
                    .select(["a.*", "b.*"])
                    .order_by_column("a.id", "asc")
                    .order_by_column("b.id", "desc")
                    .limit(1);
                assert_eq!(joined.sum::<i64>("b.id").await?, Some(12));
                assert_eq!(joined.sum::<i64>("a.id").await?, Some(11));
                let empty = tx.table("template_records").limit(0);
                assert_eq!(empty.sum::<i64>("id").await?, None);
                assert_eq!(empty.avg("id").await?, None);
                let grouped = tx.table("template_records").group_by(["id"]);
                assert!(matches!(
                    grouped.max::<i64>("id").await.unwrap_err().original(),
                    DatabaseError::InvalidQuery("分组查询请选择聚合表达式并读取各组")
                ));
                assert_eq!(grouped.count().await?, 2);
                let edits = tx
                    .table("template_records")
                    .filter(database::col("id").gt(10_i64));
                assert!(edits.update(database::Values::new()).await.is_err());
                assert_eq!(
                    edits
                        .update(database::Values::new().set("note", "edited"))
                        .await?,
                    2
                );
                assert_eq!(edits.increment("id", database::col("id")).await?, 2);
                assert_eq!(edits.decrement("id", 5_i64).await?, 2);
                assert_eq!(edits.sum::<i64>("id").await?, Some(36));
                assert!(edits.truncate().await.is_err());
                assert_eq!(edits.delete().await?, 2);
                assert!(!edits.exists().await?);
                tx.after_commit(move || async move {
                    sent.send(()).unwrap();
                    Ok(())
                })
                .await
            })
            .await?;
        manual.roll_back(None).await?;
        assert!(load_note(1).await?.is_some());
        assert!(matches!(
            discarded.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Closed)
        ));
        assert!(matches!(
            manual.after_commit(|| async { Ok(()) }).await,
            Err(DatabaseError::TransactionClosed)
        ));
        assert!(matches!(
            base.transaction_with_attempts(0, async |_| Ok(())).await,
            Err(DatabaseError::InvalidTransactionAttempts)
        ));
        let reporting = database::connection("reporting")?;
        let branch = || {
            database::table("template_records")
                .select(["id"])
                .filter(database::col("id").eq(1_i64))
        };
        assert_eq!(
            database::union([branch(), branch()]).get::<i64>().await?,
            [1]
        );
        assert_eq!(
            database::union_all([branch(), branch()])
                .get::<i64>()
                .await?,
            [1, 1]
        );
        let renamed = database::union_all([
            database::table("template_records as a")
                .select([database::col("a.id").alias("record_key")])
                .filter(database::col("a.id").eq(1_i64)),
            database::table("template_records as b")
                .select(["b.id"])
                .filter(database::col("b.id").eq(1_i64)),
        ]);
        assert_eq!(renamed.sum::<i64>("b.id").await?, Some(2));
        let window = renamed.order_by_column("b.id", "desc").limit(1);
        assert_eq!(window.sum::<i64>("b.id").await?, Some(1));
        let empty = std::iter::empty::<database::Builder<'static>>();
        assert!(
            database::union([branch(), branch()])
                .skip_locked()
                .to_sql()
                .is_err()
        );
        assert_eq!(
            branch().shared_lock().no_wait().to_sql()?.text(),
            branch().to_sql()?.text()
        );
        assert!(database::union(empty).get::<i64>().await.is_err());
        database::query!(
            reporting,
            "CREATE TABLE template_records (id BIGINT PRIMARY KEY, note TEXT)"
        )
        .statement()
        .await?;
        let row = (1_i64, "报表");
        database::query!(
            reporting,
            "INSERT INTO template_records VALUES ({row.0}, {row.1})"
        )
        .insert()
        .await?;

        let capture = database::query!("SELECT note FROM template_records WHERE id = 1");
        Db::using_connection("reporting", async {
            assert_eq!(capture.scalar::<String>().await?.as_deref(), Some("首库"));
            assert_eq!(load_note(1).await?.as_deref(), Some("报表"));
            Ok(())
        })
        .await?;

        let ids = [1_i64, 2];
        let entries = database::query!(
            "SELECT id, note FROM template_records WHERE id IN ({...ids}) ORDER BY id"
        )
        .select_as::<Note>()
        .await?;
        assert_eq!(
            entries[1],
            Note {
                id: 2,
                text: data[1].profile.note.into()
            }
        );
        let empty: [i64; 0] = [];
        assert!(matches!(
            database::query!("DELETE FROM template_records WHERE id IN ({...empty})")
                .delete()
                .await,
            Err(DatabaseError::Encode { .. })
        ));
        assert_eq!(
            database::query!("SELECT COUNT(*) FROM template_records")
                .scalar::<i64>()
                .await?,
            Some(2)
        );
        assert_eq!(
            database::query!("SELECT '{{literal}}' /* {{comment}} */")
                .scalar::<String>()
                .await?
                .as_deref(),
            Some("{literal}")
        );
        let none: Option<i64> = None;
        assert_eq!(
            database::query!("SELECT {none}")
                .scalar::<Option<i64>>()
                .await?,
            Some(None)
        );
        let out_of_range = 128_i64;
        assert!(
            database::query!("SELECT {out_of_range}")
                .scalar::<i8>()
                .await
                .is_err()
        );
        let payload = database::Json(Preference { enabled: true });
        let null = json!(null);
        let result =
            database::query!("SELECT {payload} AS settings, {null} AS json_null, NULL AS sql_null")
                .select_one_as::<Preferences>()
                .await?;
        assert_eq!(
            result,
            Some(Preferences {
                value: payload.0,
                json_null: None,
                sql_null: None
            })
        );
        Ok(())
    })
    .await
}

fn manager(path: &Path, url: &str) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default": "main", "connections": {"main": {"url": url, "max_connections": 1}}}),
        )]))),
        path,
    )
}

#[tokio::test]
async fn binary_schema_defaults_round_trip_through_create_and_alter() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let url = std::env::var("TEST_DATABASE_PRECISION_URL").unwrap_or_else(|_| {
        assert!(std::env::var_os("REQUIRE_DATABASE_PRECISION").is_none());
        "sqlite::memory:".into()
    });
    let db = manager(directory.path(), &url).connection(None)?;
    let mut schema = db.get_schema_builder();
    let initial = [0_u8, 39, 92, 255];
    let added = [255_u8, 0, 92, 39];
    schema
        .create("binary_default_probe", |table| {
            table.big_integer("id");
            table
                .binary("payload")
                .default(database::Value::Bytes(initial.to_vec()));
            table
                .binary_with("bounded", 4, false)
                .default(database::Value::Bytes(initial.to_vec()));
        })
        .await?;
    db.query("INSERT INTO binary_default_probe (id) VALUES (1)")
        .statement()
        .await?;
    schema
        .table("binary_default_probe", |table| {
            table
                .binary("added")
                .default(database::Value::Bytes(added.to_vec()));
        })
        .await?;
    db.query("INSERT INTO binary_default_probe (id) VALUES (2)")
        .statement()
        .await?;
    let rows = db
        .query("SELECT payload, bounded, added FROM binary_default_probe ORDER BY id")
        .select()
        .await?;
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row.try_get::<Vec<u8>>("payload")?, initial);
        assert_eq!(row.try_get::<Vec<u8>>("bounded")?, initial);
        assert_eq!(row.try_get::<Vec<u8>>("added")?, added);
    }
    schema.drop("binary_default_probe").await
}

#[tokio::test]
async fn sqlite_sql_models_save_on_the_query_connection() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(directory.path().to_path_buf())
        .with_config(settings)
        .create();
    app.boot().await.unwrap();
    app.scope(async {
        let primary = Db::connection(None)?;
        primary
            .query("CREATE TABLE template_model_notes (id BIGINT PRIMARY KEY, note TEXT)")
            .statement()
            .await?;
        primary
            .query("INSERT INTO template_model_notes VALUES (1, 'primary')")
            .insert()
            .await?;
        let reporting = Db::connection(Some("reporting"))?;
        Box::pin(exercise_model_rows(&reporting)).await?;
        Box::pin(exercise_model_returning(&reporting)).await?;
        let original = load_model_note(&primary, 1).await?.unwrap();
        assert_eq!(original.text.as_deref(), Some("primary"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn postgres_sql_models_read_and_return_with_their_connection() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let connection = manager(directory.path(), &url).connection(None)?;
    Box::pin(exercise_model_rows(&connection)).await?;
    Box::pin(exercise_model_returning(&connection)).await
}

#[tokio::test]
async fn mysql_sql_models_save_on_the_query_connection() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let connection = manager(directory.path(), &url).connection(None)?;
    Box::pin(exercise_model_rows(&connection)).await
}

#[tokio::test]
async fn postgres_template_numbering_retains_native_arrays_and_joins_transactions()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let db = manager(directory.path(), &url).connection(None)?;
    assert!(db.uses_native_driver());
    exercise_query_contract(&db).await?;
    let partial: Row = db
        .query("SELECT 1 AS ok, ARRAY[1,2] AS unsupported")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(partial.column_names(), ["ok", "unsupported"]);
    assert_eq!(partial.try_get::<i32>("ok")?, 1);
    assert!(partial.columns().is_err());
    assert_eq!(partial.get("ok"), Some(&1.into()));
    assert!(partial.try_get::<String>("unsupported").is_err());
    let tags = vec!["value".to_owned(), "needs ' escaping".to_owned()];
    let array = database::PgTextArray(&tags);
    let id = 5_i64;
    let query: database::Query<'_> = database::query!(
        db,
        "SELECT {array}::text[] AS tags, {id}::bigint + {id} AS repeated"
    );
    let row = query.select_one().await?.unwrap();
    assert_eq!(row.try_get::<Vec<String>>("tags")?, tags);
    assert_eq!(row.try_get::<i64>("repeated")?, 10);
    let mut tx = db.begin_transaction().await?;
    database::query!(
        tx,
        "CREATE TEMP TABLE numbered_records (id BIGINT PRIMARY KEY, note TEXT) ON COMMIT DROP"
    )
    .statement()
    .await?;
    let rows = [(1_i64, "a"), (3_i64, "b")];
    let tail = (5_i64, "c");
    assert_eq!(
        database::query!(
            tx,
            "INSERT INTO numbered_records VALUES {...rows(0, 1)}, ({tail.0}, {tail.1})"
        )
        .insert()
        .await?
        .rows_affected(),
        3
    );
    let returned = database::query!(tx, "SELECT id, note FROM numbered_records WHERE id = {id}")
        .select_one_as::<Note>()
        .await?;
    assert_eq!(
        returned,
        Some(Note {
            id,
            text: "c".into()
        })
    );
    let unsigned = u64::MAX;
    assert!(
        database::query!(tx, "SELECT {unsigned}")
            .scalar::<u64>()
            .await
            .is_err()
    );
    assert_eq!(
        database::query!(tx, "SELECT COUNT(*) FROM numbered_records")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    tx.commit().await
}

#[tokio::test]
async fn mysql_template_preserves_binary_and_unsigned_bindings() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let connection = manager(directory.path(), &url).connection(None)?;
    exercise_query_contract(&connection).await?;
    let data = [0_u8, 0xff, 0x80, 7];
    let row = database::query!(connection, "SELECT CAST({data} AS BINARY) AS data")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(row.try_get::<Vec<u8>>("data")?, data);
    let unsigned = u64::MAX;
    assert_eq!(
        database::query!(connection, "SELECT CAST({unsigned} AS UNSIGNED)")
            .scalar::<u64>()
            .await?,
        Some(unsigned)
    );
    Ok(())
}
