use std::{collections::BTreeMap, path::Path, sync::Arc};

use futures_util::TryStreamExt as _;
use openrust::{
    config::{ConfigError, Environment, Repository},
    database::{
        self, Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, Query, QueryResult,
        ResultSet, Row,
        sqlx::{Postgres, Row as _},
    },
    foundation::Application,
    model::{Model, model},
    numeric::Decimal,
};
use serde_json::{Value, json};

async fn exercise_query_contract(connection: &Connection) -> DatabaseResult<()> {
    let mut tx = connection.begin_transaction().await?;
    let (schema, insert, generated) = match connection.get_driver_name() {
        "sqlite" => (
            "CREATE TEMP TABLE unified_query_probe (id INTEGER PRIMARY KEY, note TEXT)",
            "INSERT INTO unified_query_probe (note) VALUES (?)",
            Some(1),
        ),
        "mysql" => (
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
    let result: QueryResult = tx.query(insert).bind("writer").insert().await?;
    assert_eq!(result.rows_affected(), 1);
    assert_eq!(result.last_insert_id()?, generated);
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
    assert!(
        tx.query("SELECT missing FROM unified_query_probe")
            .select()
            .await
            .is_err()
    );
    tx.roll_back(None).await?;
    assert_eq!(connection.query("SELECT 1").scalar::<i64>().await?, Some(1));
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
            for (cache, emulate) in [(100, false), (100, true), (0, false)] {
                configs.push(json!({
                    "url":url,
                    "statement_cache_capacity":cache,
                    "emulate_prepares":emulate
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
    for native in [false, true] {
        exercise_postgres_schema_change(&url, native).await?;
    }
    Ok(())
}

async fn exercise_postgres_schema_change(url: &str, native: bool) -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"reader","connections":{
            "reader":{"url":url,"max_connections":1,"statement_cache_capacity":100,"native_driver":native},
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
    for native in [false, true] {
        exercise_postgres_server_deallocation(&url, native).await?;
    }
    Ok(())
}

async fn exercise_postgres_server_deallocation(url: &str, native: bool) -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let config = Arc::new(Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":url, "max_connections":1, "statement_cache_capacity":100, "native_driver":native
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
    match error {
        DatabaseError::Driver {
            source: sqlx::Error::Database(server),
            ..
        } if !native => {
            assert_eq!(server.code().as_deref(), Some("26000"));
        }
        DatabaseError::Postgres { source, .. } if native => {
            assert_eq!(source.code().map(|code| code.code()), Some("26000"));
        }
        error => panic!("预期 PostgreSQL 返回已释放语句错误，实际为 {error:?}"),
    }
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
    for (options, cached, sqlx) in [
        ("", 1, false),
        ("pooled=true", 0, false),
        ("pooled=true&statement_cache_capacity=3", 1, false),
        ("pooled=true&native_driver=true", 1, false),
        ("pooled=true&native_driver=false", 0, true),
        ("native_driver=false", 1, true),
        ("emulate_prepares=true", 0, true),
        ("emulate_prepares=false", 1, false),
        ("native_driver=true", 1, false),
        ("statement_cache_capacity=0", 0, false),
        ("statement_cache_capacity=0&emulate_prepares=true", 0, true),
    ] {
        let db = connection(options)?;
        assert_eq!(
            db.typed::<database::sqlx::Postgres>().is_ok(),
            sqlx,
            "{options}"
        );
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
        connection("native_driver=true&emulate_prepares=true"),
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
    for (cache, emulate) in [(100, false), (0, false), (0, true)] {
        let config = Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"main","connections":{"main":{
                "url":url,"statement_cache_capacity":cache,"emulate_prepares":emulate,
                "max_connections":1
            }}}),
        )]));
        let db = DatabaseManager::new(Arc::new(config), directory.path()).connection(None)?;
        exercise_contextual_strings(&db).await?;
        if emulate {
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
async fn postgres_emulated_contextual_strings_through_pgbouncer() -> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_EMULATED_PGBOUNCER_URL") else {
        assert!(std::env::var_os("REQUIRE_EMULATED_PGBOUNCER").is_none());
        return Ok(());
    };
    let directory = tempfile::tempdir().unwrap();
    let config = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default":"main","connections":{"main":{
            "url":url,"emulate_prepares":true,"max_connections":1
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
            tx.query(sqlx::AssertSqlSafe(sql)).statement().await?;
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
                .query(sqlx::AssertSqlSafe(sql))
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
                .query(sqlx::AssertSqlSafe(sql))
                .select_one()
                .await?
                .unwrap();
            assert!(
                row.try_get::<Option<String>>(0usize).is_err(),
                "cache={cache}, {sql}"
            );
            assert!(
                tx.query(sqlx::AssertSqlSafe(sql))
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
-> DatabaseResult<()> {
    let outside = database::query!("SELECT 1");
    let directory = tempfile::tempdir().unwrap();
    let mut app = Application::configure(directory.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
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
        let base = Db::connection(None)?;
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
        let reporting = Db::connection(Some("reporting"))?;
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
            Err(DatabaseError::Driver {
                source: database::sqlx::Error::Encode(_),
                ..
            })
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
async fn sqlite_sql_models_save_on_the_query_connection() -> DatabaseResult<()> {
    let directory = tempfile::tempdir().unwrap();
    let mut app = Application::configure(directory.path().to_path_buf())
        .with_config(settings)
        .create()
        .unwrap();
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
    let mut url = url::Url::parse(&url).unwrap();
    url.query_pairs_mut().append_pair("native_driver", "false");
    let db = manager(directory.path(), url.as_str()).connection(None)?;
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
    let native = db.typed::<Postgres>()?;
    let tags = vec!["value".to_owned(), "needs ' escaping".to_owned()];
    let id = 5_i64;
    let row = database::query!(
        native,
        "SELECT {tags}::text[] AS tags, {id}::bigint + {id} AS repeated"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<Vec<String>, _>("tags").unwrap(), tags);
    assert_eq!(row.try_get::<i64, _>("repeated").unwrap(), 10);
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
