use std::{collections::BTreeMap, path::Path, sync::Arc};

use futures_util::TryStreamExt as _;
use openrust::db::AssertSqlSafe;
use openrust::{
    config::Repository,
    database::{
        Connection, DatabaseError, DatabaseManager, DatabaseResult, Db, Row, Value,
        eloquent::{Builder, Model},
        events::{QueryBindings, QueryRole},
        query::{Conditions, UpdateValue, col},
        raw,
    },
};
use serde_json::json;

#[openrust::model::model(table = "raw_orders")]
struct RawOrder {
    id: i64,
    score: i64,
    status: String,
}

#[derive(openrust::database::FromRow)]
struct PageLabel {
    title: String,
}

#[derive(openrust::database::FromRow)]
struct CursorScore {
    id: i64,
    score: i64,
}

#[openrust::model::model(table = "raw_route")]
struct RoutedCursor {
    id: i64,
    score: i64,
    #[has_many(foreign_key = "id")]
    entries: openrust::model::HasMany<RoutedEntry>,
}

#[openrust::model::model(table = "raw_route")]
struct RoutedEntry {
    id: i64,
    score: i64,
}

struct AcceptedId(i64);

impl openrust::database::FromRow for AcceptedId {
    fn from_row(row: &openrust::database::Row) -> DatabaseResult<Self> {
        let id = row.try_get("id")?;
        if id == 2 {
            return Err(DatabaseError::InvalidQuery("查询解码拒绝第二行"));
        }
        Ok(Self(id))
    }
}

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
        .get_rows()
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
    verify_native_chunks(connection).await?;
    verify_native_reads(connection).await?;
    let states = ["open", "paid", "value with ' and --"];
    let rows = selected_scores(connection, 3, &states).await?;
    assert_eq!(
        rows.iter()
            .map(|row| row.get("scaled").cloned())
            .collect::<Vec<_>>(),
        [Some(27_i64.into()), Some(21_i64.into())]
    );

    let factor = 3_i64;
    let selected = connection
        .table("raw_orders")
        .select([raw!("score * {factor}").alias("scaled")])
        .filter(raw!("status in ({...states})"))
        .before_query(|query| Ok(query.order_by("score")))
        .into_query()
        .retry_on_lost_connection()
        .select()
        .await?;
    assert_eq!(
        selected
            .iter()
            .map(|row| row.try_get::<i64>("scaled"))
            .collect::<DatabaseResult<Vec<_>>>()?,
        [21, 27]
    );
    let scoped = RawOrder::query_on(connection)
        .from("raw_orders as scoped_orders")
        .select([RawOrder::id.expr()])
        .filter(RawOrder::score.gt(5_i64))
        .with_global_scope("open", |builder: &mut Builder<'_, RawOrder>| {
            builder.r#where("status", "=", "open");
            Ok(())
        })?
        .into_query()
        .select()
        .await?;
    assert_eq!(
        scoped
            .iter()
            .map(|row| row.try_get::<i64>("id"))
            .collect::<DatabaseResult<Vec<_>>>()?,
        [2]
    );
    let failed_scope = RawOrder::query_on(connection)
        .with_global_scope("invalid", |_: &mut Builder<'_, RawOrder>| {
            Err(DatabaseError::InvalidQuery("测试作用域无效"))
        })?
        .into_query();
    assert!(
        matches!(failed_scope.select().await, Err(DatabaseError::InvalidQuery(message)) if message == "测试作用域无效")
    );

    let remaining = || {
        connection
            .table("raw_orders")
            .select(["id"])
            .filter(col("id").gt(1))
            .where_raw("score > ?", Vec::new())
            .into_query()
    };
    connection.enable_query_log();
    assert_eq!(remaining().bind(8_i64).scalar::<i64>().await?, Some(2));
    assert_eq!(
        remaining().bind_visible(8_i64).scalar::<i64>().await?,
        Some(2)
    );
    let log = connection.get_query_log();
    let [hidden, visible] = &log[log.len() - 2..] else {
        unreachable!()
    };
    assert!(matches!(&hidden.bindings, QueryBindings::Typed(values)
        if values.len() == 2 && values.iter().all(|value| value.value.is_none())));
    assert!(matches!(&visible.bindings, QueryBindings::Typed(values)
        if values.len() == 2 && values[0].value.is_none() && values[1].value.is_some()));
    let mut transaction = connection.begin_transaction().await?;
    transaction
        .update("UPDATE raw_orders SET score = 15 WHERE id = 1", &[])
        .await?;
    let mut rows = transaction
        .table("raw_orders")
        .select(["score"])
        .filter(col("id").eq(1))
        .into_query()
        .cursor();
    assert_eq!(rows.try_next().await?.unwrap().try_get::<i64>(0_usize)?, 15);
    assert!(rows.try_next().await?.is_none());
    drop(rows);
    transaction.roll_back(None).await?;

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
        invalid.get_rows().await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(matches!(
        connection
            .table("raw_orders")
            .filter(raw!("status in ({...none})"))
            .into_query()
            .select()
            .await,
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
            .value_untyped("score")
            .await?,
        Value::Integer(9)
    );
    connection.get_schema_builder().drop("raw_orders").await?;
    Ok(())
}

