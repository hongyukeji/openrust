use std::{collections::BTreeMap, path::Path, sync::Arc};

use openrust::{
    config::Repository,
    database::{
        Connection, DatabaseError, DatabaseManager, DatabaseResult, Row, Value,
        query::{Conditions, UpdateValue, col},
        raw,
        sqlx::AssertSqlSafe,
    },
};
use serde_json::json;

fn manager(root: &Path, connection: serde_json::Value) -> DatabaseManager {
    DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default": "main", "connections": {"main": connection}}),
        )]))),
        root,
    )
}

pub async fn selected_scores(
    connection: &Connection,
    factor: i64,
    states: &[&str],
) -> DatabaseResult<Vec<Row>> {
    connection
        .table("raw_orders")
        .select([col("id"), raw!("score * {factor}").alias("scaled")])
        .filter(raw!("status in ({...states})"))
        .order_by_column(raw!("score * {factor}"), "desc")
        .get()
        .await
}

async fn verify_query_builder(connection: &Connection) -> DatabaseResult<()> {
    connection.statement(
        "CREATE TABLE raw_orders (id BIGINT PRIMARY KEY, score BIGINT NOT NULL, status VARCHAR(32) NOT NULL)",
        &[],
    ).await?;
    connection
        .statement(
            "INSERT INTO raw_orders VALUES (1, 4, 'closed'), (2, 9, 'open'), (3, 7, 'paid')",
            &[],
        )
        .await?;
    let states = ["open", "paid", "value with ' and --"];
    let rows = selected_scores(connection, 3, &states).await?;
    assert_eq!(
        rows.iter()
            .map(|row| row.get("scaled").cloned())
            .collect::<Vec<_>>(),
        [Some(27_i64.into()), Some(21_i64.into())]
    );

    let wanted = 7_i64;
    let excluded = "closed";
    let mut conditions = Conditions::from(raw!("score > 1000"));
    conditions |= raw!("score = {wanted}");
    let query = connection
        .table("raw_orders")
        .filter((conditions | raw!("score = 9")) & !raw!("status = {excluded}"));
    assert_eq!(query.count_column("*").await?, 2);

    let none: [&str; 0] = [];
    let mut invalid = connection
        .table("raw_orders")
        .filter(raw!("status in ({...none})"));
    assert!(matches!(
        invalid.to_sql(),
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(matches!(
        invalid.get().await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    let adjustment = 5_i64;
    let mut values = BTreeMap::new();
    values.insert(
        "score".into(),
        UpdateValue::from(raw!("score + {adjustment}")),
    );
    assert_eq!(
        connection
            .table("raw_orders")
            .filter(col("id").eq(1))
            .update_with(values)
            .await?,
        1
    );
    assert_eq!(
        connection
            .table("raw_orders")
            .filter(col("id").eq(1))
            .value("score")
            .await?,
        Value::Integer(9)
    );
    connection.get_schema_builder().drop("raw_orders").await?;
    Ok(())
}

#[tokio::test]
async fn sqlite_raw_templates_compose_with_queries_and_schema() -> DatabaseResult<()> {
    let root = tempfile::tempdir().unwrap();
    let db = manager(
        root.path(),
        json!({"driver":"sqlite","database":":memory:"}),
    )
    .connection(None)?;
    verify_query_builder(&db).await?;
    let mut schema = db.get_schema_builder();
    schema
        .create("raw_defaults", |table| {
            table.integer("id");
            table.integer("score").default(raw!("(2 + 3)"));
        })
        .await?;
    db.statement("INSERT INTO raw_defaults (id) VALUES (1)", &[])
        .await?;
    assert_eq!(db.table("raw_defaults").value("score").await?, 5_i64.into());
    let captured = 99_i64;
    assert!(matches!(
        schema
            .create("invalid_raw_default", |table| {
                table.integer("score").default(raw!("{captured}"));
            })
            .await,
        Err(DatabaseError::InvalidSchema(_))
    ));
    Ok(())
}

#[tokio::test]
async fn mysql_raw_templates_compose_projection_filters_ordering_and_writes() -> DatabaseResult<()>
{
    let Ok(url) = std::env::var("TEST_TYPED_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let db = manager(root.path(), json!({"url":url})).connection(None)?;
    verify_query_builder(&db).await
}

#[tokio::test]
async fn postgres_raw_keeps_native_json_operators_between_bound_expressions() -> DatabaseResult<()>
{
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    for emulate in [false, true] {
        let db =
            manager(root.path(), json!({"url":url,"emulate_prepares":emulate})).connection(None)?;
        verify_query_builder(&db).await?;
        db.statement(
            "CREATE TABLE raw_json (id BIGINT, tags JSONB, score BIGINT)",
            &[],
        )
        .await?;
        db.statement(
            r#"INSERT INTO raw_json VALUES (1, '{"gift": true}', 6), (2, '{"other": true}', 9)"#,
            &[],
        )
        .await?;
        let factor = 5_i64;
        let minimum = 20_i64;
        let id = 1_i64;
        let operator = || raw!(AssertSqlSafe("tags ? 'gift'"));
        let mut query = db
            .table("raw_json")
            .select([
                operator().alias("gift"),
                raw!("score * {factor}").alias("scaled"),
            ])
            .filter(col("id").eq(id))
            .filter(raw!("score * {factor} > {minimum}"))
            .filter(operator());
        assert_eq!(
            query.get_bindings()?,
            [factor.into(), id.into(), factor.into(), minimum.into()]
        );
        let diagnostic = query.to_raw_sql()?;
        assert!(diagnostic.contains("tags ? 'gift'"));
        assert!(!diagnostic.contains("tags ?? 'gift'"));
        assert!(diagnostic.contains("score * 5 > 20"));
        let rows = query.get().await?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("gift"), Some(&Value::Bool(true)));
        assert_eq!(rows[0].get("scaled"), Some(&Value::Integer(30)));
        assert_eq!(
            db.table("raw_json")
                .filter(operator())
                .count_column("*")
                .await?,
            1
        );
        db.get_schema_builder().drop("raw_json").await?;
    }
    Ok(())
}