async fn verify_native_reads(connection: &Connection) -> DatabaseResult<()> {
    let query = connection
        .table("raw_orders")
        .select(["id", "score"])
        .order_by("id");
    let rows = query.get::<CursorScore>().await?;
    assert_eq!(
        rows.into_iter()
            .map(|row| (row.id, row.score))
            .collect::<Vec<_>>(),
        [(1, 4), (2, 9), (3, 7)]
    );
    assert_eq!(query.first::<CursorScore>().await?.unwrap().score, 4);
    assert_eq!(query.first::<AcceptedId>().await?.unwrap().0, 1);
    assert!(matches!(
        query.get::<AcceptedId>().await,
        Err(DatabaseError::InvalidQuery("查询解码拒绝第二行"))
    ));
    let mut first = query.cursor::<CursorScore>();
    let row = first.try_next().await?.unwrap();
    assert_eq!((row.id, row.score), (1, 4));
    drop(first);
    let rows = query
        .cursor::<CursorScore>()
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(
        rows.into_iter()
            .map(|row| (row.id, row.score))
            .collect::<Vec<_>>(),
        [(1, 4), (2, 9), (3, 7)]
    );
    let found = query.find::<CursorScore>(2_i64).await?.unwrap();
    assert_eq!((found.id, found.score), (2, 9));
    assert!(query.find::<CursorScore>(99_i64).await?.is_none());
    assert!(matches!(
        query.sole::<CursorScore>().await,
        Err(DatabaseError::MultipleRecordsFound { count: 2 })
    ));
    let single = connection
        .table("raw_orders")
        .select(["id", "score"])
        .filter(col("id").eq(3));
    assert_eq!(single.sole::<CursorScore>().await?.score, 7);
    let empty = connection
        .table("raw_orders")
        .select(["id", "score"])
        .filter(col("id").eq(99));
    assert!(empty.get::<CursorScore>().await?.is_empty());
    assert!(empty.first::<CursorScore>().await?.is_none());
    assert!(matches!(
        empty.sole::<CursorScore>().await,
        Err(DatabaseError::RecordNotFound)
    ));

    for mut cursor in [
        query.cursor::<AcceptedId>(),
        connection
            .table("raw_orders")
            .select(["id"])
            .order_by("id")
            .into_query()
            .cursor_as::<AcceptedId>(),
    ] {
        assert_eq!(cursor.try_next().await?.unwrap().0, 1);
        assert!(matches!(
            cursor.try_next().await,
            Err(DatabaseError::InvalidQuery("查询解码拒绝第二行"))
        ));
        assert!(cursor.try_next().await?.is_none());
    }

    let mut transaction = connection.begin_transaction().await?;
    transaction
        .update("UPDATE raw_orders SET score = 17 WHERE id = 2", &[])
        .await?;
    let query_in_transaction = transaction
        .table("raw_orders")
        .select(["score"])
        .filter(col("id").eq(2));
    assert_eq!(query_in_transaction.get::<i64>().await?, [17]);
    assert_eq!(
        query_in_transaction.into_query().select_as::<i64>().await?,
        [17]
    );
    let first_row = transaction
        .table("raw_orders")
        .select(["score"])
        .filter(col("id").eq(2))
        .first_row()
        .await?;
    assert_eq!(first_row.unwrap().get("score"), Some(&17.into()));
    transaction.roll_back(None).await?;
    assert_eq!(single.sole::<CursorScore>().await?.score, 7);
    assert_eq!(query.find::<CursorScore>(2_i64).await?.unwrap().score, 9);
    Ok(())
}

async fn verify_native_scalars(connection: &Connection) -> DatabaseResult<()> {
    let orders = || connection.table("raw_orders");
    let ordered = orders().select(["id"]).order_by("id");
    assert_eq!(ordered.value::<i64>("score").await?, Some(4));
    assert_eq!(ordered.pluck::<i64>(col("score")).await?, [4, 9, 7]);
    assert_eq!(ordered.pluck::<i64>("id").await?, [1, 2, 3]);

    let projected = orders()
        .select((
            "id",
            raw!("CASE WHEN id = 1 THEN NULL ELSE score END").alias("optional"),
        ))
        .order_by("id");
    assert_eq!(projected.value::<i64>("optional").await?, None);
    assert_eq!(
        projected.pluck::<Option<i64>>("optional").await?,
        [None, Some(9), Some(7)]
    );
    assert!(projected.pluck::<i64>("optional").await.is_err());
    assert!(orders().value::<i64>("status").await.is_err());
    let absent = orders().filter(col("id").eq(99));
    assert_eq!(absent.value::<i64>("score").await?, None);
    assert!(absent.pluck::<i64>("score").await?.is_empty());

    let joined = || {
        connection.table("raw_orders as orders").join_columns(
            "raw_page_labels as labels",
            "labels.order_id",
            "=",
            "orders.id",
        )
    };
    let duplicate = joined()
        .select(["labels.id", "orders.id"])
        .distinct()
        .order_by("orders.id");
    assert_eq!(duplicate.pluck::<i64>("labels.id").await?, [50, 80, 70]);
    assert_eq!(duplicate.pluck::<i64>("orders.id").await?, [1, 2, 3]);
    let wildcard = joined()
        .select(["labels.*", "orders.id as selected_order"])
        .order_by("selected_order");
    assert_eq!(wildcard.pluck::<i64>("orders.id").await?, [1, 2, 3]);
    let expanded = joined()
        .select((raw!("orders.score, labels.*"), "orders.id", "labels.id"))
        .order_by("orders.id");
    assert_eq!(expanded.pluck::<i64>("orders.id").await?, [1, 2, 3]);
    assert_eq!(expanded.pluck::<i64>("labels.id").await?, [50, 80, 70]);
    assert_eq!(
        joined()
            .select(["id"])
            .order_by("orders.id")
            .value::<i64>("orders.id")
            .await?,
        Some(1)
    );
    let scores = || orders().select(["score as rank"]);
    let union = scores()
        .filter(col("id").eq(1))
        .union_all(&mut scores().filter(col("id").ge(2)))?
        .order_by("rank");
    assert_eq!(union.pluck::<i64>("rank").await?, [4, 7, 9]);
    assert_eq!(union.value::<i64>("rank").await?, Some(4));
    Ok(())
}

async fn verify_native_chunks(connection: &Connection) -> DatabaseResult<()> {
    let items = || connection.table("raw_orders").select(["id"]);
    connection.enable_query_log();
    let log_len = connection.get_query_log().len();
    let mut pages = items()
        .order_by(col("score").desc())
        .offset(1)
        .limit(2)
        .chunk::<i64>(1);
    assert_eq!(connection.get_query_log().len(), log_len);
    assert_eq!(pages.try_next().await?, Some(vec![3]));
    assert_eq!(connection.get_query_log().len(), log_len + 1);
    assert_eq!(pages.try_next().await?, Some(vec![1]));
    assert_eq!(pages.try_next().await?, None);
    assert_eq!(connection.get_query_log().len(), log_len + 2);

    for mut invalid in [
        items().chunk::<i64>(1),
        items().order_by("id").chunk(0),
        items().chunk_by_id(1, openrust::database::query::random()),
    ] {
        assert!(matches!(
            invalid.try_next().await,
            Err(DatabaseError::InvalidQuery(_))
        ));
        assert_eq!(invalid.try_next().await?, None);
    }
    assert_eq!(connection.get_query_log().len(), log_len + 2);
    let mut undecodable = items()
        .select(["id", "score"])
        .order_by("id")
        .chunk::<i64>(2);
    assert!(matches!(
        undecodable.try_next().await,
        Err(DatabaseError::InvalidScalar)
    ));
    assert_eq!(undecodable.try_next().await?, None);
    assert_eq!(
        items()
            .offset(1)
            .limit(2)
            .chunk_by_id::<i64>(1, "id")
            .try_collect::<Vec<_>>()
            .await?,
        [vec![2], vec![3]]
    );
    let scoped = RawOrder::query_on(connection)
        .select([RawOrder::id.expr()])
        .with_global_scope("high_score", |builder: &mut Builder<'_, RawOrder>| {
            builder.r#where("score", ">", 5);
            Ok(())
        })?;
    assert_eq!(
        scoped
            .lazy_by_id::<i64>(1, col("id").desc())
            .try_collect::<Vec<_>>()
            .await?,
        [3, 2]
    );
    assert_eq!(
        scoped.order_by("id").chunk::<i64>(5).try_next().await?,
        Some(vec![2, 3])
    );

    connection.unprepared("create table raw_page_labels (id bigint primary key, order_id bigint not null, title varchar(32) not null)").await?;
    connection.unprepared("insert into raw_page_labels values (50, 1, 'first'), (80, 2, 'second'), (70, 3, 'third')").await?;
    let joined = || {
        connection.table("raw_orders as orders").join_columns(
            "raw_page_labels as labels",
            "labels.order_id",
            "=",
            "orders.id",
        )
    };
    let labels = joined()
        .select(["labels.*", "orders.*"])
        .lazy_by_id::<PageLabel>(1, col("orders.id").desc())
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(
        labels
            .iter()
            .map(|label| label.title.as_str())
            .collect::<Vec<_>>(),
        ["third", "second", "first"]
    );
    let raw_projection = joined()
        .select([col("orders.id").alias("page_id")])
        .select_raw("labels.title", Vec::new())
        .lazy_by_id::<PageLabel>(2, "orders.id")
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(
        raw_projection
            .iter()
            .map(|label| label.title.as_str())
            .collect::<Vec<_>>(),
        ["first", "second", "third"]
    );
    let without_alias = joined()
        .select_raw(
            "labels.title, labels.id + ? as label_number",
            vec![0_i64.into()],
        )
        .add_select(["orders.id"])
        .lazy_by_id::<PageLabel>(1, col("orders.id").desc())
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(
        without_alias
            .iter()
            .map(|label| label.title.as_str())
            .collect::<Vec<_>>(),
        ["third", "second", "first"]
    );
    let grouped = joined()
        .select_raw("labels.title, max(labels.id) as label_number", Vec::new())
        .add_select(["orders.id"])
        .group_by(["labels.title", "orders.id"])
        .lazy_by_id::<PageLabel>(1, "orders.id")
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(grouped.len(), 3);
    let labels_source = connection
        .table("raw_page_labels")
        .select_raw("id as source_id, order_id, title", Vec::new());
    let derived = connection
        .table("raw_orders as orders")
        .join(
            openrust::database::query::sub(labels_source, "labels"),
            col("labels.order_id").eq(col("orders.id")),
        )
        .select(["labels.*", "orders.id"])
        .lazy_by_id::<PageLabel>(1, "orders.id")
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(derived.len(), 3);

    if connection.get_driver_name() == "pgsql" {
        connection
            .unprepared("create sequence projection_visits")
            .await?;
        let labels = joined()
            .select_raw(
                "labels.title, nextval('projection_visits') as visit",
                Vec::new(),
            )
            .add_select(["orders.id"])
            .lazy_by_id::<PageLabel>(1, "orders.id")
            .try_collect::<Vec<_>>()
            .await?;
        let visits = connection
            .query("select last_value from projection_visits")
            .scalar::<i64>()
            .await?;
        assert_eq!(visits, Some(labels.len() as i64));
        connection
            .unprepared("drop sequence projection_visits")
            .await?;
    }
    let mut missing = joined()
        .select(["labels.*"])
        .chunk_by_id::<PageLabel>(1, "orders.id");
    assert!(matches!(
        missing.try_next().await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    assert!(missing.try_next().await?.is_none());
    let mut invalid_projection = joined()
        .select_raw("labels.missing_column", Vec::new())
        .add_select(["orders.id"])
        .chunk_by_id::<PageLabel>(1, "orders.id");
    assert!(matches!(
        invalid_projection.try_next().await,
        Err(DatabaseError::Driver { .. }
            | DatabaseError::Sqlite { .. }
            | DatabaseError::Mysql { .. }
            | DatabaseError::Postgres { .. })
    ));
    assert!(invalid_projection.try_next().await?.is_none());

    let mut keys = items()
        .select(["id as boundary"])
        .filter(col("id").eq(2) | col("id").eq(3))
        .r#where("status", "!=", "processed")
        .lazy_by_id::<i64>(1, "id");
    assert_eq!(keys.try_next().await?, Some(2));
    connection
        .table("raw_orders")
        .filter(col("id").eq(2))
        .update(BTreeMap::from([("status".into(), "processed".into())]))
        .await?;
    assert_eq!(keys.try_next().await?, Some(3));
    assert_eq!(keys.try_next().await?, None);
    connection
        .table("raw_orders")
        .filter(col("id").eq(2))
        .update(BTreeMap::from([("status".into(), "open".into())]))
        .await?;
    verify_native_scalars(connection).await?;
    connection.unprepared("drop table raw_page_labels").await?;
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
    assert_eq!(
        db.table("raw_defaults").value_untyped("score").await?,
        5_i64.into()
    );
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
    for capacity in [100, 0] {
        let db = manager(
            root.path(),
            json!({"url":url,"statement_cache_capacity":capacity}),
        )
        .connection(None)?;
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
        let rows = query.get_rows().await?;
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

#[tokio::test]
async fn postgres_compiled_select_keeps_inferred_parameter_types_and_native_operators()
-> DatabaseResult<()> {
    let Ok(url) = std::env::var("TEST_TYPED_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return Ok(());
    };
    let root = tempfile::tempdir().unwrap();
    let owner = "fda7fa57-7c97-4675-816f-8e624888adec";
    for capacity in [100, 0] {
        let db = manager(
            root.path(),
            json!({"url":url,"statement_cache_capacity":capacity}),
        )
        .connection(None)?;
        db.unprepared(
            "create table raw_native_types (owner uuid, due_on date, score integer, tags jsonb)",
        )
        .await?;
        db.statement(
            "insert into raw_native_types values (?, ?, ?, ?)",
            &[
                owner.into(),
                "2026-01-03".into(),
                6.into(),
                Value::Json(json!({"gift":true})),
            ],
        )
        .await?;
        let fallback = None::<i64>;
        let target = 6_i64;
        let query = db
            .table("raw_native_types")
            .select([
                raw!("score * 5").alias("scaled"),
                raw!(AssertSqlSafe("tags ? 'gift'")).alias("gift"),
            ])
            .filter(col("owner").eq(owner))
            .filter(col("due_on").eq("2026-01-03"))
            .filter(raw!("coalesce({fallback}, score) = {target}"))
            .into_query();
        let row = query.select_one().await?.unwrap();
        assert_eq!(row.try_get::<i64>("scaled")?, 30);
        assert!(row.try_get::<bool>("gift")?);
        db.unprepared("drop table raw_native_types").await?;
    }
    Ok(())
}

#[tokio::test]
async fn compiled_select_captures_the_application_connection_and_keeps_read_write_routing()
-> DatabaseResult<()> {
    use openrust::foundation::Application;

    let root = tempfile::tempdir().unwrap();
    for (file, score) in [("reader.sqlite", 11_i64), ("writer.sqlite", 22_i64)] {
        let file = root.path().join(file);
        std::fs::File::create(&file).unwrap();
        let db =
            manager(root.path(), json!({"driver":"sqlite","database":file})).connection(None)?;
        db.unprepared("create table raw_route (id bigint primary key, score bigint)")
            .await?;
        db.statement("insert into raw_route values (1, ?)", &[score.into()])
            .await?;
    }
    let mut app = Application::configure_at(root.path().into())
        .with_config(|root, _| {
            Ok(BTreeMap::from([
                ("app".into(), json!({"env":"testing","locale":"en"})),
                (
                    "database".into(),
                    json!({"default":"split","connections":{"split":{
                        "driver":"sqlite", "database":root.join("writer.sqlite"),
                        "sticky":false,
                        "write":{"database":root.join("writer.sqlite")},
                        "read":{"database":root.join("reader.sqlite")},
                    }}}),
                ),
            ]))
        })
        .create();
    app.boot().await.unwrap();
    let (
        reader,
        writer,
        switched,
        db,
        invalid,
        mut pages,
        mut native,
        mut model,
        buffered,
        first,
        typed_scalars,
        model_reads,
        static_reads,
    ) = app
        .scope(async {
            let db = Db::connection(None)?;
            db.enable_query_log();
            let select = || Db::table("raw_route").map(|query| query.select(["score"]));
            let model_reader = RoutedCursor::query();
            let model_writer = RoutedCursor::query().use_write_pdo();
            Ok::<_, DatabaseError>((
                select()?.into_query(),
                select()?.use_write_connection().into_query(),
                select()?.into_query().use_write_connection(),
                db,
                select()?.connection("missing").into_query(),
                select()?
                    .use_write_connection()
                    .limit(1)
                    .chunk_by_id::<i64>(1, "score"),
                select()?.use_write_connection().cursor::<i64>(),
                RoutedCursor::query().cursor(),
                select()?.get::<i64>(),
                select()?.use_write_connection().first::<i64>(),
                (
                    select()?.value::<i64>("score"),
                    select()?.use_write_connection().pluck::<i64>("score"),
                ),
                (
                    model_reader.get(),
                    model_writer.first(),
                    model_reader.find(1_i64),
                    model_writer.find_many([1_i64, 99]),
                    model_writer.sole(),
                ),
                (
                    RoutedCursor::all(),
                    RoutedCursor::find_or_fail(1),
                    RoutedCursor::find_many([1_i64, 99]),
                    RoutedCursor::first_where(RoutedCursor::score.eq(11)),
                ),
            ))
        })
        .await?;
    assert_eq!(reader.scalar::<i64>().await?, Some(11));
    assert_eq!(writer.scalar::<i64>().await?, Some(22));
    assert_eq!(switched.scalar::<i64>().await?, Some(22));
    assert!(invalid.select().await.is_err());
    let log = db.get_query_log();
    assert_eq!(log.len(), 3);
    assert_eq!(log[0].read_write_type, QueryRole::Read);
    assert_eq!(log[1].read_write_type, QueryRole::Write);
    assert_eq!(log[2].read_write_type, QueryRole::Write);
    assert!(matches!(&log[0].bindings, QueryBindings::Positional(values) if values.is_empty()));
    assert_eq!(pages.try_next().await?, Some(vec![22]));
    assert_eq!(pages.try_next().await?, None);
    assert_eq!(
        db.get_query_log().last().unwrap().read_write_type,
        QueryRole::Write
    );
    assert_eq!(
        native.try_next().await.expect("表游标应保留写连接"),
        Some(22)
    );
    assert!(native.try_next().await?.is_none());
    assert_eq!(
        model
            .try_next()
            .await
            .expect("模型游标应恢复创建时的作用域")
            .unwrap()
            .score,
        11
    );
    assert!(model.try_next().await?.is_none());
    assert_eq!(buffered.await?, [11]);
    assert_eq!(first.await?, Some(22));
    assert_eq!(typed_scalars.0.await?, Some(11));
    assert_eq!(typed_scalars.1.await?, [22]);
    let (all, first, found, batch, sole) = model_reads;
    let all: Vec<RoutedCursor> = all.await?;
    assert_eq!(
        all.iter().map(|model| model.score).collect::<Vec<_>>(),
        [11]
    );
    assert_eq!(first.await?.map(|model| model.score), Some(22));
    assert_eq!(found.await?.map(|model| model.score), Some(11));
    let batch: Vec<RoutedCursor> = batch.await?;
    assert_eq!(
        batch.iter().map(|model| model.score).collect::<Vec<_>>(),
        [22]
    );
    assert_eq!(sole.await?.score, 22);
    let (all, found, batch, first) = static_reads;
    assert_eq!(
        all.await?
            .iter()
            .map(|model| model.score)
            .collect::<Vec<_>>(),
        [11]
    );
    assert_eq!(found.await?.score, 11);
    assert_eq!(
        batch
            .await?
            .iter()
            .map(|model| model.score)
            .collect::<Vec<_>>(),
        [11]
    );
    assert_eq!(first.await?.map(|model| model.score), Some(11));
    let mut reload = app
        .scope(async { RoutedCursor::find_or_fail(1_i64).await })
        .await?;
    let read_writer = reload.fresh();
    reload.score = 99;
    assert_eq!(read_writer.await?.map(|model| model.score), Some(22));
    let _: () = reload.refresh().await?;
    assert_eq!(reload.score, 22);
    app.scope(async {
        let related = || RoutedCursor::query().with(RoutedCursor::entries);
        let mut reader = related().find_or_fail(1).await?;
        assert_eq!(reader.entries[0].score, 11);
        reader.refresh().await?;
        assert_eq!((reader.score, reader.entries[0].score), (22, 22));
        let writer = related().use_write_connection().find_or_fail(1).await?;
        assert_eq!(writer.entries[0].score, 22);
        reader
            .update_values(openrust::db::values! { score: 33 })
            .await?;
        assert_eq!((reader.score, reader.entries[0].score), (33, 33));
        assert_eq!(related().find_or_fail(1).await?.entries[0].score, 11);
        Ok::<_, DatabaseError>(())
    })
    .await?;
    assert_eq!(
        openrust::model::Model::fresh(&reload)
            .await?
            .map(|model| model.score),
        Some(33)
    );
    let sql_server = manager(
        root.path(),
        json!({"url":"sqlsrv://sa:fixture@localhost/unused"}),
    )
    .connection(None)?;
    assert!(matches!(
        sql_server
            .table("raw_route")
            .into_query()
            .select()
            .await
            .unwrap_err()
            .original(),
        DatabaseError::UnsupportedOperation("当前驱动不支持 SQL 模板")
    ));
    Ok(())
}
