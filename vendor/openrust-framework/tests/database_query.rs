use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use futures_util::{StreamExt as _, TryStreamExt as _};

use openrust::{
    config::Repository,
    database::{
        Connection, DatabaseError, DatabaseManager, Value,
        query::{Builder, Column, Expression, FindOr, QueryProperty, ValueOperand, col, random},
    },
    support::facades::Db,
};
use serde_json::{Value as Json, json};

fn connection(config: Json) -> Connection {
    let settings = Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"default": "test", "connections": {"test": config}}),
    )]));
    DatabaseManager::new(Arc::new(settings), ".")
        .connection(None)
        .unwrap()
}

#[tokio::test]
async fn sql_server_ipv6_configuration_reaches_the_tds_transport() {
    use std::{net::Ipv6Addr, time::Duration};
    use tokio::{io::AsyncReadExt as _, net::TcpListener};

    let listener = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    for settings in [
        json!({"url":format!("sqlsrv://sa:fixture@[::1]:{port}/fixture")}),
        json!({"driver":"sqlsrv", "host":"::1", "port":port, "database":"fixture"}),
        json!({"driver":"sqlsrv", "host":"[::1]", "port":port, "database":"fixture"}),
    ] {
        let db = connection(settings);
        let server = async {
            let (mut socket, peer) = listener.accept().await.unwrap();
            assert_eq!(peer.ip(), Ipv6Addr::LOCALHOST);
            // TDS 预登录包的类型为 0x12。读取后断开，确认连接失败向调用方传播。
            assert_eq!(socket.read_u8().await.unwrap(), 0x12);
        };
        let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(db.select("select 1", &[]), server)
        })
        .await
        .expect("SQL Server 应向实际 IPv6 套接字发起 TDS 预登录");
        assert!(result.is_err());
    }
}

#[tokio::test]
async fn structured_join_sources_keep_bindings_and_the_outer_executor() {
    use openrust::database::query::{Source, sub};

    let driver = std::env::var("STRUCTURED_JOIN_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    for statement in [
        "create table join_authors (id bigint primary key)",
        "create table join_posts (author_id bigint not null, score bigint not null)",
        "insert into join_authors values (1), (2), (3)",
        "insert into join_posts values (1, 9), (1, 2), (2, 5), (99, 10)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let source = || {
        sub(
            db.table("join_posts")
                .select([col("author_id"), col("score").max().alias("best")])
                .filter(col("score").gt(4))
                .group_by(["author_id"]),
            "ranked",
        )
    };
    let authors = || db.table("join_authors as a");
    #[derive(Debug)]
    struct AuthorKey(i64);
    impl openrust::database::FromRow for AuthorKey {
        fn from_row(row: &openrust::database::Row) -> openrust::database::DatabaseResult<Self> {
            Ok(Self(row.try_get(1usize)?))
        }
    }
    fn paged_authors(query: Builder<'_>) -> openrust::database::DatabaseCursor<'static, AuthorKey> {
        query
            .cross_join("join_posts as p")
            .select([
                col("p.author_id").alias("page_key"),
                col("a.id").alias("page_key"),
            ])
            .filter(col("p.score").eq(10))
            .lazy_by_id(1, "a.id")
    }
    fn ordered_window(query: Builder<'_>) -> Builder<'_> {
        query.before_query(|query| Ok(query.order_by_column("id", "desc").offset(1).limit(2)))
    }
    let ids = paged_authors(authors())
        .map_ok(|author| author.0)
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(ids, [1, 2, 3]);
    let mut tx = db.begin_transaction().await.unwrap();
    tx.query("insert into join_authors values (4)")
        .statement()
        .await
        .unwrap();
    let mut pages = paged_authors(tx.table("join_authors as a"));
    for id in 1..=4 {
        assert_eq!(pages.try_next().await.unwrap().unwrap().0, id);
    }
    let visible = ordered_window(tx.table("join_authors"))
        .lazy(1)
        .map(|row| row?.try_get::<i64>("id"))
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(visible, [3, 2]);
    let mut offset_pages = ordered_window(tx.table("join_authors").select(["id"])).chunk::<i64>(1);
    assert_eq!(offset_pages.try_next().await.unwrap(), Some(vec![3]));
    tx.roll_back(None).await.unwrap();
    let error = pages.try_next().await.unwrap_err();
    assert!(matches!(
        error.original(),
        DatabaseError::TransactionClosed | DatabaseError::TransactionInterrupted
    ));
    assert!(matches!(
        offset_pages.try_next().await.unwrap_err().original(),
        DatabaseError::TransactionClosed | DatabaseError::TransactionInterrupted
    ));
    assert!(
        authors()
            .filter(col("a.id").eq(4))
            .doesnt_exist()
            .await
            .unwrap()
    );
    let author_id = col("a.id");
    let matches_author = || col("ranked.author_id").eq(&author_id);
    let left = authors()
        .left_join(
            source(),
            matches_author() & (col("ranked.best").ge(8) | col("a.id").eq(0)),
        )
        .select(["a.id", "ranked.best"])
        .filter(col("a.id").ge(1))
        .order_by("a.id");
    assert_eq!(left.get_bindings().unwrap(), [4, 8, 0, 1].map(Value::from));
    let rows = left.get_rows().await.unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].get("best"), Some(&9.into()));
    assert_eq!(rows[1].get("best"), Some(&Value::Null));
    assert_eq!(rows[2].get("best"), Some(&Value::Null));

    assert_eq!(
        authors()
            .join(source(), matches_author())
            .count()
            .await
            .unwrap(),
        2
    );
    let right = authors()
        .right_join(source(), matches_author())
        .filter(col("a.id").is_null());
    assert_eq!(right.count().await.unwrap(), 1);
    assert_eq!(authors().cross_join(source()).count().await.unwrap(), 9);
    let raw = Source::from(
        Expression::new("(select ? as value) as extra").with_bindings(vec!["sample".into()]),
    );
    let raw_join = authors().cross_join(raw).select(["extra.value"]);
    assert_eq!(raw_join.get_bindings().unwrap(), ["sample".into()]);
    assert_eq!(
        raw_join.get_rows().await.unwrap()[0].get("value"),
        Some(&"sample".into())
    );

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("insert into join_posts values (3, 7)", &[])
        .await
        .unwrap();
    assert_eq!(transaction.table(source()).count().await.unwrap(), 4);
    transaction.roll_back(None).await.unwrap();
    assert_eq!(db.table(source()).count().await.unwrap(), 3);

    let unrelated = connection(json!({"driver":"sqlite","database":":memory:"}));
    let foreign = sub(unrelated.table("other_items"), "foreign_items");
    assert!(matches!(
        authors().cross_join(foreign).get_rows().await,
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    let rejected = sub(
        db.table("join_posts")
            .before_query(|_| Err(DatabaseError::InvalidQuery("derived callback"))),
        "rejected",
    );
    assert!(matches!(
        authors().cross_join(rejected).get_rows().await,
        Err(DatabaseError::InvalidQuery("derived callback"))
    ));
}

#[tokio::test]
async fn query_count_uses_returned_rows_and_keeps_the_original_executor() {
    let driver = std::env::var("ROW_COUNT_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    for statement in [
        "create table count_authors (id bigint primary key)",
        "create table count_books (id bigint primary key, author_id bigint not null, rating bigint)",
        "insert into count_authors values (1)",
        "insert into count_books values (2, 1, null), (3, 1, 5)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }

    let query = || {
        db.table("count_authors as a")
            .join_columns("count_books as b", "a.id", "=", "b.author_id")
            .distinct()
    };
    let unpaged = query();
    assert_eq!(unpaged.count().await.unwrap(), 2);
    assert_eq!(unpaged.count().await.unwrap(), 2);
    assert_eq!(unpaged.get_rows().await.unwrap().len(), 2);
    for columns in [
        ["a.*", "b.*"],
        ["a.id", "b.id"],
        ["a.id as shared", "b.id as shared"],
    ] {
        assert_eq!(query().select(columns).count().await.unwrap(), 2);
    }
    let page = query().order_by("b.id").limit(1).offset(1);
    assert_eq!(page.count().await.unwrap(), 1);
    let pending = query().count();
    assert_eq!(pending.await.unwrap(), 2);

    let observed = Arc::new(AtomicUsize::new(0));
    let calls = Arc::clone(&observed);
    let books = db.table("count_books").before_query(move |query| {
        calls.fetch_add(1, Ordering::Relaxed);
        Ok(query)
    });
    assert_eq!(books.count().await.unwrap(), 2);
    assert_eq!(books.count().await.unwrap(), 2);
    assert_eq!(observed.load(Ordering::Relaxed), 2);
    assert_eq!(books.count_column("rating").await.unwrap(), 1);
    assert_eq!(db.table("count_books").limit(0).count().await.unwrap(), 0);
    assert_eq!(
        db.table("count_books")
            .group_by(["author_id"])
            .having(col("*").count().ge(2))
            .count()
            .await
            .unwrap(),
        1
    );
    for (minimum, expected) in [(2, 1), (3, 0)] {
        assert_eq!(
            db.table("count_books")
                .having(col("*").count().ge(minimum))
                .count()
                .await
                .unwrap(),
            expected
        );
        assert_eq!(
            db.table("count_books")
                .having(col("*").count().ge(minimum))
                .exists()
                .await
                .unwrap(),
            expected != 0
        );
    }

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("insert into count_books values (4, 1, 3)", &[])
        .await
        .unwrap();
    let joined = transaction
        .table("count_authors as a")
        .join_columns("count_books as b", "a.id", "=", "b.author_id")
        .distinct();
    assert_eq!(joined.count().await.unwrap(), 3);
    assert_eq!(joined.count().await.unwrap(), 3);
    drop(joined);
    transaction.roll_back(None).await.unwrap();
    assert_eq!(db.table("count_books").count().await.unwrap(), 2);
}

#[tokio::test]
async fn composed_subqueries_preserve_clause_bindings() {
    let driver = std::env::var("COMPOSED_SUBQUERY_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    db.statement(
        "create table query_parts (id bigint primary key, cohort bigint not null)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into query_parts values (1, 11), (2, 22), (3, 33)",
        &[],
    )
    .await
    .unwrap();

    let by_id = |id| {
        db.table("query_parts")
            .select(["id"])
            .r#where("id", "=", id)
    };
    let by_cohort = |cohort| {
        db.table("query_parts")
            .select(["id", "cohort"])
            .r#where("cohort", "=", cohort)
    };
    let mut scalar = db
        .table("query_parts")
        .select(["cohort"])
        .r#where("id", "=", 1);
    let query = db
        .table("query_parts")
        .from_sub(&mut by_cohort(11), "s")
        .unwrap()
        .select(["s.id"])
        .join_sub(&mut by_id(1), "j", |join| {
            join.on("s.id", "=", "j.id").r#where("j.id", ">", 0)
        })
        .unwrap()
        .where_exists(&mut by_id(1))
        .unwrap()
        .where_in_sub("s.id", &mut by_id(1))
        .unwrap()
        .where_sub("s.cohort", "=", &mut scalar)
        .unwrap()
        .where_sub_value(&mut by_id(1), "=", 1, false)
        .unwrap()
        .union_all(&mut by_id(3))
        .unwrap()
        .order_by_column("id", "asc");
    let by_clause = query.get_raw_bindings().unwrap();
    assert_eq!(by_clause["from"], [11.into()]);
    assert_eq!(by_clause["join"], [1.into(), 0.into()]);
    assert_eq!(
        by_clause["where"],
        [1.into(), 1.into(), 1.into(), 1.into(), 1.into()]
    );
    assert_eq!(by_clause["union"], [3.into()]);
    assert_eq!(
        query.get_bindings().unwrap(),
        [
            11.into(),
            1.into(),
            0.into(),
            1.into(),
            1.into(),
            1.into(),
            1.into(),
            1.into(),
            3.into()
        ]
    );
    assert!(query.to_sql().unwrap().text().contains(" union all "));
    let values = query.get_rows().await.unwrap();
    assert_eq!(
        values
            .iter()
            .map(|row| row.get("id").unwrap().clone())
            .collect::<Vec<_>>(),
        [1.into(), 3.into()]
    );

    let replaced = db
        .table("query_parts")
        .from_sub(&mut by_cohort(11), "first")
        .unwrap()
        .add_binding(44, Some("from"))
        .unwrap()
        .from_raw("(select ? as id) as second", vec![55.into()]);
    assert_eq!(
        replaced.get_raw_bindings().unwrap()["from"],
        [11.into(), 44.into(), 55.into()]
    );
    let overridden = replaced
        .set_bindings(vec![77.into()], Some("from"))
        .unwrap()
        .from("query_parts")
        .from_sub(&mut by_cohort(22), "last")
        .unwrap();
    assert_eq!(
        overridden.get_raw_bindings().unwrap()["from"],
        [77.into(), 22.into()]
    );

    let mut invalid = db.table("query_parts").select([""]);
    let derived = db
        .table("query_parts")
        .from_sub(&mut invalid, "derived")
        .unwrap();
    assert!(matches!(
        derived.to_sql(),
        Err(DatabaseError::InvalidQuery("identifier"))
    ));
    assert!(matches!(
        db.table("query_parts")
            .where_sub_value(&mut by_id(1), ">", Value::Null, false),
        Err(DatabaseError::InvalidQuery("operator for null value"))
    ));
    db.statement("drop table query_parts", &[]).await.unwrap();
}

#[tokio::test]
async fn structured_projection_and_ordering_use_the_active_sql_dialect() {
    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    db.statement("create table projection_items (id bigint primary key)", &[])
        .await
        .unwrap();
    db.statement("insert into projection_items values (1), (2)", &[])
        .await
        .unwrap();

    let callbacks = Arc::new(AtomicUsize::new(0));
    let seen = callbacks.clone();
    let mut inner = db
        .table("projection_items as i")
        .select(["i.id"])
        .where_column("i.id", "=", "o.id")
        .before_query(move |query| {
            seen.fetch_add(1, Ordering::Relaxed);
            Ok(query.r#where("i.id", ">", 0))
        });
    let alias = "total.\"`";
    let query = db
        .table("projection_items as o")
        .select(["o.id"])
        .select_expression(
            Expression::new("coalesce(o.id, ?)").with_bindings(vec![7.into()]),
            alias,
        )
        .unwrap()
        .select_sub(&mut inner, "selected")
        .unwrap()
        .order_by_sub(&mut inner, "desc")
        .unwrap()
        .order_by_column(random(), "asc");
    let sql = query.to_sql().unwrap().text().to_owned();
    let dialect_random = if driver == "mysql" {
        "RAND()"
    } else {
        "RANDOM()"
    };
    assert!(sql.ends_with(&format!("{dialect_random} asc")), "{sql}");
    assert_eq!(query.get_columns(), ["o.id", alias, "selected"]);
    assert_eq!(
        query.get_bindings().unwrap(),
        [7.into(), 0.into(), 0.into()]
    );
    let rows = query.get_rows().await.unwrap();
    for (row, id) in rows.iter().zip([2, 1]) {
        assert_eq!(row.get("id"), Some(&Value::from(id)));
        assert_eq!(row.get(alias), Some(&Value::from(id)));
        assert_eq!(row.get("selected"), Some(&Value::from(id)));
    }
    assert_eq!(rows.len(), 2);
    assert_eq!(callbacks.load(Ordering::Relaxed), 1);

    let seeded = db.table("projection_items").in_random_order(Some(42));
    let seeded_sql = seeded.to_sql().unwrap().text().to_owned();
    let expected = if driver == "mysql" {
        "RAND(42)"
    } else {
        "RANDOM()"
    };
    assert!(seeded_sql.ends_with(expected), "{seeded_sql}");
    assert_eq!(seeded.get_rows().await.unwrap().len(), 2);
    assert!(matches!(
        db.table("projection_items")
            .select_expression(Expression::new("1"), ""),
        Err(DatabaseError::InvalidQuery("identifier"))
    ));
    db.statement("drop table projection_items", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn list_order_and_reset_follow_the_active_dialect() {
    use openrust::{database::eloquent::Model, model::model, pagination::PaginationError};

    #[model(table = "ordered_issues")]
    struct OrderedIssue {
        id: i64,
        score: Option<i64>,
    }

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    db.unprepared("create table ordered_issues (id bigint primary key, score bigint)")
        .await
        .unwrap();
    db.unprepared("insert into ordered_issues values (1, 3), (2, null), (3, 5), (4, 3), (5, 7)")
        .await
        .unwrap();
    let table = || db.table("ordered_issues");
    let priority = || {
        table()
            .filter(col("id").ge(1))
            .in_order_of("score", [None, Some(3_i64)])
            .order_by("id")
    };
    let ranked = priority();
    let sql = ranked.to_sql().unwrap().text().to_owned();
    assert!(sql.contains("is null then 0"), "{sql}");
    let rank_placeholder = if driver == "pgsql" { "$2" } else { "?" };
    assert!(
        sql.contains(&format!("= {rank_placeholder} then 1 else 2 end asc")),
        "{sql}"
    );
    assert_eq!(ranked.get_bindings().unwrap(), [1.into(), 3.into()]);
    assert_eq!(
        ranked.pluck_values("id").await.unwrap(),
        [2, 1, 4, 3, 5].map(Value::from)
    );
    assert!(matches!(
        priority().cursor_paginate_rows(2).await,
        Err(DatabaseError::Pagination(
            PaginationError::MissingCursorOrder
        ))
    ));
    assert!(
        priority()
            .unordered()
            .order_by("id")
            .cursor_paginate_rows(2)
            .await
            .is_ok()
    );

    let dates = || Expression::new("coalesce(score, ?)").with_bindings(vec![(-1).into()]);
    let recency = table()
        .filter(col("id").gt(0))
        .latest(dates())
        .oldest(col("id"));
    assert_eq!(recency.get_bindings().unwrap(), [0.into(), (-1).into()]);
    assert_eq!(
        recency.pluck_values("id").await.unwrap(),
        [5, 3, 1, 4, 2].map(Value::from)
    );
    let reset = table()
        .filter(col("id").gt(0))
        .latest(dates())
        .in_order_of("id", [2])
        .unordered()
        .oldest("id");
    assert_eq!(reset.get_bindings().unwrap(), [0.into()]);
    assert_eq!(
        reset.pluck_values("id").await.unwrap(),
        [1, 2, 3, 4, 5].map(Value::from)
    );
    let handpicked = table()
        .in_order_of("score", [col("id") * 3, Db::expr(5)])
        .order_by("id");
    assert_eq!(handpicked.get_bindings().unwrap(), [3.into(), 5.into()]);
    assert_eq!(
        handpicked.pluck_values("id").await.unwrap(),
        [1, 3, 2, 4, 5].map(Value::from)
    );

    let ordered = || {
        OrderedIssue::query_on(&db)
            .from("ordered_issues as ranked")
            .latest(OrderedIssue::id)
            .unordered()
            .in_order_of(OrderedIssue::score, [None, Some(3_i64)])
            .oldest(OrderedIssue::id)
    };
    assert_eq!(
        ordered().pluck(OrderedIssue::id).await.unwrap(),
        [2, 1, 4, 3, 5].map(Value::from)
    );
    let keyed = ordered()
        .pluck_keyed(OrderedIssue::score, OrderedIssue::id)
        .await
        .unwrap();
    assert_eq!(keyed.get(1), Some(&3.into()));
    assert_eq!(keyed.get(2), Some(&Value::Null));

    let union = table()
        .select(["id", "score"])
        .filter(col("id").eq(1))
        .union_all(&mut table().select(["id", "score"]).filter(col("id").eq(2)))
        .unwrap()
        .in_order_of("id", [2])
        .unordered()
        .order_by("id");
    assert_eq!(union.get_bindings().unwrap(), [1.into(), 2.into()]);
    assert_eq!(union.get_rows().await.unwrap().len(), 2);
    db.unprepared("drop table ordered_issues").await.unwrap();
}

#[tokio::test]
async fn composable_conditions_preserve_optional_groups_and_exists_execution() {
    use openrust::database::query::{Condition, IntoCondition, all, any, exists};

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    for statement in [
        "create table condition_accounts (id bigint primary key, active boolean not null)",
        "create table condition_orders (id bigint primary key, account_id bigint, score bigint)",
        "insert into condition_accounts values (1,true),(2,true),(3,false),(4,true)",
        "insert into condition_orders values (11,1,20),(12,1,22),(21,2,4),(31,3,21)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let accounts = || db.table("condition_accounts as a").order_by("a.id");
    let orders = |builder: Builder<'static>, minimum| {
        builder.filter(col("o.account_id").eq(col("a.id")) & col("o.score").gt(minimum))
    };
    let scored = |minimum| orders(db.table("condition_orders as o"), minimum);
    let alternatives = Db::any([Some(exists(scored(10))), None, Some(col("a.id").eq(4))]);
    let result = accounts().filter(Db::all([
        Some(col("a.active").eq(true)),
        Some(alternatives),
    ]));
    assert_eq!(
        result.get_bindings().unwrap(),
        [true.into(), 10.into(), 4.into()]
    );
    assert_eq!(
        result.pluck_values("a.id").await.unwrap(),
        [1.into(), 4.into()]
    );
    let without_orders = accounts().filter(!Db::exists(scored(10)));
    assert!(
        without_orders
            .to_sql()
            .unwrap()
            .text()
            .contains(" not exists (select ")
    );
    assert_eq!(
        without_orders.pluck_values("a.id").await.unwrap(),
        [2.into(), 4.into()]
    );

    let empty_any = accounts().filter(any([None::<Condition>]));
    assert!(empty_any.to_sql().unwrap().text().contains("where 0 = 1"));
    assert!(empty_any.get_bindings().unwrap().is_empty());
    assert_eq!(empty_any.count().await.unwrap(), 0);
    let empty_all = accounts().filter(all(std::iter::empty::<Condition>()));
    assert!(empty_all.to_sql().unwrap().text().contains("where 1 = 1"));
    assert_eq!(empty_all.count().await.unwrap(), 4);
    let omitted = accounts().filter(None::<Condition>);
    assert!(!omitted.to_sql().unwrap().text().contains("where"));

    struct Minimum(Option<i64>);
    impl IntoCondition for Minimum {
        fn into_condition(self) -> Option<Condition> {
            self.0.map(|id| col("a.id").ge(id))
        }
    }
    assert_eq!(
        accounts()
            .filter(Some(Minimum(Some(3))))
            .pluck_values("a.id")
            .await
            .unwrap(),
        [3.into(), 4.into()]
    );
    assert_eq!(
        accounts()
            .filter(all([Minimum(None), Minimum(Some(4))]))
            .pluck_values("a.id")
            .await
            .unwrap(),
        [4.into()]
    );

    let mut combined = col("a.id").eq(1);
    combined |= Expression::new("a.id = ?").with_bindings(vec![3.into()]);
    combined &= col("a.active");
    assert_eq!(
        accounts()
            .filter(combined)
            .pluck_values("a.id")
            .await
            .unwrap(),
        [1.into()]
    );
    let counts = db
        .table("condition_orders")
        .select(["account_id"])
        .group_by(["account_id"])
        .having(any([Some(col("*").count().gt(1)), None]))
        .having(None::<Condition>);
    assert_eq!(counts.pluck_values("account_id").await.unwrap(), [1.into()]);

    let unrelated = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        accounts()
            .filter(exists(unrelated.table("outside")))
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    let rejected = scored(10).before_query(|_| Err(DatabaseError::InvalidQuery("exists callback")));
    assert!(matches!(
        accounts().filter(exists(rejected)).get_rows().await,
        Err(DatabaseError::InvalidQuery("exists callback"))
    ));

    let mut tx = db.begin_transaction().await.unwrap();
    tx.statement("insert into condition_orders values (41,4,25)", &[])
        .await
        .unwrap();
    let deferred = orders(Db::table("condition_orders as o").unwrap(), 10);
    let pending = tx
        .table("condition_accounts as a")
        .filter(all([exists(deferred), col("a.active").eq(true)]))
        .order_by("a.id");
    assert_eq!(
        pending.pluck_values("a.id").await.unwrap(),
        [1.into(), 4.into()]
    );
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        accounts()
            .filter(all([exists(scored(10)), col("a.active").eq(true)]))
            .pluck_values("a.id")
            .await
            .unwrap(),
        [1.into()]
    );
    db.statement("drop table condition_orders", &[])
        .await
        .unwrap();
    db.statement("drop table condition_accounts", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn query_membership_supports_iterators_nulls_json_and_multirow_subqueries() {
    use openrust::database::query::{IntoList, expr};

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let (config, json_type) = match driver.as_str() {
        "sqlite" => (json!({"driver":"sqlite","database":":memory:"}), "text"),
        "pgsql" => (
            json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
            "jsonb",
        ),
        "mysql" => (
            json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
            "json",
        ),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    db.statement(
        &format!("create table membership_items (id bigint primary key, options {json_type})"),
        &[],
    )
    .await
    .unwrap();
    for statement in [
        "create table membership_tags (entry_id bigint not null, tag varchar(12) not null)",
        r#"insert into membership_items values (1, '{"size":4,"active":true}'), (2, '{"size":5,"active":false}'), (3, '{"size":"4","active":false}'), (4, '{}')"#,
        "insert into membership_tags values (1, 'red'), (2, 'blue'), (2, 'blue'), (3, 'green')",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let items = || db.table("membership_items as i").order_by("i.id");
    let ids = vec![1, 3];
    assert_eq!(
        items()
            .filter(col("i.id").is_in(&ids))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [1, 3].map(Value::from)
    );
    assert_eq!(
        items()
            .filter(col("i.id").is_not_in(ids.as_slice()))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [2, 4].map(Value::from)
    );
    assert_eq!(
        items()
            .filter(col("i.id").is_in((2..=3).map(expr)))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [2, 3].map(Value::from)
    );
    assert_eq!(
        items()
            .filter(col("i.id").is_in([Some(1), None]))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [1.into()]
    );
    assert_eq!(
        items()
            .filter(col("i.id").is_not_in([Some(1), None]))
            .count()
            .await
            .unwrap(),
        0
    );
    let optional_ids = [Some(2), None];
    assert_eq!(
        items()
            .filter(col("i.id").is_in(optional_ids.as_slice()))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [2.into()]
    );
    let factors = [4.5, 5.5];
    assert_eq!(
        items()
            .filter(expr(4.5).is_in(factors.iter()))
            .count()
            .await
            .unwrap(),
        4
    );
    let no_ids: [i64; 0] = [];
    let empty = items().filter(expr(77).is_in(no_ids));
    assert!(empty.to_sql().unwrap().text().contains("where 0 = 1"));
    assert!(empty.get_bindings().unwrap().is_empty());
    assert_eq!(empty.count().await.unwrap(), 0);
    let complement = items().filter(!expr(77).is_in(std::iter::empty::<i64>()));
    assert!(complement.to_sql().unwrap().text().contains("where 1 = 1"));
    assert!(complement.get_bindings().unwrap().is_empty());
    assert_eq!(complement.count().await.unwrap(), 4);

    let ids_for = |tags: Vec<&str>| {
        db.table("membership_tags")
            .select(["entry_id"])
            .filter(col("tag").is_in(tags))
    };
    let condition = |choices: Vec<&str>| (expr(0) + col("i.id")).is_in(ids_for(choices));
    let listed = items().filter(condition(vec!["red", "blue"]));
    assert!(listed.to_sql().unwrap().text().contains(" in (select "));
    assert_eq!(
        listed.get_bindings().unwrap(),
        [0.into(), "red".into(), "blue".into()]
    );
    assert_eq!(
        listed.pluck_values("i.id").await.unwrap(),
        [1, 2].map(Value::from)
    );
    let excluded = items().filter(col("i.id").is_not_in(ids_for(vec!["red", "blue"])));
    assert!(
        excluded
            .to_sql()
            .unwrap()
            .text()
            .contains(" not in (select ")
    );
    assert_eq!(
        excluded.pluck_values("i.id").await.unwrap(),
        [3, 4].map(Value::from)
    );
    assert_eq!(
        items()
            .filter(col("i.id").is_not_in(ids_for(vec!["absent"])))
            .count()
            .await
            .unwrap(),
        4
    );

    let numeric = items()
        .filter(col("i.options->size").is_in([4, 5]))
        .pluck_values("i.id")
        .await
        .unwrap();
    let expected: &[i64] = if driver == "mysql" {
        &[1, 2, 3]
    } else {
        &[1, 2]
    };
    assert_eq!(
        numeric,
        expected.iter().map(Value::from).collect::<Vec<_>>()
    );
    let booleans = items()
        .filter(col("i.options->active").is_in([true]))
        .pluck_values("i.id")
        .await
        .unwrap();
    assert_eq!(booleans, [1.into()]);

    fn membership(list: impl IntoList) -> openrust::database::query::Conditions {
        col("i.id").is_in(list)
    }
    let foreign = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        items()
            .filter(membership(foreign.table("ids").select(["id"])))
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    let invalid = ids_for(vec!["red"])
        .before_query(|_| Err(DatabaseError::InvalidQuery("membership callback")));
    assert!(matches!(
        items().filter(membership(invalid)).get_rows().await,
        Err(DatabaseError::InvalidQuery("membership callback"))
    ));

    let mut tx = db.begin_transaction().await.unwrap();
    tx.statement("insert into membership_tags values (4, 'red')", &[])
        .await
        .unwrap();
    let deferred = Db::table("membership_tags")
        .unwrap()
        .select(["entry_id"])
        .filter(col("tag").is_in(["red"]));
    let inside = tx
        .table("membership_items as i")
        .filter(membership(deferred))
        .order_by("i.id");
    assert_eq!(
        inside.pluck_values("i.id").await.unwrap(),
        [1, 4].map(Value::from)
    );
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        items()
            .filter(membership(ids_for(vec!["red"])))
            .pluck_values("i.id")
            .await
            .unwrap(),
        [1.into()]
    );
    db.statement("drop table membership_tags", &[])
        .await
        .unwrap();
    db.statement("drop table membership_items", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn query_value_expressions_follow_comparison_projection_and_transaction_rules() {
    use openrust::database::query::{Conditions, Expr, IntoExpr, expr};

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    for statement in [
        "create table expression_plans (id bigint primary key, name varchar(20) not null)",
        "create table expression_users (id bigint primary key, plan_id bigint, low_price bigint, high_price bigint)",
        "insert into expression_plans values (1, 'Pro'), (2, 'Free')",
        "insert into expression_users values (1, 1, 50, 120), (2, 2, 80, 140), (3, null, 70, 110), (4, 1, 150, 200)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let users = || db.table("expression_users as u");
    let plans = || {
        db.table("expression_plans as p")
            .select(["p.name"])
            .filter(col("p.id").eq(col("u.plan_id")) & col("p.id").gt(0))
    };
    let matching = users().filter(
        Db::expr(plans()).eq("Pro") & expr(100).between(col("u.low_price"), col("u.high_price")),
    );
    assert_eq!(
        matching.get_bindings().unwrap(),
        [0.into(), "Pro".into(), 100.into()]
    );
    assert_eq!(matching.pluck_values("u.id").await.unwrap(), [1.into()]);
    assert_eq!(
        users()
            .filter(!expr(plans()).eq("Pro"))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [2.into()]
    );
    assert_eq!(
        users()
            .filter(expr(plans()).eq(None::<String>))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [3.into()]
    );
    assert_eq!(
        users()
            .filter(expr(plans()).is_not_null())
            .count()
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        users()
            .filter(expr(plans()).is_distinct_from("Pro"))
            .order_by("u.id")
            .pluck_values("u.id")
            .await
            .unwrap(),
        [2.into(), 3.into()]
    );

    let id_for = || {
        db.table("expression_plans")
            .select(["id"])
            .filter(col("name").eq("Free"))
    };
    assert_eq!(
        users()
            .filter(col("u.plan_id").eq(id_for()))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [2.into()]
    );
    assert_eq!(
        users()
            .filter(col("u.plan_id").between(expr(2), id_for()))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [2.into()]
    );
    assert_eq!(
        users()
            .filter(col("u.id").eq(Some(expr(2))))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [2.into()]
    );
    let trusted = Expression::new("abs(?)").with_bindings(vec![(-1).into()]);
    assert_eq!(
        users()
            .filter(col("u.id").eq(expr(trusted)))
            .pluck_values("u.id")
            .await
            .unwrap(),
        [1.into()]
    );
    if driver == "pgsql" {
        let row = db
            .select_one(
                "select cast(? as real) as single, cast(? as double precision) as double_value",
                &[9.into(), "2.5".into()],
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.get("single"), Some(&Value::Real(9.0)));
        assert_eq!(row.get("double_value"), Some(&Value::Real(2.5)));
    }

    struct Price(i64);
    impl IntoExpr for Price {
        fn into_expr(self) -> Expr {
            expr(self.0)
        }
    }
    let positive = expr(col("u.low_price").lt(100));
    let row = users()
        .filter(col("u.id").eq(Price(1)))
        .filter(positive.clone())
        .select((
            positive.alias("in_range"),
            (expr(100) + Price(20)).alias("budget"),
            expr(None::<Expr>).alias("unset"),
            expr(1.5).alias("ratio"),
        ))
        .first_row()
        .await
        .unwrap()
        .unwrap();
    let predicate = row.get("in_range").unwrap();
    assert!(matches!(
        predicate,
        Value::Bool(true) | Value::Integer(1) | Value::Unsigned(1)
    ));
    assert_eq!(row.get("budget"), Some(&120.into()));
    assert_eq!(row.get("unset"), Some(&Value::Null));
    assert_eq!(row.get("ratio"), Some(&Value::Real(1.5)));
    assert_eq!(
        users()
            .filter(expr(Conditions::default()))
            .count()
            .await
            .unwrap(),
        4
    );

    let foreign = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        users()
            .filter(expr(foreign.table("other").select(["id"])).eq(1))
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    let mut tx = db.begin_transaction().await.unwrap();
    tx.statement(
        "update expression_plans set name = 'Trial' where id = 1",
        &[],
    )
    .await
    .unwrap();
    let outer = tx.table("expression_users as u");
    let inner = Db::table("expression_plans as p")
        .unwrap()
        .select(["p.name"])
        .filter(col("p.id").eq(col("u.plan_id")));
    assert_eq!(
        outer
            .filter(expr(inner).eq("Trial"))
            .order_by("u.id")
            .pluck_values("u.id")
            .await
            .unwrap(),
        [1.into(), 4.into()]
    );
    tx.roll_back(None).await.unwrap();
    assert_eq!(
        users()
            .filter(expr(plans()).eq("Trial"))
            .count()
            .await
            .unwrap(),
        0
    );
    db.statement("drop table expression_users", &[])
        .await
        .unwrap();
    db.statement("drop table expression_plans", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn text_patterns_follow_dialect_and_match_literal_input() {
    use openrust::database::query::{Condition, expr};

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    let json_type = if driver == "pgsql" { "jsonb" } else { "json" };
    db.statement(
        &format!("create table pattern_items (id bigint primary key, name varchar(40), needle varchar(40), options {json_type})"),
        &[],
    )
    .await
    .unwrap();
    let table = || db.table("pattern_items");
    let records = [
        (1, Some("SUMMER25"), "SUMMER%"),
        (2, Some("summer25"), "SUMMER%"),
        (3, Some("Summer_Sale"), "SUMMER%"),
        (4, Some("SummerXSale"), "WINTER%"),
        (5, Some(r"100%_\Sale"), "%"),
        (6, Some(r"100XZ\Sale"), "%"),
        (7, Some(r"offer%_\Sale"), "%"),
        (8, Some("[VIP]*?"), "%"),
        (9, Some("VIP"), "VIP%"),
        (10, None, "%"),
        (11, Some("Été"), "%"),
        (12, Some("été"), "%"),
    ]
    .map(|(id, name, needle)| {
        BTreeMap::from([
            ("id".into(), id.into()),
            ("name".into(), name.map_or(Value::Null, Value::from)),
            ("needle".into(), needle.into()),
            ("options".into(), Value::Json(json!({"theme": name}))),
        ])
    });
    table().insert(&records).await.unwrap();
    let matching = async |condition: Condition| {
        table()
            .filter(condition)
            .order_by("id")
            .pluck_values("id")
            .await
            .unwrap()
    };
    assert_eq!(
        matching(col("name").like("SUMMER%")).await,
        [1.into(), 2.into(), 3.into(), 4.into()]
    );
    assert_eq!(
        matching(col("name").like(col("needle")) & col("id").le(4)).await,
        [1.into(), 2.into(), 3.into()]
    );
    assert_eq!(
        matching(col("name").like_case_sensitive(expr("SUMMER%"))).await,
        [1.into()]
    );
    assert_eq!(
        matching(!col("name").like_case_sensitive("%summer%") & col("id").le(4)).await,
        [1.into(), 3.into(), 4.into()]
    );
    assert_eq!(
        matching(col("name").like_case_sensitive("Summer_Sale")).await,
        [3.into(), 4.into()]
    );
    assert_eq!(
        matching(col("name").like_case_sensitive("Été")).await,
        [11.into()]
    );
    assert_eq!(
        matching(col("name").like_case_sensitive("[V%]*?")).await,
        [8.into()]
    );
    assert_eq!(matching(col("name").starts_with("100%_")).await, [5.into()]);
    assert_eq!(
        matching(col("name").ends_with(r"%_\Sale")).await,
        [5.into(), 7.into()]
    );
    assert_eq!(
        matching(col("name").contains(r"%_\")).await,
        [5.into(), 7.into()]
    );
    assert_eq!(
        matching(col("options->theme").starts_with("suMMeR")).await,
        [1.into(), 2.into(), 3.into(), 4.into()]
    );
    assert_eq!(
        matching(col("options->theme").like_case_sensitive("SUMMER%")).await,
        [1.into()]
    );
    assert_eq!(
        matching(col("id").like("1_")).await,
        [10.into(), 11.into(), 12.into()]
    );
    assert!(
        matching(col("name").like_case_sensitive(None::<&str>))
            .await
            .is_empty()
    );

    let parameterized = table().filter(col("name").contains("%'_"));
    assert!(!parameterized.to_sql().unwrap().text().contains("%'_"));
    assert_eq!(
        parameterized.get_bindings().unwrap(),
        [Value::from(r"%\%'\_%")]
    );
    assert!(parameterized.get_rows().await.unwrap().is_empty());

    let dynamic = table()
        .filter(col("name").like_case_sensitive(col("needle")))
        .filter(col("id").le(4));
    let raw = table().filter(col("name").like_case_sensitive(Expression::new("lower('SUMMER%')")));
    if driver == "sqlite" {
        for query in [dynamic, raw] {
            assert!(matches!(
                query.get_rows().await,
                Err(DatabaseError::InvalidQuery(
                    "SQLite 区分大小写的 LIKE 需要绑定的文本模式"
                ))
            ));
        }
    } else {
        assert_eq!(dynamic.pluck_values("id").await.unwrap(), [1.into()]);
        assert_eq!(raw.pluck_values("id").await.unwrap(), [2.into()]);
    }
    db.statement("drop table pattern_items", &[]).await.unwrap();
}

#[tokio::test]
async fn calendar_expressions_and_utc_clock_use_the_active_dialect() {
    use openrust::{
        database::{
            QueryDecode,
            query::{Condition, expr},
        },
        support::{Date as DateValue, DateTimezone, facades::Date},
        testing::TestApp,
        time::{Timestamp, civil},
    };

    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let timestamp = match driver.as_str() {
        "sqlite" => "text",
        "mysql" => "datetime(6)",
        "pgsql" => "timestamp(6) with time zone",
        other => panic!("未知验收驱动 {other}"),
    };
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| Ok([("app".into(), json!({"timezone":"Asia/Shanghai"}))].into()))
    })
    .unwrap();
    app.boot().await.unwrap();
    assert!(std::panic::catch_unwind(|| col("starts_at").is_past()).is_err());

    for capacity in if driver == "pgsql" {
        &[100, 0][..]
    } else {
        &[100][..]
    } {
        let db = connection(match driver.as_str() {
            "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
            "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
            "pgsql" => {
                json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap(),"statement_cache_capacity":capacity})
            }
            _ => unreachable!(),
        });
        db.statement(&format!("create table calendar_expr (id integer primary key, starts_at {timestamp}, due_on date)"), &[]).await.unwrap();
        db.statement(
            "insert into calendar_expr values
            (1, '2026-11-14 23:59:59', '2026-11-14'),
            (2, '2026-11-15 22:30:00.123456', '2026-11-15'),
            (3, '2026-11-15 22:30:00.123457', null),
            (4, '2026-11-16 00:00:00', '2026-11-16'),
            (5, null, null)",
            &[],
        )
        .await
        .unwrap();
        if driver == "sqlite" {
            db.statement("update calendar_expr set starts_at = '2026-11-16T00:30:00.123456+02:00' where id = 2", &[]).await.unwrap();
        }
        let table = || db.table("calendar_expr as e");
        let start = || col("e.starts_at");
        let day = "2026-11-15".parse::<civil::Date>().unwrap();
        let time = "22:30:00".parse::<civil::Time>().unwrap();
        let matching = async |condition: Condition| {
            table()
                .filter(condition)
                .order_by("e.id")
                .pluck_values("e.id")
                .await
                .unwrap()
        };
        let projected = table()
            .select((
                start().date().alias("day"),
                start().time().alias("wall_time"),
                start().year().alias("year"),
                start().month().alias("month"),
                start().day().alias("day_of_month"),
                expr(day).year().alias("parameter_year"),
            ))
            .filter(col("e.id").eq(2));
        let preview = projected.to_sql().unwrap();
        if driver == "pgsql" {
            assert!(preview.text().find("$1").unwrap() < preview.text().find("$2").unwrap());
        } else {
            assert_eq!(preview.text().matches('?').count(), 2);
        }
        assert_eq!(preview.bindings(), [day.to_string().into(), 2.into()]);
        let result = projected.first_row().await.unwrap().unwrap();
        assert_eq!(
            civil::Date::decode_query_value(result.get("day").unwrap().clone()).unwrap(),
            day
        );
        let wall_time =
            civil::Time::decode_query_value(result.get("wall_time").unwrap().clone()).unwrap();
        assert_eq!(
            (wall_time.hour(), wall_time.minute(), wall_time.second()),
            (time.hour(), time.minute(), time.second())
        );
        for (name, expected) in [
            ("year", 2026),
            ("month", 11),
            ("day_of_month", 15),
            ("parameter_year", 2026),
        ] {
            assert_eq!(
                i64::decode_query_value(result.get(name).unwrap().clone()).unwrap(),
                expected
            );
        }
        let first_day = Some(day);
        let first_day_ref = &first_day;
        assert_eq!(
            matching(start().date().eq(first_day_ref) & start().month().eq(11)).await,
            [2.into(), 3.into()]
        );
        assert_eq!(matching(start().date().eq("2026-11-16")).await, [4.into()]);
        assert_eq!(
            civil::Time::decode_query_value(
                table().value_untyped(expr(time).time()).await.unwrap()
            )
            .unwrap(),
            time
        );
        let grouped = table()
            .select((start().date().alias("day"), col("*").count().alias("total")))
            .filter(start().is_not_null())
            .group_by([start().date()])
            .order_by(start().date().asc())
            .get_rows()
            .await
            .unwrap();
        assert_eq!(grouped.len(), 3);
        assert_eq!(
            i64::decode_query_value(grouped[1].get("total").unwrap().clone()).unwrap(),
            2
        );

        app.app()
            .scope(async {
                let freeze = |instant: &str| {
                    DateValue::from_utc(instant.parse::<Timestamp>().unwrap(), DateTimezone::UTC)
                };
                let saved =
                    Date::with_test_now(Some(freeze("2026-11-15T22:30:00.123456Z")), async {
                        assert_eq!(matching(start().is_past()).await, [1.into()]);
                        assert_eq!(
                            matching(!start().is_past()).await,
                            [2.into(), 3.into(), 4.into()]
                        );
                        assert_eq!(matching(start().is_future()).await, [3.into(), 4.into()]);
                        assert_eq!(matching(!start().is_future()).await, [1.into(), 2.into()]);
                        assert_eq!(matching(start().is_today()).await, [2.into(), 3.into()]);
                        assert_eq!(matching(start().is_before_today()).await, [1.into()]);
                        assert_eq!(matching(start().is_after_today()).await, [4.into()]);
                        assert_eq!(
                            matching(!col("e.due_on").is_after_today()).await,
                            [1.into(), 2.into()]
                        );
                        start().is_today()
                    })
                    .await
                    .unwrap();
                Date::with_test_now(Some(freeze("2026-11-16T00:00:00Z")), async {
                    assert_eq!(matching(saved).await, [2.into(), 3.into()]);
                    assert_eq!(matching(start().is_today()).await, [4.into()]);
                })
                .await
                .unwrap();
            })
            .await;
        db.statement("drop table calendar_expr", &[]).await.unwrap();
    }
}

#[tokio::test]
async fn sql_server_query_condition_expressions_preserve_null_and_binding_order() {
    use openrust::database::query::expr;

    let db = connection(json!({"url":"sqlsrv://sa:fixture@localhost/unused"}));
    let is_above = expr(col("score").gt(4));
    let query = db
        .table("scores")
        .select([is_above.clone().alias("is_above")])
        .filter(is_above)
        .filter(expr(true));
    assert_eq!(
        query.to_sql().unwrap().text(),
        "select (case when ([score] > @P1) then cast(1 as bit) when not ([score] > @P2) then cast(0 as bit) else null end) as [is_above] from [scores] where ([score] > @P3) and (@P4 = 1)"
    );
    assert_eq!(
        query.get_bindings().unwrap(),
        [4.into(), 4.into(), 4.into(), true.into()]
    );

    let patterns = db
        .table("scores")
        .filter(col("label").contains("[50%]"))
        .filter(!col("label").like_case_sensitive(col("pattern")));
    assert_eq!(
        patterns.to_sql().unwrap().text(),
        "select * from [scores] where [label] like @P1 escape '\\' and convert(nvarchar(max), [label]) collate Latin1_General_100_BIN2 not like [pattern]"
    );
    assert_eq!(
        patterns.get_bindings().unwrap(),
        [Value::from(r"%\[50\%]%")]
    );

    let day: openrust::time::civil::Date = "2026-11-15".parse().unwrap();
    let temporal = db
        .table("scores")
        .select([col("created_at").year().alias("year")])
        .filter(col("created_at").date().eq(day));
    assert_eq!(
        temporal.to_sql().unwrap().text(),
        "select datepart(year, [created_at]) as [year] from [scores] where cast([created_at] as date) = cast(@P1 as date)"
    );
    assert_eq!(
        temporal.get_bindings().unwrap(),
        [Value::from("2026-11-15")]
    );
}

#[tokio::test]
async fn union_count_and_aggregates_resolve_later_branch_columns_and_duplicate_names() {
    let mut databases = vec![json!({"driver":"sqlite","database":":memory:"})];
    for (variable, required) in [
        ("TEST_MYSQL_URL", "REQUIRE_MYSQL"),
        ("TEST_POSTGRES_URL", "REQUIRE_POSTGRES"),
    ] {
        match std::env::var(variable) {
            Ok(url) => databases.push(json!({"url":url})),
            Err(_) => assert!(std::env::var_os(required).is_none()),
        }
    }
    for mut config in databases {
        config["prefix"] = json!("verify_");
        let db = connection(config);
        db.unprepared(
            "create table verify_union_parents (id integer primary key);
             create table verify_union_children (id integer primary key, parent_id integer not null);
             insert into verify_union_parents values (1),(2);
             insert into verify_union_children values (11,1),(12,1),(21,2);",
        )
        .await
        .unwrap();
        let left = || {
            db.table("union_parents as a")
                .join_columns("union_children as c", "a.id", "=", "c.parent_id")
                .filter(col("a.id").eq(1))
        };
        let right = || {
            db.table("union_parents as b")
                .join_columns("union_children as d", "b.id", "=", "d.parent_id")
                .filter(col("b.id").eq(2))
        };
        let union = Db::union_all([
            left().select(["a.id", "c.id"]),
            right().select(["b.id", "d.id"]),
        ])
        .unwrap();
        assert_eq!(union.sum::<i64>("d.id").await.unwrap(), Some(44));
        assert_eq!(union.count().await.unwrap(), 3);
        let page = union.order_by_column("d.id", "desc").limit(2);
        assert_eq!(page.sum::<i64>("d.id").await.unwrap(), Some(33));
        assert_eq!(page.count().await.unwrap(), 2);
        let raw = || db.table(Expression::new("(select 5 as id) as source_row"));
        assert_eq!(
            Db::union_all([raw(), raw()])
                .unwrap()
                .count()
                .await
                .unwrap(),
            2
        );

        let mut combined = left()
            .select(["a.*", "c.*"])
            .union_all(&mut right().select(["b.*", "d.*"]))
            .unwrap();
        let mut tx = db.begin_transaction().await.unwrap();
        tx.statement("insert into verify_union_children values (13,1)", &[])
            .await
            .unwrap();
        let transaction_rows = tx
            .table("union_parents")
            .from_sub(&mut combined, "combined")
            .unwrap();
        assert_eq!(transaction_rows.count().await.unwrap(), 4);
        assert_eq!(
            transaction_rows
                .order_by_column("d.id", "desc")
                .limit(2)
                .count()
                .await
                .unwrap(),
            2
        );
        tx.roll_back(None).await.unwrap();
        assert_eq!(page.count().await.unwrap(), 2);
        assert_eq!(db.table("union_children").count().await.unwrap(), 3);

        db.unprepared("drop table verify_union_children; drop table verify_union_parents")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn named_scalar_subqueries_keep_source_columns_bindings_and_executor() {
    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let mut config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    config["prefix"] = "sp_".into();
    let db = connection(config);
    for statement in [
        "create table sp_scalar_authors (id bigint primary key, label varchar(16) not null)",
        "create table sp_scalar_posts (author_id bigint not null, score bigint not null)",
        "insert into sp_scalar_authors values (1, 'first'), (2, 'second')",
        "insert into sp_scalar_posts values (1, 4), (1, 7), (2, 9)",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    let authors = || db.table("scalar_authors as a");
    let max_score = |query: Builder<'static>, threshold| {
        query
            .select([col("p.score").max()])
            .filter(col("p.author_id").eq(col("a.id")) & col("p.score").ge(threshold))
    };
    let posts = |threshold| max_score(db.table("scalar_posts as p"), threshold);
    let ranked = authors()
        .select(("a.id", posts(4).alias("best.score")))
        .add_select([posts(8).alias("high_score")])
        .filter(col("a.id").ge(1))
        .order_by(posts(2).desc());
    assert_eq!(ranked.get_columns(), ["a.id", "best.score", "high_score"]);
    assert_eq!(
        ranked.get_bindings().unwrap(),
        [4, 8, 1, 2].map(Value::from)
    );
    let rows = ranked.get_rows().await.unwrap();
    assert_eq!(rows[0].get("id"), Some(&2.into()));
    assert_eq!(rows[0].get("best.score"), Some(&9.into()));
    assert_eq!(rows[1].get("high_score"), Some(&Value::Null));
    assert!(rows[0].get("label").is_none());

    let extra = Db::sub(
        db.table("scalar_authors")
            .select(["label as join_only"])
            .limit(1),
        "e",
    );
    let appended = authors()
        .cross_join(extra)
        .add_select(((col("a.id") * 10).alias("scaled"), posts(3).alias("best")))
        .order_by(posts(2).asc());
    assert_eq!(appended.get_columns(), ["a.*", "scaled", "best"]);
    assert_eq!(
        appended.get_bindings().unwrap(),
        [10, 3, 2].map(Value::from)
    );
    let rows = appended.get_rows().await.unwrap();
    assert_eq!(rows[0].get("label"), Some(&"first".into()));
    assert_eq!(rows[0].get("best"), Some(&7.into()));
    assert!(rows[0].get("join_only").is_none());

    let top = || db.table("scalar_posts").select([col("score").max()]);
    let schema = match driver.as_str() {
        "sqlite" => "main",
        "pgsql" => "public",
        _ => db.get_database_name(),
    };
    let raw = db.table(Expression::new("(select 1 as id, 'raw' as label) as r"));
    let derived = db.table(Db::sub(db.table("scalar_authors"), "d"));
    let qualified = db.table(format!("{schema}.scalar_authors"));
    let plain = db.table("scalar_authors");
    let branch = |id| db.table("scalar_authors").filter(col("id").eq(id));
    let union = Db::union_all([branch(1), branch(2)]).unwrap();
    for (source, wildcard) in [
        (raw, "*".to_owned()),
        (derived, "d.*".to_owned()),
        (qualified, format!("{schema}.scalar_authors.*")),
        (plain, "scalar_authors.*".to_owned()),
        (union, "scalar_authors.*".to_owned()),
    ] {
        let query = source.add_select([top().alias("top")]);
        assert_eq!(query.get_columns(), [wildcard.as_str(), "top"]);
        let row = query.first_row().await.unwrap().unwrap();
        assert_eq!(row.get("top"), Some(&9.into()));
        assert!(row.get("label").is_some());
    }
    assert_eq!(
        authors().select_raw("1 as one", vec![]).get_columns(),
        ["1 as one"]
    );
    assert_eq!(
        authors()
            .select_sub(&mut posts(1), "best")
            .unwrap()
            .get_columns(),
        ["best"]
    );
    assert_eq!(
        authors()
            .add_select_sub(&mut posts(1), "best")
            .unwrap()
            .get_columns(),
        ["a.*", "best"]
    );
    let legacy_column = posts(1).scalar_subquery().unwrap().alias("best");
    assert_eq!(
        authors().add_select([legacy_column]).get_columns(),
        ["a.*", "best"]
    );

    let rejected = posts(1).before_query(|_| Err(DatabaseError::InvalidQuery("scalar callback")));
    assert!(matches!(
        authors()
            .add_select([rejected.alias("best")])
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("scalar callback"))
    ));
    assert!(matches!(
        authors().select([posts(1).alias("")]).get_rows().await,
        Err(DatabaseError::InvalidQuery("identifier"))
    ));
    let unrelated = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        authors()
            .order_by(unrelated.table("elsewhere").select(["id"]).desc())
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("subquery connection"))
    ));
    if driver == "mysql"
        && let Ok(url) = std::env::var("TEST_SCALAR_REPORTING_MYSQL_URL")
    {
        let reporting = connection(json!({"url":url,"prefix":"sp_"}));
        reporting
            .statement("create table sp_scalar_remote (score bigint not null)", &[])
            .await
            .unwrap();
        reporting
            .statement("insert into sp_scalar_remote values (13)", &[])
            .await
            .unwrap();
        let remote = reporting
            .table("scalar_remote")
            .select([col("score").max()]);
        let row = authors()
            .add_select([remote.alias("remote_score")])
            .first_row()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.get("remote_score"), Some(&13.into()));
        reporting
            .statement("drop table sp_scalar_remote", &[])
            .await
            .unwrap();
        println!("MySQL 跨库标量投影通过");
    }

    let mut tx = db.begin_transaction().await.unwrap();
    tx.statement("insert into sp_scalar_posts values (1, 55)", &[])
        .await
        .unwrap();
    let outer = tx.table("scalar_authors as a");
    let column = max_score(outer.subquery("scalar_posts as p"), 1).alias("best");
    let default = max_score(Db::table("scalar_posts as p").unwrap(), 1).alias("default_best");
    let row = outer
        .add_select([column, default])
        .filter(col("a.id").eq(1))
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("best"), Some(&55.into()));
    assert_eq!(row.get("default_best"), Some(&55.into()));
    let invalid = tx
        .table("scalar_posts")
        .connection("different")
        .select(["score"])
        .alias("invalid");
    assert!(matches!(
        tx.table("scalar_authors").add_select([invalid]).get_rows().await,
        Err(DatabaseError::Subquery(error)) if matches!(error.as_ref(), DatabaseError::InvalidQuery("query transaction connection"))
    ));
    tx.roll_back(None).await.unwrap();
    let row = authors()
        .add_select([posts(1).alias("best")])
        .filter(col("a.id").eq(1))
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.get("best"), Some(&7.into()));
    db.statement("drop table sp_scalar_posts", &[])
        .await
        .unwrap();
    db.statement("drop table sp_scalar_authors", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn heterogeneous_projections_keep_order_and_replace_projection_bindings() {
    let driver = std::env::var("QUERY_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        other => panic!("未知验收驱动 {other}"),
    };
    let db = connection(config);
    db.statement(
        "create table tuple_scores (id bigint primary key, score bigint not null)",
        &[],
    )
    .await
    .unwrap();
    db.statement("insert into tuple_scores values (1, 10), (2, 20)", &[])
        .await
        .unwrap();

    let table = || db.table("tuple_scores");
    let adjusted = Expression::new("score + ? as adjusted").with_bindings(vec![7.into()]);
    let query = table()
        .select_raw("score + ? as stale", vec![99.into()])
        .set_bindings(vec![99.into()], Some("select"))
        .unwrap()
        .filter(col("id").eq(2))
        .select(("id", &adjusted))
        .add_select((
            "id",
            (col("score") * 3).alias("tripled"),
            String::from("score"),
        ));
    assert_eq!(
        query.get_columns(),
        ["id", "score + ? as adjusted", "tripled", "score"]
    );
    assert_eq!(query.get_bindings().unwrap(), [7, 3, 2].map(Value::from));
    let row = query.first_row().await.unwrap().unwrap();
    for (name, value) in [("id", 2), ("adjusted", 27), ("tripled", 60), ("score", 20)] {
        assert_eq!(row.get(name), Some(&Value::from(value)), "{name}");
    }
    assert!(row.get("stale").is_none());

    let borrowed = ["id", "score"];
    let owned = borrowed.map(String::from).to_vec();
    assert_eq!(
        table()
            .select::<&str>(borrowed.iter().copied())
            .get_columns(),
        borrowed
    );
    assert_eq!(table().select(owned.as_slice()).get_columns(), borrowed);
    assert_eq!(table().select(("id",)).get_columns(), ["id"]);
    assert_eq!(
        table()
            .select((
                "id",
                col("score"),
                "id",
                "id",
                "id",
                "id",
                "id",
                "id",
                "id",
                "id",
                "id",
                "id"
            ))
            .get_columns()
            .len(),
        12
    );
    assert!(matches!(
        table()
            .select(("id", col("score").alias("")))
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    db.statement("drop table tuple_scores", &[]).await.unwrap();
}

#[tokio::test]
async fn aggregate_projections_compile_and_execute_with_the_selected_dialect() {
    let driver = std::env::var("AGGREGATE_PROJECTION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let mut config = match driver.as_str() {
        "sqlite" => json!({"driver":"sqlite","database":":memory:"}),
        "pgsql" => json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()}),
        "mysql" => json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()}),
        _ => panic!("未知验收驱动 {driver}"),
    };
    config["prefix"] = "ap_".into();
    let db = connection(config);
    db.statement(
        "create table ap_scores (id bigint primary key, category varchar(8), points bigint)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into ap_scores values (1, 'A', 4), (2, 'A', 4), (3, 'A', null), (4, 'A', 10), (5, 'B', 9)",
        &[],
    )
    .await
    .unwrap();

    let alias = "adjusted.\"` total";
    let adjusted =
        Column::from(Expression::new("coalesce(points, ?)").with_bindings(vec![2.into()]));
    let query = db
        .table("scores as s")
        .select([
            col("s.category"),
            col("*").count().alias("entries"),
            col("s.points").count().alias("scored"),
            col("s.points").count_distinct().alias("different"),
            col("s.points").sum().alias("total"),
            col("s.points").avg().alias("average"),
            col("s.points").min().alias("lowest"),
            col("s.points").max().alias("highest"),
        ])
        .add_select([adjusted.sum().alias(alias)])
        .r#where("s.category", "=", "A")
        .group_by(["s.category"]);
    let statement = query.to_sql().unwrap().text().to_owned();
    let score_column = if driver == "mysql" {
        "`ap_s`.`points`"
    } else {
        "\"ap_s\".\"points\""
    };
    assert!(
        statement.contains(&format!("count(distinct {score_column})")),
        "{statement}"
    );
    assert_eq!(
        query.get_bindings().unwrap(),
        [Value::from(2), Value::from("A")]
    );
    assert_eq!(query.get_columns().last(), Some(&alias));
    let row = query.first_row().await.unwrap().unwrap();
    assert_eq!(row.get("category"), Some(&Value::from("A")));
    for (name, expected) in [
        ("entries", 4),
        ("scored", 3),
        ("different", 2),
        ("total", 18),
        ("average", 6),
        ("lowest", 4),
        ("highest", 10),
        (alias, 20),
    ] {
        let value = row.get(name).unwrap();
        let actual = match value {
            Value::Integer(value) => *value as f64,
            Value::Unsigned(value) => *value as f64,
            Value::Real(value) => *value,
            Value::Text(value) => value.parse().unwrap(),
            _ => panic!("{name}: {value:?}"),
        };
        assert_eq!(actual, f64::from(expected), "{name}");
    }

    let empty = db
        .table("scores")
        .select([
            col("points").count_distinct().alias("different"),
            col("points").sum().alias("total"),
        ])
        .r#where("category", "=", "missing")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        empty.get("different"),
        Some(Value::Integer(0) | Value::Unsigned(0))
    ));
    assert_eq!(empty.get("total"), Some(&Value::Null));
    assert!(matches!(
        db.table("scores")
            .value_untyped(col("points").sum().alias(""))
            .await,
        Err(DatabaseError::InvalidQuery(_))
    ));
    db.statement("drop table ap_scores", &[]).await.unwrap();
}

#[tokio::test]
async fn query_scopes_apply_selected_filters_and_keep_the_transaction() {
    let driver = std::env::var("QUERY_SCOPE_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    db.statement(
        "create table query_scope_items (id bigint primary key)",
        &[],
    )
    .await
    .unwrap();
    db.statement("insert into query_scope_items values (1), (2), (3)", &[])
        .await
        .unwrap();

    fn visible(query: Builder<'_>) -> Builder<'_> {
        query.r#where("id", ">=", 2).order_by_column("id", "asc")
    }

    let query = db
        .table("query_scope_items")
        .scope(visible)
        .when(false, |_| panic!("跳过的布尔子句被调用"))
        .when_some(None::<i64>, |_, _| panic!("缺省值的子句被调用"));
    assert_eq!(query.get_bindings().unwrap(), [Value::from(2)]);
    assert_eq!(
        query.pluck_values("id").await.unwrap(),
        [2, 3].map(Value::from)
    );

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("insert into query_scope_items values (4)", &[])
        .await
        .unwrap();
    let query = transaction
        .table("query_scope_items")
        .scope(visible)
        .when(true, |query| query.r#where("id", "<=", 4))
        .when_some(Some(3_i64), |query, after_id| {
            query.r#where("id", ">", after_id)
        })
        .use_write_connection();
    assert_eq!(query.get_bindings().unwrap(), [2, 4, 3].map(Value::from));
    assert_eq!(query.pluck_values("id").await.unwrap(), [Value::from(4)]);
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        db.table("query_scope_items")
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    db.statement("drop table query_scope_items", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn null_safe_null_comparison_preserves_adjacent_bindings() {
    let config = match std::env::var("NULL_SAFE_WHERE_TEST_URL") {
        Ok(url) => json!({"url":url}),
        Err(std::env::VarError::NotPresent) => json!({"driver":"sqlite","database":":memory:"}),
        Err(error) => panic!("无法读取空值比较测试数据库地址：{error}"),
    };
    let db = connection(config);
    db.statement(
        "create table null_safe_where_items (id bigint, score bigint)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into null_safe_where_items values (1,null),(2,7),(3,null)",
        &[],
    )
    .await
    .unwrap();
    let query = db
        .table("null_safe_where_items")
        .r#where("id", ">", 1)
        .r#where("score", "<=>", Value::Null)
        .r#where("id", "<", 4);
    assert!(query.to_sql().unwrap().text().contains(" is null and "));
    assert_eq!(
        query.get_bindings().unwrap(),
        [Value::from(1), Value::from(4)]
    );
    assert_eq!(query.pluck_values("id").await.unwrap(), [Value::from(3)]);
}

#[tokio::test]
async fn fetch_using_maps_buffered_and_streamed_query_rows() {
    let config = match std::env::var("FETCH_USING_TEST_URL") {
        Ok(url) => json!({"url":url}),
        Err(std::env::VarError::NotPresent) => json!({"driver":"sqlite","database":":memory:"}),
        Err(error) => panic!("无法读取取数测试数据库地址：{error}"),
    };
    let db = connection(config);
    db.statement("create table fetch_items (id bigint)", &[])
        .await
        .unwrap();
    db.statement("insert into fetch_items values (1), (2)", &[])
        .await
        .unwrap();
    let query = || db.table("fetch_items").order_by_column("id", "asc");
    let id = |row: openrust::database::Row| match row.get("id") {
        Some(Value::Integer(id)) => Ok(*id),
        _ => Err(DatabaseError::InvalidQuery("expected integer id")),
    };
    assert_eq!(query().fetch_using(id).get().await.unwrap(), [1, 2]);
    assert_eq!(query().fetch_using(id).first().await.unwrap(), Some(1));
    assert_eq!(
        query()
            .r#where("id", "=", 2)
            .fetch_using(id)
            .sole()
            .await
            .unwrap(),
        2
    );
    assert!(matches!(
        query().fetch_using(id).sole().await,
        Err(DatabaseError::MultipleRecordsFound { count: 2 })
    ));
    assert_eq!(
        query()
            .r#where("id", "=", 0)
            .fetch_using(id)
            .first()
            .await
            .unwrap(),
        None
    );
    let mut transaction = db.begin_transaction().await.unwrap();
    let mut rows = transaction
        .table("fetch_items")
        .order_by_column("id", "asc")
        .fetch_using(|row| match id(row)? {
            2 => Err(DatabaseError::InvalidQuery("mapper rejected row")),
            id => Ok(id),
        })
        .cursor();
    assert_eq!(rows.try_next().await.unwrap(), Some(1));
    assert!(matches!(
        rows.try_next().await,
        Err(DatabaseError::InvalidQuery("mapper rejected row"))
    ));
    assert_eq!(rows.try_next().await.unwrap(), None);
    drop(rows);
    transaction.roll_back(None).await.unwrap();
}

#[tokio::test]
async fn dynamic_where_binds_in_order_and_preserves_boolean_precedence() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    db.statement(
        "create table dynamic_items (id integer, first_name text, order_number integer, deleted_at text)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into dynamic_items values (1,'Ada',3,'deleted'),(2,'Grace',7,null),(3,'Grace',7,'deleted')",
        &[],
    )
    .await
    .unwrap();
    let query = db
        .table("dynamic_items")
        .dynamic_where(
            "whereFirstNameOrOrderNumberAndDeletedAt",
            vec!["Ada".into(), 7.into(), Value::Null, 99.into()],
        )
        .unwrap()
        .order_by_column("id", "asc");
    assert_eq!(
        query.get_bindings().unwrap(),
        [Value::from("Ada"), Value::from(7)]
    );
    assert_eq!(
        query.pluck_values("id").await.unwrap(),
        [Value::from(1), Value::from(2)]
    );
    assert!(
        db.table("dynamic_items")
            .dynamic_where("where", vec![])
            .is_err()
    );
}

#[tokio::test]
async fn query_metadata_reports_explicit_projection_and_outer_union_pagination() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    let query = db.table("items");
    assert!(query.get_columns().is_empty());
    assert_eq!(query.get_limit(), None);
    assert_eq!(query.get_offset(), None);
    let query = query
        .select(["id"])
        .select_raw("? as extra", vec![1.into()])
        .limit(3)
        .offset(4);
    assert_eq!(query.get_columns(), ["id", "? as extra"]);
    assert_eq!(query.get_limit(), Some(3));
    assert_eq!(query.get_offset(), Some(4));
    let query = query
        .union_all(&mut db.table("other").select(["id", "extra"]))
        .unwrap();
    assert_eq!(query.get_limit(), None);
    assert_eq!(query.get_offset(), None);
    let query = query.limit(8).offset(2);
    assert_eq!(query.get_columns(), ["id", "? as extra"]);
    assert_eq!(query.get_limit(), Some(8));
    assert_eq!(query.get_offset(), Some(2));
}

#[tokio::test]
async fn query_timeout_applies_to_one_mysql_select() {
    let sqlite = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(sqlite.table("items").timeout(Some(0)).is_err());
    assert!(sqlite.table("items").timeout(Some(u32::MAX)).is_err());
    assert_eq!(
        sqlite
            .table("items")
            .timeout(Some(1))
            .unwrap()
            .to_sql()
            .unwrap()
            .text(),
        "select * from \"items\""
    );

    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let db = connection(json!({"url":url,"max_connections":1}));
    db.statement("create table timeout_items (id integer)", &[])
        .await
        .unwrap();
    db.statement("insert into timeout_items values (1)", &[])
        .await
        .unwrap();
    let mut timed = db
        .table("timeout_items")
        .select_raw("sleep(?) + id as result", vec![2.into()])
        .timeout(Some(1))
        .unwrap();
    let cloned = timed.clone_query();
    assert!(
        cloned
            .to_sql()
            .unwrap()
            .text()
            .starts_with("select /*+ MAX_EXECUTION_TIME(1000) */")
    );
    assert_eq!(cloned.get_bindings().unwrap(), [Value::from(2)]);
    assert!(
        !cloned
            .timeout(None)
            .unwrap()
            .to_sql()
            .unwrap()
            .text()
            .contains("MAX_EXECUTION_TIME")
    );
    let exists = db
        .table("timeout_items")
        .where_raw("sleep(?) = 0", vec![2.into()])
        .timeout(Some(1))
        .unwrap();
    let union = db
        .table("timeout_items")
        .select(["id"])
        .union_all(
            &mut db
                .table("timeout_items")
                .select_raw("sleep(?) + id", vec![2.into()]),
        )
        .unwrap()
        .timeout(Some(1))
        .unwrap();
    assert!(
        union
            .to_sql()
            .unwrap()
            .text()
            .starts_with("(select /*+ MAX_EXECUTION_TIME(1000) */")
    );
    let mut grouped = db
        .table("timeout_items")
        .where_raw("sleep(?) = 0", vec![2.into()])
        .group_by(["id"])
        .timeout(Some(1))
        .unwrap();
    let mut union_count = db
        .table("timeout_items")
        .select(["id"])
        .union_all(
            &mut db
                .table("timeout_items")
                .select(["id"])
                .where_raw("sleep(?) = 0", vec![2.into()]),
        )
        .unwrap()
        .timeout(Some(1))
        .unwrap();
    let page = db
        .table("timeout_items")
        .where_raw("sleep(?) = 0", vec![2.into()])
        .timeout(Some(1))
        .unwrap();
    let cursor = db
        .table("timeout_items")
        .where_raw("sleep(?) = 0", vec![2.into()])
        .timeout(Some(1))
        .unwrap()
        .cursor_rows();
    let assert_timeout = |operation: &str, result: Result<(), DatabaseError>| match result {
        Err(error) => assert_eq!(
            error.as_server_error().unwrap().mysql_errno,
            Some(3024),
            "{operation}"
        ),
        other => panic!("{operation} 预期 MySQL 停止超时查询，实际为 {other:?}"),
    };
    for (operation, result) in [
        ("cursor", cursor.try_collect::<Vec<_>>().await.map(|_| ())),
        (
            "grouped count",
            grouped.get_count_for_pagination("*").await.map(|_| ()),
        ),
        (
            "union count",
            union_count.get_count_for_pagination("*").await.map(|_| ()),
        ),
        (
            "page",
            page.paginate_with(openrust::pagination::PageOptions {
                per_page: Some(1),
                total: Some(1),
                ..Default::default()
            })
            .await
            .map(|_| ()),
        ),
        ("select", timed.get_rows().await.map(|_| ())),
        ("exists", exists.exists().await.map(|_| ())),
        ("union", union.get_rows().await.map(|_| ())),
    ] {
        assert_timeout(operation, result);
    }
    let mut transaction = db.begin_transaction().await.unwrap();
    let transactional = transaction
        .table("timeout_items")
        .where_raw("sleep(?) = 0", vec![2.into()])
        .timeout(Some(1))
        .unwrap()
        .get_rows()
        .await;
    assert_timeout("transaction", transactional.map(|_| ()));
    transaction
        .statement("insert into timeout_items values (2)", &[])
        .await
        .unwrap();
    assert_eq!(
        transaction
            .table("timeout_items")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        db.table("timeout_items").count_column("*").await.unwrap(),
        1
    );
}

#[tokio::test]
async fn merge_wheres_preserves_boolean_order_and_only_where_bindings() {
    let driver = std::env::var("MERGE_WHERE_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    db.statement("create table merge_where_items (id bigint)", &[])
        .await
        .unwrap();
    db.statement("insert into merge_where_items values (1), (2), (3)", &[])
        .await
        .unwrap();
    let incoming = db
        .table("merge_where_items")
        .select_raw("? as omitted", vec![99.into()])
        .or_where("id", "=", 90)
        .set_bindings(vec![2.into()], Some("where"))
        .unwrap()
        .r#where("id", "<", 3);
    let query = db
        .table("merge_where_items")
        .r#where("id", "=", 80)
        .set_bindings(vec![1.into()], Some("where"))
        .unwrap()
        .merge_wheres(&incoming)
        .unwrap()
        .r#where("id", ">", 1)
        .order_by_column("id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [1, 2, 3, 1].map(Value::from));
    let rows = query.get_rows().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("id"), Some(&1.into()));
    assert_eq!(rows[1].get("id"), Some(&2.into()));
}

#[tokio::test]
async fn select_expression_preserves_alias_and_bindings() {
    let driver = std::env::var("SELECT_EXPRESSION_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    db.statement("create table projection_items (id bigint)", &[])
        .await
        .unwrap();
    db.statement("insert into projection_items values (1), (2)", &[])
        .await
        .unwrap();
    let query = db
        .table("projection_items")
        .select(["id"])
        .r#where("id", "=", 2)
        .select_expression(
            Expression::new("id + ?").with_bindings(vec![40.into()]),
            "adjusted score",
        )
        .unwrap();
    assert_eq!(query.get_bindings().unwrap(), [40.into(), 2.into()]);
    let rows = query.get_rows().await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("id"), Some(&2.into()));
    assert_eq!(rows[0].get("adjusted score"), Some(&42.into()));
}

#[tokio::test]
async fn query_can_dump_bound_sql_and_then_execute() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    db.statement("create table items (name text)", &[])
        .await
        .unwrap();
    db.statement("insert into items values (?)", &["O'Neil".into()])
        .await
        .unwrap();
    let mut query = db.table("items").r#where("name", "=", "O'Neil");
    let mut parameterized = Vec::new();
    query.dump_to(&mut parameterized, &[&"调试上下文"]).unwrap();
    let diagnostic = "select * from \"items\" where \"name\" = ?\n[Text(\"O'Neil\")]";
    assert_eq!(
        String::from_utf8(parameterized).unwrap(),
        format!("{diagnostic}\n\"调试上下文\"\n")
    );
    assert!(matches!(
        query.dd(),
        Err(DatabaseError::DumpAndDie(output)) if output == diagnostic
    ));
    let mut dump = Vec::new();
    query.dump_raw_sql_to(&mut dump).unwrap();
    assert_eq!(
        dump,
        b"select * from \"items\" where \"name\" = 'O''Neil'\n"
    );
    assert_eq!(query.get_bindings().unwrap(), vec!["O'Neil".into()]);
    assert!(matches!(
        query.dd_raw_sql(),
        Err(DatabaseError::DumpAndDie(sql)) if sql.as_bytes() == &dump[..dump.len() - 1]
    ));
    assert!(query.exists().await.unwrap());
}

#[tokio::test]
async fn query_groups_a_nested_builders_where_bindings_inside_the_outer_transaction() {
    let driver = std::env::var("NESTED_QUERY_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    let identifier_quote = if driver == "mysql" { '`' } else { '"' };
    db.statement("create table items (id integer, name text)", &[])
        .await
        .unwrap();
    let mut tx = db.begin_transaction().await.unwrap();
    tx.insert(
        "insert into items values (1, 'first'), (2, 'second'), (3, 'third')",
        &[],
    )
    .await
    .unwrap();

    let query = tx
        .table("items as i")
        .select(["i.id"])
        .r#where("i.id", "=", 1);
    let empty = query.for_nested_where();
    assert_eq!(
        empty.get_connection().unwrap().get_name(),
        query.get_connection().unwrap().get_name()
    );
    assert!(empty.get_columns().is_empty());
    assert!(empty.get_bindings().unwrap().is_empty());
    let group = query
        .for_nested_where()
        .select_raw("? as ignored", vec![999.into()])
        .r#where("i.id", "=", 99)
        .set_bindings(vec![2.into()], Some("where"))
        .unwrap()
        .r#where("i.name", "=", "second")
        .order_by_raw("?", vec![888.into()]);
    let from = format!(
        "from {identifier_quote}items{identifier_quote} as {identifier_quote}i{identifier_quote}"
    );
    assert!(group.to_sql().unwrap().text().contains(&from));
    let query = query
        .add_nested_where_query(empty, false)
        .add_nested_where_query(group, true)
        .order_by_column("i.id", "asc");
    let expected_sql = "select \"i\".\"id\" from \"items\" as \"i\" where \"i\".\"id\" = ? or (\"i\".\"id\" = ? and \"i\".\"name\" = ?) order by \"i\".\"id\" asc";
    assert_eq!(
        query.to_sql().unwrap().text(),
        expected_sql.replace('"', &identifier_quote.to_string())
    );
    assert_eq!(
        query.get_bindings().unwrap(),
        [1.into(), 2.into(), "second".into()]
    );
    let rows = query.get_rows().await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("id"), Some(&1.into()));
    assert_eq!(rows[1].get("id"), Some(&2.into()));

    let query = tx
        .table("items as i")
        .r#where("i.id", "=", 3)
        .where_exists_with(
            |inner| {
                inner
                    .from("items as j")
                    .where_column("j.id", "=", "i.id")
                    .r#where("j.name", "=", "third")
            },
            true,
            true,
        )
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [3.into(), "third".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 2.into(), 3.into()]
    );

    let query = tx.table("items as i").r#where("i.id", ">", 1);
    let mut inner = query
        .subquery("items as j")
        .where_column("j.id", "=", "i.id")
        .r#where("j.name", "=", "third");
    let query = query
        .add_where_exists_query(&mut inner, false, false)
        .unwrap();
    assert_eq!(query.get_bindings().unwrap(), [1.into(), "third".into()]);
    assert_eq!(query.pluck_values("i.id").await.unwrap(), [3.into()]);

    let aggregate = |inner: openrust::database::query::Builder<'static>| {
        inner
            .from("items as j")
            .select_raw("max(j.id)", Vec::new())
            .where_column("j.id", "<=", "i.id")
            .r#where("j.name", "!=", "third")
    };
    let query = tx
        .table("items as i")
        .r#where("i.id", "=", 1)
        .where_sub_with("i.id", ">", aggregate, true)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [1.into(), "third".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 3.into()]
    );

    let query = tx.table("items as i").r#where("i.id", "=", 2);
    let mut inner = aggregate(query.subquery(""));
    let query = query
        .or_where_sub("i.id", ">", &mut inner)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [2.into(), "third".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [2.into(), 3.into()]
    );

    let query = tx
        .table("items as i")
        .r#where("i.id", ">", 1)
        .where_sub_value_with(aggregate, "=", 2, false)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(
        query.get_bindings().unwrap(),
        [1.into(), "third".into(), 2.into()]
    );
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [2.into(), 3.into()]
    );

    let query = tx.table("items as i").r#where("i.id", "=", 2);
    let mut inner = query
        .subquery("items as j")
        .select(["j.id"])
        .where_column("j.id", "=", "i.id")
        .r#where("j.name", "=", "second");
    let query = query
        .where_sub_value(&mut inner, "=", Value::Null, true)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [2.into(), "second".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 2.into(), 3.into()]
    );

    let query = tx.table("items as i");
    let mut inner = aggregate(query.subquery(""));
    let query = query
        .where_sub_value(
            &mut inner,
            "<=>",
            Expression::new("?").with_bindings(vec![1.into()]),
            false,
        )
        .unwrap();
    assert_eq!(query.get_bindings().unwrap(), ["third".into(), 1.into()]);
    assert_eq!(query.pluck_values("i.id").await.unwrap(), [1.into()]);
    let subset = |inner: openrust::database::query::Builder<'static>| {
        inner
            .from("items as j")
            .select(["j.id"])
            .r#where("j.name", "=", "second")
    };
    let query = tx
        .table("items as i")
        .r#where("i.id", "=", 1)
        .where_in_sub_with("i.id", subset, true, false)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [1.into(), "second".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 2.into()]
    );

    let query = tx.table("items as i").r#where("i.id", "=", 3);
    let mut inner = subset(query.subquery(""));
    let query = query
        .or_where_not_in_sub("i.id", &mut inner)
        .unwrap()
        .order_by_column("i.id", "asc");
    assert_eq!(query.get_bindings().unwrap(), [3.into(), "second".into()]);
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 3.into()]
    );
    let nullify = |id| Expression::new("nullif(i.id, ?)").with_bindings(vec![id]);
    let query = tx
        .table("items as i")
        .r#where("i.id", "=", 1)
        .where_null_safe_equals_operands(nullify(1.into()), nullify(2.into()), true)
        .order_by_column("i.id", "asc");
    assert_eq!(
        query.get_bindings().unwrap(),
        [1.into(), 1.into(), 2.into()]
    );
    assert_eq!(
        query.pluck_values("i.id").await.unwrap(),
        [1.into(), 3.into()]
    );

    let query = tx.table("items as i").where_null_safe_equals_operands(
        nullify(2.into()),
        Value::Null,
        false,
    );
    assert_eq!(query.get_bindings().unwrap(), [2.into(), Value::Null]);
    assert_eq!(query.pluck_values("i.id").await.unwrap(), [2.into()]);
    tx.roll_back(None).await.unwrap();
    assert_eq!(db.table("items").count_column("*").await.unwrap(), 0);
}

#[tokio::test]
async fn sql_server_scalar_subquery_null_safe_comparison_preserves_each_binding_once() {
    let url = std::env::var("TEST_SQL_SERVER_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_SQL_SERVER").is_none());
    let db =
        connection(json!({"url":url.as_deref().unwrap_or("sqlsrv://sa:fixture@localhost/unused")}));
    let table = format!("scalar_subquery_{}", fastrand::u64(..));
    let mut outer = db.table(format!("{table} as i")).select(["i.id"]);
    let mut inner = outer
        .subquery(&format!("{table} as j"))
        .select_raw("max(j.id)", Vec::new())
        .where_column("j.id", "=", "i.id")
        .r#where("j.id", ">", 1);
    outer = outer.where_sub_value(&mut inner, "<=>", 2, false).unwrap();
    assert_eq!(
        outer.to_sql().unwrap().text(),
        format!(
            "select [i].[id] from [{table}] as [i] where exists (select (select max(j.id) from [{table}] as [j] where [j].[id] = [i].[id] and [j].[id] > @P1) intersect select @P2)"
        )
    );
    assert_eq!(outer.get_bindings().unwrap(), [1.into(), 2.into()]);
    if url.is_some() {
        db.statement(&format!("create table {table} (id int)"), &[])
            .await
            .unwrap();
        let result = async {
            db.statement(&format!("insert into {table} values (1), (2), (3)"), &[])
                .await?;
            let mut transaction = db.begin_transaction().await?;
            let matching = transaction
                .table(format!("{table} as i"))
                .join_columns(&format!("{table} as j"), "i.id", "=", "j.id")
                .select_raw("?", vec![99.into()])
                .r#where("j.id", "=", 2)
                .exists()
                .await?;
            assert!(matching);
            assert!(
                transaction
                    .table(&table)
                    .r#where("id", "=", 9)
                    .doesnt_exist()
                    .await?
            );
            transaction.roll_back(None).await?;
            outer.pluck_values("i.id").await
        }
        .await;
        db.statement(&format!("drop table {table}"), &[])
            .await
            .unwrap();
        assert_eq!(result.unwrap(), [2.into()]);
    }
}

#[tokio::test]
async fn query_today_predicates_use_the_application_date_and_column_order() {
    use openrust::{
        support::{
            Date as DateValue, DateTimezone,
            facades::{App, Date, Facade},
        },
        testing::TestApp,
    };
    let driver = std::env::var("NESTED_QUERY_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    db.statement(
        "create table query_calendar (id integer, starts_on date, ends_on date)",
        &[],
    )
    .await
    .unwrap();
    db.statement("insert into query_calendar values (1, '2026-03-08', '2026-03-09'), (2, '2026-03-09', '2026-03-09'), (3, '2026-03-10', '2026-03-10'), (4, null, null)", &[])
        .await.unwrap();
    db.statement(
        "create table query_moments (id integer, starts_at timestamp, ends_at timestamp)",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into query_moments values
        (1, '2026-03-09 01:59:59', '2026-03-09 02:00:01'),
        (2, '2026-03-09 02:00:00', '2026-03-09 02:00:00'),
        (3, '2026-03-09 02:00:01', '2026-03-09 02:00:01'),
        (4, null, null)",
        &[],
    )
    .await
    .unwrap();
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| Ok([("app".into(), json!({"timezone":"Asia/Shanghai"}))].into()))
    })
    .unwrap();
    app.boot().await.unwrap();
    let time = DateValue::from_utc("2026-03-08T18:00:00Z".parse().unwrap(), DateTimezone::UTC);
    App::set_facade_application(
        Some(app.app()),
        Date::with_test_now(Some(time), async {
            let table = || db.table("query_calendar").order_by_column("id", "asc");
            let exact = table().where_today(["starts_on", "ends_on"]).unwrap();
            assert_eq!(
                exact.get_bindings().unwrap(),
                ["2026-03-09".into(), "2026-03-09".into()]
            );
            assert_eq!(exact.pluck_values("id").await.unwrap(), [2.into()]);
            let either = table()
                .r#where("id", "=", 4)
                .or_where_today(["starts_on", "ends_on"])
                .unwrap();
            assert_eq!(
                either.pluck_values("id").await.unwrap(),
                [1.into(), 2.into(), 4.into()]
            );
            assert_eq!(
                table()
                    .where_before_today(["starts_on"])
                    .unwrap()
                    .pluck_values("id")
                    .await
                    .unwrap(),
                [1.into()]
            );
            assert_eq!(
                table()
                    .where_today_or_before(["starts_on"])
                    .unwrap()
                    .pluck_values("id")
                    .await
                    .unwrap(),
                [1.into(), 2.into()]
            );
            assert_eq!(
                table()
                    .where_after_today(["starts_on"])
                    .unwrap()
                    .pluck_values("id")
                    .await
                    .unwrap(),
                [3.into()]
            );
            assert_eq!(
                table()
                    .where_today_or_after(["starts_on"])
                    .unwrap()
                    .pluck_values("id")
                    .await
                    .unwrap(),
                [2.into(), 3.into()]
            );

            let moments = || db.table("query_moments").order_by_column("id", "asc");
            for (query, expected) in [
                (moments().where_past(["starts_at"]), vec![1.into()]),
                (
                    moments().where_now_or_past(["starts_at"]),
                    vec![1.into(), 2.into()],
                ),
                (moments().where_future(["starts_at"]), vec![3.into()]),
                (
                    moments().where_now_or_future(["starts_at"]),
                    vec![2.into(), 3.into()],
                ),
            ] {
                assert_eq!(query.unwrap().pluck_values("id").await.unwrap(), expected);
            }
            let either = moments()
                .r#where("id", "=", 4)
                .or_where_future(["starts_at", "ends_at"])
                .unwrap();
            assert_eq!(
                either.get_bindings().unwrap(),
                [
                    4.into(),
                    "2026-03-09 02:00:00".into(),
                    "2026-03-09 02:00:00".into()
                ]
            );
            assert_eq!(
                either.pluck_values("id").await.unwrap(),
                [1.into(), 3.into(), 4.into()]
            );
            assert!(
                moments()
                    .where_future(["starts_at", "ends_at"])
                    .unwrap()
                    .get_bindings()
                    .unwrap()
                    .len()
                    == 2
            );
            assert_eq!(
                moments()
                    .where_future(["starts_at", "ends_at"])
                    .unwrap()
                    .pluck_values("id")
                    .await
                    .unwrap(),
                [3.into()]
            );
        }),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn sole_query_requires_exactly_one_row_on_the_selected_driver() {
    let driver = std::env::var("SOLE_QUERY_DRIVER").unwrap_or_else(|_| "sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => connection(json!({"driver":"sqlite","database":":memory:"})),
        "pgsql" => connection(json!({"url":std::env::var("TEST_POSTGRES_URL").unwrap()})),
        "mysql" => connection(json!({"url":std::env::var("TEST_MYSQL_URL").unwrap()})),
        _ => panic!("未知验收驱动 {driver}"),
    };
    db.statement(
        "CREATE TABLE query_sole_items (id BIGINT PRIMARY KEY, label VARCHAR(20))",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO query_sole_items VALUES (1, NULL), (2, 'second'), (3, 'third')",
        &[],
    )
    .await
    .unwrap();
    let table = || db.table("query_sole_items");
    for (minimum, expected_total) in [(0, 3), (3, 0)] {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = Arc::new(AtomicUsize::new(0));
        let observed = calls.clone();
        let page = table()
            .r#where("id", ">", minimum)
            .order_by_column("id", "asc")
            .after_query(move |rows| {
                observed.fetch_add(1, Ordering::SeqCst);
                if let Some(row) = rows.first() {
                    assert_eq!(
                        row.get("aggregate"),
                        Some(&Value::Integer(expected_total as i64))
                    );
                }
                Ok(rows)
            })
            .paginate_with(openrust::pagination::PageOptions {
                per_page: Some(2),
                page: Some(3),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(page.total(), expected_total);
        assert!(page.items().is_empty());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1 + usize::from(expected_total > 0)
        );
    }
    let count_replacement = db
        .select(r#"SELECT 17 AS metadata, 1 AS "AGGREGATE""#, &[])
        .await
        .unwrap();
    for grouped in [false, true] {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let begins = Arc::new(AtomicUsize::new(0));
        let observed = begins.clone();
        let count_replacement = count_replacement.clone();
        let query = table()
            .before_query(move |query| {
                observed.fetch_add(1, Ordering::SeqCst);
                Ok(query.r#where("id", ">", 1))
            })
            .after_query(move |rows| {
                if rows
                    .first()
                    .is_some_and(|row| row.get("aggregate").is_some())
                {
                    return Ok(count_replacement.clone());
                }
                Ok(rows)
            });
        let query = if grouped {
            query.group_by(["id"])
        } else {
            query
        };
        let page = query
            .order_by_column("id", "asc")
            .paginate_rows(2)
            .await
            .unwrap();
        assert_eq!(page.total(), if grouped { 2 } else { 1 });
        assert_eq!(page.items().len(), 2);
        assert_eq!(page.items()[0].get("id"), Some(&Value::Integer(2)));
        assert_eq!(begins.load(Ordering::SeqCst), 2);
    }
    let mut no_count = table().after_query(|_| Ok(Vec::new()));
    assert_eq!(no_count.get_count_for_pagination("*").await.unwrap(), 0);
    for (literal, expected) in [
        ("' 7 '", Some(7)),
        ("null", Some(0)),
        ("'-1'", None),
        ("'1.5'", None),
    ] {
        let replacement = db
            .select(&format!("select {literal} as aggregate"), &[])
            .await
            .unwrap();
        let normal = table()
            .after_query({
                let replacement = replacement.clone();
                move |_| Ok(replacement.clone())
            })
            .count_column("*")
            .await;
        let mut paged = table().after_query(move |_| Ok(replacement.clone()));
        let paged = paged.get_count_for_pagination("*").await;
        if let Some(expected) = expected {
            assert_eq!(normal.unwrap(), expected, "{literal}");
            assert_eq!(paged.unwrap(), expected, "{literal}");
        } else {
            assert!(
                matches!(normal, Err(DatabaseError::InvalidQuery(_))),
                "{literal}"
            );
            assert!(
                matches!(paged, Err(DatabaseError::InvalidQuery(_))),
                "{literal}"
            );
        }
    }
    let query = table().where_raw("id = ?", vec![99.into()]);
    let bindings = query.clean_bindings([
        ValueOperand::from(Expression::new("id + ?").with_bindings(vec![10.into()])),
        ValueOperand::from(2),
    ]);
    assert_eq!(bindings, [Value::Integer(2)]);
    assert_eq!(
        query
            .set_bindings(bindings, None)
            .unwrap()
            .value_untyped("label")
            .await
            .unwrap(),
        Value::from("second")
    );
    assert_eq!(
        table().aggregate("MIN", "label").await.unwrap(),
        Value::from("second")
    );
    assert_eq!(
        table()
            .select(["label", "query_sole_items.id AS SelectedId"])
            .order_by_column("id", "asc")
            .pluck_values("query_sole_items.id aS SelectedId")
            .await
            .unwrap(),
        [1.into(), 2.into(), 3.into()]
    );
    assert_eq!(
        table()
            .select(["label", "id"])
            .order_by_column("id", "asc")
            .implode("query_sole_items.label", "|")
            .await
            .unwrap(),
        "|second|third"
    );
    let keyed = table()
        .select(["label", "id"])
        .select_raw(
            "case when id < 3 then '1' else null end as grouping_key",
            vec![],
        )
        .order_by_column("id", "asc")
        .pluck_keyed("query_sole_items.label", "grouping_key")
        .await
        .unwrap();
    assert_eq!(keyed.count(), 2);
    assert_eq!(keyed.get(1), Some(&Value::from("second")));
    assert_eq!(keyed.get(""), Some(&Value::from("third")));
    let same_column = table()
        .pluck_keyed("id AS SelectedId", "id AS SelectedId")
        .await
        .unwrap();
    assert_eq!(same_column.get(3), Some(&Value::Integer(3)));
    assert_eq!(
        table()
            .before_query(|query| Ok(query.after_pluck(|mut values| {
                assert_eq!(values, [Value::from("second"), Value::from("third")]);
                values.reverse();
                Ok(values)
            })))
            .r#where("id", ">", 1)
            .order_by_column("id", "asc")
            .implode("label", "|")
            .await
            .unwrap(),
        "third|second"
    );
    let mapped = table()
        .select(["id", "label"])
        .select_raw("'same' as grouping_key", vec![])
        .order_by_column("id", "asc")
        .after_keyed_pluck(|mut values| {
            assert_eq!(values.count(), 1);
            assert_eq!(values.get("same"), Some(&Value::from("third")));
            values.put("added", Value::Integer(4));
            Ok(values)
        })
        .pluck_keyed("label", "grouping_key")
        .await
        .unwrap();
    assert_eq!(mapped.get("added"), Some(&Value::Integer(4)));
    assert!(
        table()
            .r#where("id", "=", 99)
            .after_pluck(|_| panic!("空查询不应调用取列回调"))
            .pluck_values("label")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(table().select(["label"]).pluck_values("id").await.is_err());
    assert_eq!(
        table()
            .select_raw("id + ? AS adjusted", vec![40.into()])
            .add_select(["label"])
            .r#where("id", "=", 2)
            .value_untyped("label")
            .await
            .unwrap(),
        Value::Integer(42)
    );
    assert_eq!(
        table()
            .r#where("id", "=", 2)
            .value_untyped(Expression::new("id + ?").with_bindings(vec![40.into()]))
            .await
            .unwrap(),
        Value::Integer(42)
    );
    assert_eq!(
        table()
            .r#where("id", "=", 2)
            .after_query(|_| Ok(Vec::new()))
            .value_untyped("label")
            .await
            .unwrap(),
        Value::Null
    );
    let replacement = db
        .select(r#"SELECT 17 AS metadata, 42 AS "AGGREGATE""#, &[])
        .await
        .unwrap();
    assert_eq!(
        table()
            .after_query(move |rows| {
                assert_eq!(rows[0].get("aggregate"), Some(&Value::Integer(3)));
                assert_eq!(replacement[0].column_names()[1], "AGGREGATE");
                Ok(replacement.clone())
            })
            .aggregate("max", "id")
            .await
            .unwrap(),
        Value::Integer(42)
    );
    assert_eq!(
        table()
            .after_query(|_| Ok(Vec::new()))
            .aggregate("max", "id")
            .await
            .unwrap(),
        Value::Null
    );
    assert_eq!(
        table().numeric_aggregate("sum", "id").await.unwrap(),
        Value::Integer(6)
    );
    assert_eq!(
        table()
            .r#where("id", ">", 1)
            .numeric_aggregate("avg", "id")
            .await
            .unwrap(),
        Value::Real(2.5)
    );
    assert_eq!(
        table()
            .r#where("id", ">", 99)
            .numeric_aggregate("avg", "id")
            .await
            .unwrap(),
        Value::Integer(0)
    );
    assert!(table().aggregate("min()", "label").await.is_err());
    assert!(table().numeric_aggregate("min", "label").await.is_err());
    for (literal, expected) in [
        ("' 42 '", Value::Integer(42)),
        ("'2e3'", Value::Integer(2000)),
        ("'-2E-1'", Value::Integer(0)),
        ("'2.5e1'", Value::Real(25.0)),
    ] {
        assert_eq!(
            table()
                .numeric_aggregate("min", Expression::new(literal))
                .await
                .unwrap(),
            expected,
            "{literal}"
        );
    }
    let shifted = || Expression::new("id + ?").with_bindings(vec![10.into()]);
    assert_eq!(
        table()
            .r#where("id", "=", 3)
            .numeric_aggregate("max", shifted())
            .await
            .unwrap(),
        Value::Integer(13)
    );
    let shifted_max = Expression::new("max(id + ?)").with_bindings(vec![10.into()]);
    let default_max = Expression::new("coalesce(max(id), ?)").with_bindings(vec![100.into()]);
    assert_eq!(
        table()
            .r#where("id", ">", 99)
            .numeric_aggregate_columns("coalesce", [shifted_max, default_max])
            .await
            .unwrap(),
        Value::Integer(100)
    );
    let mut paged = table().order_by_column("id", "asc").limit(1).offset(2);
    assert_eq!(paged.get_count_for_pagination("*").await.unwrap(), 3);
    assert_eq!(
        paged
            .get_count_for_pagination("label AS name")
            .await
            .unwrap(),
        2
    );
    assert_eq!(paged.pluck_values("id").await.unwrap(), [Value::from(3)]);
    let exclude = || Expression::new("nullif(id, ?)").with_bindings(vec![2.into()]);
    let mut filtered = table().r#where("id", ">", 1);
    assert_eq!(
        filtered.get_count_for_pagination(exclude()).await.unwrap(),
        1
    );
    let mut grouped = table().select(["label"]).group_by(["label"]).limit(1);
    assert_eq!(grouped.get_count_for_pagination("*").await.unwrap(), 3);
    let callback_grouped = table()
        .select([col("id").min().alias("first_id")])
        .order_by_column("first_id", "asc")
        .before_query(|query| Ok(query.group_by(["label"])));
    let last = callback_grouped.paginate::<i64>(1).page(3).await.unwrap();
    assert_eq!(last.total(), 3);
    assert_eq!(last.items(), &[3]);
    let grouped = table()
        .select(["id"])
        .r#where("id", ">", 0)
        .group_by(["id"]);
    let nested = grouped
        .for_nested_where()
        .r#where("id", "=", 99)
        .having_raw("count(*) >= ?", vec![99.into()])
        .set_bindings(vec![1.into()], Some("having"))
        .unwrap()
        .having_column("id", "=", 2);
    let mut grouped = grouped
        .having_column("id", "=", 1)
        .add_nested_having_query(nested, true)
        .add_nested_having_query(table().r#where("id", "=", 99), false)
        .having_nested(|query| query.having_column("id", "<", 3))
        .or_having_nested(|query| query.having_column("id", "=", 99))
        .order_by_column("id", "asc");
    assert_eq!(grouped.get_count_for_pagination("*").await.unwrap(), 2);
    assert_eq!(
        grouped.pluck_values("id").await.unwrap(),
        [1.into(), 2.into()]
    );
    let grouped_with_having = || {
        table()
            .select_raw(
                "CASE WHEN id > ? THEN 1 ELSE 0 END AS bucket",
                vec![1.into()],
            )
            .group_by(["bucket"])
            .having_raw("count(*) >= ?", vec![1.into()])
    };
    assert_eq!(grouped_with_having().count_column("*").await.unwrap(), 2);
    let skip_bucket = Expression::new("nullif(bucket, ?)").with_bindings(vec![0.into()]);
    assert_eq!(
        grouped_with_having()
            .numeric_aggregate("count", skip_bucket)
            .await
            .unwrap(),
        Value::Integer(1)
    );
    let mut union_branch = table().select(["id"]).r#where("id", "=", 3);
    let union_count = table()
        .select(["id"])
        .order_by_raw("unused_sort_column + ?", vec![99.into()])
        .union_all(&mut union_branch)
        .unwrap()
        .order_by_column("id", "desc")
        .limit(1)
        .max_untyped("id")
        .await
        .unwrap();
    assert_eq!(union_count, Value::Integer(3));
    let mut joined_groups = db
        .table("query_sole_items as items")
        .join_columns("query_sole_items as matches", "items.id", "=", "matches.id")
        .group_by(["items.id"]);
    assert_eq!(
        joined_groups.get_count_for_pagination("*").await.unwrap(),
        3
    );
    assert_eq!(
        joined_groups
            .get_count_for_pagination("label")
            .await
            .unwrap(),
        2
    );
    assert!(joined_groups.get_columns().is_empty());
    let mut joined_distinct = db
        .table("query_sole_items as items")
        .join_columns(
            "query_sole_items as matches",
            "items.id",
            "<>",
            "matches.id",
        )
        .select(["items.id", "items.label", "matches.id as match_id"])
        .distinct();
    let mut distinct_page = table()
        .select_raw("CASE WHEN id > 1 THEN 1 ELSE 0 END AS bucket", vec![])
        .distinct();
    assert_eq!(
        distinct_page.get_count_for_pagination("*").await.unwrap(),
        3
    );
    assert_eq!(distinct_page.get_rows().await.unwrap().len(), 2);
    let distinct_columns = || {
        table()
            .select(["id", "label"])
            .distinct_columns(["label"])
            .order_by_column("label", "asc")
    };
    let mut distinct_labels = distinct_columns();
    assert_eq!(
        distinct_labels.get_count_for_pagination("*").await.unwrap(),
        2
    );
    assert_eq!(distinct_columns().count_column("*").await.unwrap(), 2);
    assert_eq!(
        distinct_columns()
            .clone_without(&[openrust::database::query::QueryProperty::Distinct])
            .unwrap()
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    let distinct_bucket = || {
        table()
            .select(["id"])
            .distinct_columns([
                Expression::new("CASE WHEN id > ? THEN 1 ELSE 0 END").with_bindings(vec![1.into()])
            ])
    };
    assert_eq!(distinct_bucket().count_column("*").await.unwrap(), 2);
    let rows = distinct_bucket().get_rows().await.unwrap();
    assert_eq!(rows.len(), if driver == "pgsql" { 2 } else { 3 });
    let mut distinct_groups = table()
        .select_raw("id, CASE WHEN id > 1 THEN 1 ELSE 0 END AS bucket", vec![])
        .group_by(["id"])
        .distinct();
    assert_eq!(
        distinct_groups
            .get_count_for_pagination("bucket")
            .await
            .unwrap(),
        3
    );
    let bucket = || table().select_raw("CASE WHEN id > 1 THEN 1 ELSE 0 END AS bucket", vec![]);
    let mut distinct_union = bucket()
        .distinct()
        .union_all(&mut bucket().r#where("id", "=", 3))
        .unwrap();
    assert_eq!(
        distinct_union
            .get_count_for_pagination("bucket")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        distinct_union.get_count_for_pagination("*").await.unwrap(),
        3
    );
    assert_eq!(
        joined_distinct
            .get_count_for_pagination("items.label")
            .await
            .unwrap(),
        2
    );
    if driver == "mysql" {
        assert_eq!(
            joined_distinct
                .get_count_for_pagination_columns(["items.id", "items.label"])
                .await
                .unwrap(),
            2
        );
    }
    let mut union = table()
        .select(["id"])
        .order_by_column("id", "asc")
        .limit(1)
        .offset(1)
        .union_all(&mut table().select(["id"]).r#where("id", "=", 3))
        .unwrap()
        .order_by_column("id", "asc")
        .limit(1)
        .offset(1);
    assert_eq!(union.get_count_for_pagination("*").await.unwrap(), 2);
    assert_eq!(
        union
            .get_count_for_pagination_columns([exclude()])
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        union.get_rows().await.unwrap()[0].get("id"),
        Some(&Value::from(3))
    );
    let reset = table()
        .select(["label"])
        .r#where("id", "=", 99)
        .limit(1)
        .new_query()
        .from("query_sole_items");
    assert!(reset.get_columns().is_empty());
    assert_eq!(reset.get_limit(), None);
    assert_eq!(reset.count_column("*").await.unwrap(), 3);
    assert_eq!(
        table()
            .order_by_column("id", "asc")
            .implode("label", "|")
            .await
            .unwrap(),
        "|second|third"
    );
    assert_eq!(
        table()
            .order_by_column("id", "desc")
            .implode("id", "")
            .await
            .unwrap(),
        "321"
    );
    assert_eq!(
        table()
            .r#where("id", "=", 99)
            .implode("label", "|")
            .await
            .unwrap(),
        ""
    );
    let found = table()
        .select(["label"])
        .find_or(2, || async { panic!("查询命中时不执行回调") })
        .await
        .unwrap();
    match found {
        FindOr::<()>::Found(row) => assert_eq!(row.get("label"), Some(&Value::from("second"))),
        FindOr::Callback(()) => panic!("查询命中却返回回调结果"),
    }
    assert_eq!(
        table()
            .find_or(99, || async { Ok("fallback") })
            .await
            .unwrap(),
        FindOr::Callback("fallback")
    );
    assert!(matches!(
        table()
            .find_or(99, || async { Err::<(), _>(DatabaseError::RecordNotFound) })
            .await,
        Err(DatabaseError::RecordNotFound)
    ));
    let failed: Result<FindOr<()>, _> = db
        .table("query_missing_items")
        .find_or(2, || async { panic!("查询失败时不执行回调") })
        .await;
    assert!(failed.is_err());
    assert!(matches!(
        table().r#where("id", "=", 99).sole_row().await,
        Err(DatabaseError::RecordNotFound)
    ));
    assert!(matches!(
        table().sole_value("label").await,
        Err(DatabaseError::MultipleRecordsFound { count: 2 })
    ));
    assert_eq!(
        table()
            .r#where("id", "=", 1)
            .sole_value("label")
            .await
            .unwrap(),
        Value::Null
    );
    assert_eq!(
        table()
            .r#where("id", "=", 2)
            .select(["label", "id"])
            .sole_value("id")
            .await
            .unwrap(),
        Value::from("second")
    );
    assert_eq!(
        table()
            .r#where("id", "=", 3)
            .sole_row()
            .await
            .unwrap()
            .get("id"),
        Some(&Value::from(3))
    );
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .update(
            "UPDATE query_sole_items SET label = 'uncommitted' WHERE id = 1",
            &[],
        )
        .await
        .unwrap();
    let reset = transaction
        .table("query_sole_items")
        .new_query()
        .from("query_sole_items");
    assert_eq!(
        reset
            .r#where("id", "=", 1)
            .value_untyped("label")
            .await
            .unwrap(),
        Value::from("uncommitted")
    );
    let mut bound = transaction.table("query_sole_items").r#where("id", "=", 2);
    assert!(bound.clone_without_bindings(&["unknown"]).is_err());
    let clone = bound.clone_without_bindings(&["where"]).unwrap();
    assert!(clone.get_bindings().unwrap().is_empty());
    assert_eq!(
        clone
            .set_bindings(vec![1.into()], None)
            .unwrap()
            .value_untyped("label")
            .await
            .unwrap(),
        Value::from("uncommitted")
    );
    assert_eq!(bound.get_bindings().unwrap(), [2.into()]);
    let mut clause_removed = bound
        .clone_without(&[QueryProperty::Wheres, QueryProperty::Limit])
        .unwrap();
    assert!(!clause_removed.to_sql().unwrap().text().contains(" where "));
    assert_eq!(clause_removed.get_bindings().unwrap(), [2.into()]);
    assert_eq!(
        clause_removed
            .clone_without_bindings(&["where"])
            .unwrap()
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    drop(clause_removed);
    assert_eq!(
        bound.value_untyped("label").await.unwrap(),
        Value::from("second")
    );
    transaction.roll_back(None).await.unwrap();
}

#[tokio::test]
async fn exact_text_compiles_with_bound_values_for_each_database_family() {
    let text = "A'_%@example.test ";
    for (driver, expression, binds) in [
        ("sqlite", "collate binary = ?", 1),
        ("mysql", "using utf8mb4) as binary) = cast", 1),
        ("mariadb", "using utf8mb4) as binary) = cast", 1),
        ("pgsql", "collate \"C\" = $2", 1),
        ("sqlsrv", "collate Latin1_General_100_BIN2", 2),
    ] {
        let database = if driver == "sqlite" {
            ":memory:"
        } else {
            "fixture"
        };
        let query = connection(json!({"driver":driver,"database":database}))
            .table("users")
            .r#where("id", "=", 7)
            .where_exact_text("email", text);
        let sql = query.to_sql().unwrap().text().to_owned();
        assert!(sql.contains(expression), "{driver}: {sql}");
        assert!(!sql.contains(text));
        let expected = std::iter::once(Value::Integer(7))
            .chain(std::iter::repeat_n(Value::from(text), binds))
            .collect::<Vec<_>>();
        assert_eq!(query.get_bindings().unwrap(), expected);
    }
}

#[tokio::test]
async fn postgres_transaction_pool_binds_without_named_statements() {
    let Ok(pooled) = std::env::var("TEST_PGBOUNCER_URL") else {
        assert!(std::env::var_os("REQUIRE_PGBOUNCER").is_none());
        return;
    };
    let direct = std::env::var("TEST_POSTGRES_DIRECT_URL").unwrap();
    let manager = DatabaseManager::new(
        Arc::new(Repository::new(BTreeMap::from([(
            "database".into(),
            json!({"default":"test","connections":{"test":{"url":pooled,"direct":{"url":direct}}}}),
        )]))),
        ".",
    );
    let pool = manager.connection(None).unwrap();
    let direct = manager.connection(Some("test::direct")).unwrap();
    assert_ne!(
        pool.scalar("select current_database()::text", &[])
            .await
            .unwrap(),
        direct
            .scalar("select current_database()::text", &[])
            .await
            .unwrap()
    );
    pool.statement(
        "create table pooled_bindings (id integer primary key, label text)",
        &[],
    )
    .await
    .unwrap();
    pool.statement("create type pooled_status as enum ('ready')", &[])
        .await
        .unwrap();
    assert_eq!(
        pool.scalar("select ?::pooled_status", &["ready".into()])
            .await
            .unwrap(),
        "ready".into()
    );
    let label = "single ' quote, backslash \\, 中文, $1";
    assert_eq!(
        pool.affecting_statement(
            "insert into pooled_bindings values (?, ?)",
            &[1.into(), label.into()]
        )
        .await
        .unwrap(),
        1
    );
    let values = [
        Value::Bytes(vec![0, 39, 255]),
        Value::Json(json!({"quoted":label})),
        Value::Null,
        Value::Bool(true),
        Value::Real(-1.25),
    ];
    let row = pool
        .select_one(
            "select ?::bytea, ?::jsonb, ?::text, ?::boolean, ?::float8",
            &values,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.columns()
            .unwrap()
            .iter()
            .map(|(_, value)| value)
            .collect::<Vec<_>>(),
        values.iter().collect::<Vec<_>>()
    );
    let bindings = [("probe", Value::from(label))];
    assert_eq!(
        pool.scalar(
            "select :probe::text /* outer /* :ignored */ ? */",
            openrust::database::Bindings::Named(&bindings),
        )
        .await
        .unwrap(),
        label.into()
    );
    assert_eq!(
        pool.scalar("select (array[$1::int, $1::int])[2]", &[7.into()])
            .await
            .unwrap(),
        7.into()
    );
    let rows = pool
        .cursor(
            "select label from pooled_bindings where id = ?",
            &[1.into()],
        )
        .try_collect::<Vec<_>>()
        .await
        .unwrap();
    assert_eq!(rows[0].get("label"), Some(&label.into()));
    for number in 2..10 {
        pool.transaction_boxed(
            |tx| {
                Box::pin(async move {
                    tx.statement(
                        "insert into pooled_bindings values (?, ?)",
                        &[number.into(), "in a transaction".into()],
                    )
                    .await?;
                    assert_eq!(
                        tx.scalar(
                            "select count(*) from pooled_bindings where id = ?",
                            &[number.into()]
                        )
                        .await?,
                        1.into()
                    );
                    Ok(())
                })
            },
            1,
        )
        .await
        .unwrap();
    }
    let failed = pool
        .transaction_boxed(
            |tx| {
                Box::pin(async move {
                    tx.statement(
                        "insert into pooled_bindings values (?, ?)",
                        &[10.into(), "rollback".into()],
                    )
                    .await?;
                    tx.statement(
                        "insert into pooled_bindings values (?, ?)",
                        &[1.into(), "duplicate".into()],
                    )
                    .await?;
                    Ok(())
                })
            },
            1,
        )
        .await;
    assert!(failed.is_err());
    assert_eq!(
        pool.table("pooled_bindings")
            .count_column("*")
            .await
            .unwrap(),
        9
    );
    assert!(matches!(
        pool.scalar("select $2::int", &[1.into()]).await,
        Err(DatabaseError::InvalidBindings { .. })
    ));
}

#[tokio::test]
async fn compiles_dialect_identifiers_and_bindings_in_clause_order() {
    for (driver, delimiter) in [("sqlite", '"'), ("mysql", '`')] {
        let db = connection(json!({"driver": driver, "database": ":memory:", "prefix":"app_"}));
        let builder = db
            .table("items AS i")
            .order_by_raw("case when score = ? then 0 else 1 end", vec![80.into()])
            .having_raw("count(*) > ?", vec![70.into()])
            .group_by_raw("case when score > ? then score else 0 end", vec![60.into()])
            .r#where("i.score", ">=", 20)
            .where_nested(|query| {
                query
                    .r#where("i.note", "=", Value::Null)
                    .or_where_in("i.id", vec![30.into(), 40.into()])
                    .or_where_raw("score = ?", vec![50.into()])
            })
            .select(["i.id AS record"])
            .select_raw("? as provided", vec![10.into()])
            .for_page(3, 2);

        let q = |name: &str| format!("{delimiter}{name}{delimiter}");
        let (id, i, record, items, score, note) = (
            q("id"),
            q("app_i"),
            q("record"),
            q("app_items"),
            q("score"),
            q("note"),
        );
        assert_eq!(
            builder.to_sql().unwrap().text(),
            format!(
                "select {i}.{id} as {record}, ? as provided from {items} as {i} where \
                 {i}.{score} >= ? and ({i}.{note} is null or {i}.{id} in (?, ?) or score = ?) \
                 group by case when score > ? then score else 0 end having count(*) > ? \
                 order by case when score = ? then 0 else 1 end limit 2 offset 4"
            ),
        );
        assert_eq!(
            builder.get_bindings().unwrap(),
            [10, 20, 30, 40, 50, 60, 70, 80].map(Value::from),
        );
        assert_eq!(
            db.table("items").for_page(0, 0).to_sql().unwrap().text(),
            format!("select * from {items} limit 0 offset 0"),
        );
        let unlimited = if driver == "sqlite" {
            "-1"
        } else {
            "18446744073709551615"
        };
        assert_eq!(
            db.table("items").offset(5).to_sql().unwrap().text(),
            format!("select * from {items} limit {unlimited} offset 5"),
        );
        let quoted = db
            .table(format!("a{delimiter}b"))
            .to_sql()
            .unwrap()
            .text()
            .to_owned();
        assert_eq!(
            quoted,
            format!("select * from {delimiter}app_a{delimiter}{delimiter}b{delimiter}")
        );
    }
}

#[tokio::test]
async fn rejects_invalid_operators_and_directions_before_executing_sql() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        db.table("items").r#where("id", "= ? OR 1=1", 1).to_sql(),
        Err(DatabaseError::InvalidQuery("comparison operator"))
    ));
    assert!(matches!(
        db.table("items")
            .r#where("id", ">", Value::Null)
            .get_rows()
            .await,
        Err(DatabaseError::InvalidQuery("operator for null value"))
    ));
    assert!(matches!(
        db.table("items")
            .order_by_column("id", "asc; drop table items")
            .to_sql(),
        Err(DatabaseError::InvalidQuery("order direction"))
    ));
    assert!(matches!(
        db.table("catalog..items").to_sql(),
        Err(DatabaseError::InvalidQuery("identifier"))
    ));
}

async fn verify_queries(db: Connection) {
    const CREATE: &str = "CREATE TABLE app_query_items (id BIGINT PRIMARY KEY, category VARCHAR(20), score BIGINT, note VARCHAR(80))";
    db.statement("DROP TABLE IF EXISTS app_query_items", &[])
        .await
        .unwrap();
    db.statement(CREATE, &[]).await.unwrap();
    db.unprepared("INSERT INTO app_query_items VALUES (1, 'west', 5, NULL), (2, 'west', 10, 'x'), (3, 'east', 20, NULL), (4, 'east', 30, 'ok')").await.unwrap();

    db.statement(
        "ALTER TABLE app_query_items ADD COLUMN created_at DATETIME",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "UPDATE app_query_items SET created_at = ? WHERE id = 3",
        &["2026-03-09 12:34:56".into()],
    )
    .await
    .unwrap();

    let table = || db.table("query_items");
    let ids = table()
        .r#where("score", ">", 5)
        .where_nested(|query| query.where_null("note").or_where("category", "=", "west"))
        .order_by_desc("id")
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(ids, [3.into(), 2.into()]);
    let null_safe = table().r#where("note", "<=>", Value::Null);
    let note = if db.get_driver_name() == "mysql" {
        "`note`"
    } else {
        "\"note\""
    };
    assert!(
        null_safe
            .to_sql()
            .unwrap()
            .text()
            .ends_with(&format!("{note} is null"))
    );
    assert!(null_safe.get_bindings().unwrap().is_empty());
    assert_eq!(
        table()
            .r#where("note", "!=", Value::Null)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .r#where("note", "<=>", Value::Null)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .where_in("id", Vec::new())
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        table()
            .where_not_in("id", Vec::new())
            .count_column("*")
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        table()
            .where_nested(|query| query)
            .count_column("*")
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        table()
            .where_not(|query| query.where_between("score", [5.into(), 20.into()]))
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_column("id", "<", "score")
            .count_column("*")
            .await
            .unwrap(),
        4
    );
    assert_eq!(
        table()
            .where_between("score", [5.into(), 20.into()])
            .max_untyped("score")
            .await
            .unwrap(),
        20.into()
    );
    assert_eq!(
        table().distinct().count_column("category").await.unwrap(),
        2
    );
    assert_eq!(
        table()
            .r#where("id", "=", 50)
            .sum_untyped("score")
            .await
            .unwrap(),
        0.into()
    );
    assert!(table().r#where("id", "=", 1).exists().await.unwrap());
    assert!(
        table()
            .where_in("id", vec![50.into()])
            .doesnt_exist()
            .await
            .unwrap()
    );
    assert_eq!(table().find_row(50).await.unwrap(), None);
    assert_eq!(
        table().find_row(3).await.unwrap().unwrap().get("score"),
        Some(&20.into())
    );
    assert_eq!(
        table()
            .r#where("note", "=", "x' OR 1=1 --")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert!(matches!(
        table().where_raw("score > ?", Vec::new()).get_rows().await,
        Err(DatabaseError::InvalidBindings {
            expected: 1,
            actual: 0
        })
    ));

    assert_eq!(
        table()
            .where_any(&["category", "note"], "=", "west")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .where_all(&["category", "note"], "!=", Value::Null)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .where_none(&["category", "note"], "=", "west")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_like("category", "W%", false)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .where_like("category", "W%", true)
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        table()
            .where_not_like("category", "_ast", true)
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        table()
            .select([Db::raw("? as input").with_bindings(vec![19.into()])])
            .first_row()
            .await
            .unwrap()
            .unwrap()
            .get("input"),
        Some(&19.into())
    );

    let date = jiff::civil::Date::new(2026, 3, 9).unwrap();
    let time = jiff::civil::Time::new(12, 34, 56, 0).unwrap();
    assert_eq!(
        table()
            .where_date("created_at", "=", date)
            .where_time("created_at", "=", time)
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_year("created_at", "=", 2026)
            .where_month("created_at", "=", 3)
            .where_day("created_at", "=", 9)
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_between_columns("id", ["id", "score"])
            .count_column("*")
            .await
            .unwrap(),
        4
    );

    let group = table()
        .select(["category"])
        .select_raw("sum(score) as total", Vec::new())
        .group_by(["category"])
        .having_raw("sum(score) > ?", vec![20.into()])
        .order_by_column("category", "asc")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(group.len(), 1);
    assert_eq!(group[0].get("category"), Some(&"east".into()));
    let total = group[0].get("total").unwrap();
    assert!(total == &50.into() || total == &"50".into(), "{total:?}");

    assert_eq!(
        table()
            .order_by_column("id", "asc")
            .for_page(2, 2)
            .pluck_values("id")
            .await
            .unwrap(),
        [3.into(), 4.into()]
    );
    assert_eq!(
        table()
            .order_by_column("id", "asc")
            .offset(3)
            .limit(10)
            .pluck_values("id")
            .await
            .unwrap(),
        [4.into()]
    );
    assert!(table().limit(0).get_rows().await.unwrap().is_empty());
    assert!(
        table()
            .order_by_column("id", "asc")
            .for_page(3, 2)
            .get_rows()
            .await
            .unwrap()
            .is_empty()
    );

    assert_eq!(
        table()
            .order_by("id")
            .offset(3)
            .pluck_values("id")
            .await
            .unwrap(),
        [4.into()]
    );
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .update(
            "UPDATE app_query_items SET score = 99 WHERE id = ?",
            &[1.into()],
        )
        .await
        .unwrap();
    assert_eq!(
        transaction
            .table("query_items")
            .r#where("id", "=", 1)
            .value_untyped("score")
            .await
            .unwrap(),
        99.into()
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        table()
            .r#where("id", "=", 1)
            .value_untyped("score")
            .await
            .unwrap(),
        5.into()
    );
}

#[tokio::test]
async fn query_builder_runs_on_real_sqlite() {
    verify_queries(connection(
        json!({"driver":"sqlite","database":":memory:","prefix":"app_"}),
    ))
    .await;
}

#[tokio::test]
async fn query_builder_runs_on_mysql_8_4() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(
            std::env::var_os("REQUIRE_MYSQL").is_none(),
            "MySQL acceptance requires an isolated database"
        );
        return;
    };
    verify_queries(connection(json!({"url":url,"prefix":"app_"}))).await;
}

#[tokio::test]
async fn value_ranges_and_explicit_ordering_run_on_mysql_8_4() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let db = connection(json!({"url":url,"prefix":"app_"}));
    db.unprepared("DROP TABLE IF EXISTS app_order_ranges")
        .await
        .unwrap();
    db.unprepared(
        "CREATE TABLE app_order_ranges (id BIGINT PRIMARY KEY, status VARCHAR(20), lower_bound INT, upper_bound INT)",
    ).await.unwrap();
    db.unprepared(
        "INSERT INTO app_order_ranges VALUES
         (1, 'pending', 1, 10), (2, 'active', 5, 5), (3, 'active', 0, 9),
         (4, 'other', 3, 7), (5, NULL, 0, 10), (6, 'active', 6, 10), (7, 'inactive', 6, 6)",
    )
    .await
    .unwrap();
    let table = || db.table("order_ranges");
    let visible = table()
        .where_value_between(5, ["lower_bound", "upper_bound"])
        .in_order_of("status", ["active", "pending"])
        .order_by_column("id", "asc");
    assert_eq!(
        visible.to_sql().unwrap().text(),
        "select * from `app_order_ranges` where ? between `lower_bound` and `upper_bound` order by case when `status` = ? then 0 when `status` = ? then 1 else 2 end asc, `id` asc"
    );
    assert_eq!(
        visible.get_bindings().unwrap(),
        [5.into(), "active".into(), "pending".into()]
    );
    assert_eq!(
        visible.pluck_values("id").await.unwrap(),
        [2.into(), 3.into(), 1.into(), 4.into(), 5.into()]
    );
    assert_eq!(
        table()
            .where_value_not_between(5, ["lower_bound", "upper_bound"])
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        [6.into(), 7.into()]
    );
    assert_eq!(
        table()
            .r#where("id", "=", 1)
            .or_where_value_not_between(5, ["lower_bound", "upper_bound"])
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        [1.into(), 6.into(), 7.into()]
    );
    assert_eq!(
        table()
            .r#where("id", "=", 6)
            .or_where_value_between(5, ["lower_bound", "upper_bound"])
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        [1.into(), 2.into(), 3.into(), 4.into(), 5.into(), 6.into()]
    );

    let expressed = table()
        .where_value_between(
            Expression::new("(? + 1)").with_bindings(vec![4.into()]),
            [
                Column::from("lower_bound"),
                Column::from(Expression::new("upper_bound + ?").with_bindings(vec![0.into()])),
            ],
        )
        .in_order_of(
            Expression::new("coalesce(status, ?)").with_bindings(vec!["active".into()]),
            ["active", "pending"],
        )
        .order_by_column("id", "asc");
    assert_eq!(
        expressed.get_bindings().unwrap(),
        [
            4.into(),
            0.into(),
            "active".into(),
            "active".into(),
            "active".into(),
            "pending".into()
        ]
    );
    assert_eq!(
        expressed.pluck_values("id").await.unwrap(),
        [2.into(), 3.into(), 5.into(), 1.into(), 4.into()]
    );
    assert_eq!(
        table()
            .in_order_of("status", Vec::<&str>::new())
            .to_sql()
            .unwrap()
            .text(),
        "select * from `app_order_ranges`"
    );
    let union = table()
        .select(["id", "status"])
        .r#where("id", "=", 1)
        .union_all(&mut table().select(["id", "status"]).r#where("id", "=", 2))
        .unwrap()
        .in_order_of("status", ["active"]);
    assert_eq!(
        union.get_bindings().unwrap(),
        [1.into(), 2.into(), "active".into()]
    );
    let rows = union.get_rows().await.unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.get("id").unwrap())
            .collect::<Vec<_>>(),
        [&2.into(), &1.into()]
    );
    assert!(table().in_order_of("status.", ["active"]).to_sql().is_err());
}

#[tokio::test]
async fn group_limits_rank_each_partition_on_mysql_8_4() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let db = connection(json!({"url":url,"prefix":"app_"}));
    db.unprepared("DROP TABLE IF EXISTS app_group_items")
        .await
        .unwrap();
    db.unprepared("CREATE TABLE app_group_items (id BIGINT PRIMARY KEY, category VARCHAR(20), score INT, active BOOL)").await.unwrap();
    db.unprepared(
        "INSERT INTO app_group_items VALUES
         (1, 'a', 100, 1), (2, 'a', 90, 1), (3, 'a', 80, 1),
         (4, 'b', 60, 1), (5, 'b', 40, 1), (6, 'b', 30, 1),
         (7, 'a', 200, 0)",
    )
    .await
    .unwrap();

    let ranked = || {
        db.table("group_items")
            .select(["id", "category", "score"])
            .r#where("active", "=", true)
            .order_by_raw("case when score >= ? then 0 else 1 end", vec![70.into()])
            .order_by_desc("score")
            .group_limit(1, "category")
            .offset(1)
    };
    assert_eq!(
        ranked().to_sql().unwrap().text(),
        "select * from (select `id`, `category`, `score`, row_number() over (partition by `category` order by case when score >= ? then 0 else 1 end, `score` desc) as `orm_row` from `app_group_items` where `active` = ?) as `orm_table` where `orm_row` <= ? and `orm_row` > ? order by `orm_row`"
    );
    assert_eq!(
        ranked().get_bindings().unwrap(),
        [70.into(), true.into(), 2.into(), 1.into()]
    );
    for rows in [
        ranked().get_rows().await.unwrap(),
        ranked()
            .cursor_rows()
            .try_collect::<Vec<_>>()
            .await
            .unwrap(),
    ] {
        assert!(rows.iter().all(|row| row.get("orm_row").is_none()));
        let ids = rows
            .iter()
            .map(|row| row.get("id").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&&2.into()) && ids.contains(&&5.into()));
    }
    assert_eq!(ranked().count_column("*").await.unwrap(), 2);
    assert!(
        !db.table("group_items")
            .group_limit(0, "category")
            .exists()
            .await
            .unwrap()
    );
    let ids = db
        .table("group_items")
        .from_sub(&mut ranked(), "ranked_items")
        .unwrap()
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
        .unwrap();
    assert_eq!(ids, [2.into(), 5.into()]);

    let mut union = db
        .table("group_items")
        .select(["id", "category", "score"])
        .where_in("id", vec![1.into(), 2.into()])
        .union_all(
            &mut db
                .table("group_items")
                .select(["id", "category", "score"])
                .where_in("id", vec![4.into(), 5.into()]),
        )
        .unwrap();
    assert!(
        db.table("group_items")
            .union_all(&mut db.table("group_items"))
            .unwrap()
            .group_limit(1, "category")
            .to_sql()
            .is_err()
    );
    let mut combined = db
        .table("group_items")
        .from_sub(&mut union, "candidates")
        .unwrap()
        .order_by_desc("score")
        .group_limit(1, "category")
        .pluck_values("id")
        .await
        .unwrap();
    combined.sort_by_key(|value| match value {
        Value::Integer(id) => *id,
        _ => unreachable!("expected numeric id"),
    });
    assert_eq!(combined, [1.into(), 4.into()]);

    let grouped = db.table("group_items").group_limit(1, "category");
    assert!(grouped.delete().await.is_err());
    assert_eq!(db.table("group_items").count_column("*").await.unwrap(), 7);
}

async fn verify_json_predicates(db: Connection, mysql: bool) {
    db.statement("DROP TABLE IF EXISTS app_json_predicates", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE app_json_predicates (id INTEGER PRIMARY KEY, document JSON, seen INTEGER NOT NULL DEFAULT 0)",
        &[],
    )
    .await
    .unwrap();
    for (id, document) in [
        (
            1,
            Value::Json(json!({
                "settings": {"tags": ["en", "de"], "marker": null},
                "groups": [[{"name": "root"}]],
                "dotted.key": {"O'Reilly": ["quoted"]}
            })),
        ),
        (2, Value::Json(json!({"settings": {"tags": ["en"]}}))),
        (3, Value::Json(json!({"settings": {"tags": []}}))),
        (4, Value::Null),
    ] {
        db.insert(
            "INSERT INTO app_json_predicates (id, document) VALUES (?, ?)",
            &[id.into(), document],
        )
        .await
        .unwrap();
    }

    let table = || db.table("json_predicates as j");
    let tags = "j.document->settings->tags";
    let marker = "j.document->settings->marker";
    let ids = |ids: &[i64]| ids.iter().copied().map(Value::from).collect::<Vec<_>>();

    let query = table().r#where("j.id", ">", 0).where_nested(|group| {
        group
            .where_json_contains(tags, json!("de"))
            .or_where_json_length(tags, "=", 0)
    });
    let expected_path = Value::from(r#"$."settings"."tags""#);
    let mut bindings = ids(&[0]);
    if mysql {
        bindings.extend([Value::Json(json!("de")), expected_path.clone()]);
        assert!(
            query
                .to_sql()
                .unwrap()
                .text()
                .contains("json_contains(`app_j`.`document`, ?, ?)")
        );
    } else {
        bindings.extend([expected_path.clone(), "de".into()]);
        assert!(
            query
                .to_sql()
                .unwrap()
                .text()
                .contains(r#"json_each("app_j"."document", ?)"#)
        );
    }
    bindings.extend([expected_path, 0.into()]);
    assert_eq!(query.get_bindings().unwrap(), bindings);
    assert_eq!(
        query
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        ids(&[1, 3])
    );

    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .or_where_json_contains("j.document->dotted.key->O'Reilly", json!("quoted"))
            .where_json_contains_key("j.document->groups[0][0]->name")
            .pluck_values("id")
            .await
            .unwrap(),
        ids(&[1])
    );
    assert_eq!(
        table()
            .where_json_doesnt_contain_key(marker)
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        ids(&[2, 3, 4])
    );
    assert_eq!(
        table()
            .where_json_doesnt_contain(tags, json!("de"))
            .or_where_json_contains_key(marker)
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        if mysql {
            ids(&[1, 2, 3])
        } else {
            ids(&[1, 2, 3, 4])
        }
    );
    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .or_where_json_doesnt_contain_key(marker)
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        ids(&[1, 2, 3, 4])
    );
    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .or_where_json_doesnt_contain(tags, json!("en"))
            .order_by_column("id", "asc")
            .pluck_values("id")
            .await
            .unwrap(),
        if mysql { ids(&[1, 3]) } else { ids(&[1, 3, 4]) }
    );
    assert!(
        table()
            .where_json_length(tags, ">= 0 or 1 = 1", 0)
            .to_sql()
            .is_err()
    );
    assert!(
        table()
            .where_json_contains_key("j.document->invalid\0key")
            .to_sql()
            .is_err()
    );

    if mysql {
        assert_eq!(
            table()
                .where_json_contains(tags, json!(["en", "de"]))
                .pluck_values("id")
                .await
                .unwrap(),
            ids(&[1])
        );
        assert!(
            table()
                .where_json_contains_key("j.document")
                .to_sql()
                .is_err()
        );
        let overlap = table().r#where("j.id", ">", 0).where_nested(|group| {
            group
                .where_json_overlaps(tags, json!(["de", "fr"]))
                .or_where_json_doesnt_overlap(
                    tags,
                    Expression::new("json_array(?)").with_bindings(vec!["en".into()]),
                )
        });
        assert!(overlap.to_sql().unwrap().text().contains(
            "json_overlaps(json_extract(`app_j`.`document`, ?), ?) or not json_overlaps(json_extract(`app_j`.`document`, ?), json_array(?))"
        ));
        let path = Value::from(r#"$."settings"."tags""#);
        assert_eq!(
            overlap.get_bindings().unwrap(),
            vec![
                0.into(),
                path.clone(),
                Value::Json(json!(["de", "fr"])),
                path,
                "en".into()
            ]
        );
        assert_eq!(
            overlap
                .order_by_column("j.id", "asc")
                .pluck_values("id")
                .await
                .unwrap(),
            ids(&[1, 3])
        );
        assert_eq!(
            table()
                .where_json_overlaps("j.document", json!({"settings":{"tags":["en"]}}))
                .pluck_values("id")
                .await
                .unwrap(),
            ids(&[2])
        );
        assert_eq!(
            table()
                .where_json_overlaps(marker, json!(null))
                .pluck_values("id")
                .await
                .unwrap(),
            ids(&[1])
        );
        assert!(
            table()
                .where_json_doesnt_overlap(marker, json!(null))
                .pluck_values("id")
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            table()
                .r#where("j.id", "=", 3)
                .or_where_json_overlaps(tags, json!("de"))
                .order_by_column("j.id", "asc")
                .pluck_values("id")
                .await
                .unwrap(),
            ids(&[1, 3])
        );
        assert!(
            table()
                .where_json_overlaps("j.document->invalid\0key", json!([]))
                .to_sql()
                .is_err()
        );
    } else {
        assert!(
            table()
                .where_json_contains(tags, json!(["en", "de"]))
                .to_sql()
                .is_err()
        );
        assert!(matches!(
            table()
                .where_json_overlaps(tags, json!(["de"]))
                .get_rows()
                .await,
            Err(DatabaseError::UnsupportedOperation("JSON overlaps"))
        ));
    }

    let mut transaction = db.begin_transaction().await.unwrap();
    assert_eq!(
        transaction
            .table("json_predicates")
            .where_json_length("document->settings->tags", ">", 1)
            .update(BTreeMap::from([("seen".into(), 1.into())]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        transaction
            .table("json_predicates")
            .where_json_contains_key("document->settings->marker")
            .value_untyped("seen")
            .await
            .unwrap(),
        1.into()
    );
    if mysql {
        assert_eq!(
            transaction
                .table("json_predicates")
                .where_json_overlaps("document->settings->tags", json!(["de", "fr"]))
                .update(BTreeMap::from([("seen".into(), 2.into())]))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            transaction
                .table("json_predicates")
                .where_json_overlaps("document->settings->marker", json!(null))
                .value_untyped("seen")
                .await
                .unwrap(),
            2.into()
        );
    }
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .value_untyped("seen")
            .await
            .unwrap(),
        0.into()
    );
}

#[tokio::test]
async fn json_predicates_run_on_sqlite() {
    verify_json_predicates(
        connection(json!({"driver":"sqlite","database":":memory:","prefix":"app_"})),
        false,
    )
    .await;
}

#[tokio::test]
async fn json_predicates_run_on_mysql_8_4() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(
            std::env::var_os("REQUIRE_MYSQL").is_none(),
            "MySQL acceptance requires an isolated database"
        );
        return;
    };
    verify_json_predicates(connection(json!({"url":url,"prefix":"app_"})), true).await;
}

#[tokio::test]
async fn json_predicates_run_on_sql_server() {
    let Ok(url) = std::env::var("TEST_SQL_SERVER_JSON_URL") else {
        assert!(std::env::var_os("REQUIRE_SQL_SERVER_JSON").is_none());
        return;
    };
    let db = connection(json!({"url":url,"prefix":"app_"}));
    db.statement(
        "CREATE TABLE dbo.app_json_probe (id integer PRIMARY KEY, document nvarchar(max), seen integer DEFAULT 0)",
        &[],
    )
    .await
    .unwrap();
    for (id, document) in [
        (
            1,
            Value::Json(json!({
                "settings": {"tags": ["en", "de"], "marker": null},
                "flags": [true, false],
                "nums": [17, 23],
                "groups": [[{"Present":null}]],
                "dotted.key": {"O'Reilly": ["yes"]},
            })),
        ),
        (2, Value::Json(json!({"settings": {"tags": ["en"]}}))),
        (3, Value::Null),
    ] {
        db.insert(
            "INSERT INTO dbo.app_json_probe (id, document) VALUES (?, ?)",
            &[id.into(), document],
        )
        .await
        .unwrap();
    }
    let table = || db.table("dbo.json_probe as j");
    let tags = "j.document->settings->tags";
    let marker = "j.document->settings->marker";
    let query = table()
        .where_nested(|group| {
            group
                .where_json_contains(tags, json!("de"))
                .or_where_json_length(tags, "=", 0)
        })
        .r#where("j.id", ">", 0);
    let path = Value::from(r#"$."settings"."tags""#);
    assert_eq!(
        query.get_bindings().unwrap(),
        ["de".into(), path.clone(), path, 0.into(), 0.into()]
    );
    assert_eq!(
        query
            .order_by_column("j.id", "asc")
            .pluck_values("j.id")
            .await
            .unwrap(),
        [1.into(), 3.into()]
    );
    assert_eq!(
        table()
            .where_json_doesnt_contain(tags, json!("de"))
            .order_by_column("j.id", "asc")
            .pluck_values("j.id")
            .await
            .unwrap(),
        [2.into(), 3.into()],
    );
    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .value_untyped("j.id")
            .await
            .unwrap(),
        1.into(),
    );
    assert_eq!(
        table()
            .where_json_doesnt_contain_key(marker)
            .order_by_column("j.id", "asc")
            .pluck_values("j.id")
            .await
            .unwrap(),
        [2.into(), 3.into()],
    );
    assert_eq!(
        table()
            .where_json_contains_key("j.document->settings->Marker")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        table()
            .where_json_contains_key("j.document->groups[0][00]")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_json_contains_key("j.document->groups[0][1]")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        table()
            .where_json_contains_key("j.document->dotted.key->O'Reilly")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        table()
            .where_json_contains("j.document->flags", json!(true))
            .value_untyped("j.id")
            .await
            .unwrap(),
        1.into()
    );
    assert_eq!(
        table()
            .where_json_contains("j.document->nums", json!(23))
            .value_untyped("j.id")
            .await
            .unwrap(),
        1.into()
    );
    assert_eq!(
        table()
            .where_json_length("j.document->settings", "=", 2)
            .value_untyped("j.id")
            .await
            .unwrap(),
        1.into()
    );
    assert!(matches!(
        table().where_json_contains(tags, json!(["de"])).to_sql(),
        Err(DatabaseError::InvalidQuery(
            "SQL Server JSON containment requires a scalar"
        ))
    ));
    assert!(matches!(
        table().where_json_overlaps(tags, json!("de")).to_sql(),
        Err(DatabaseError::UnsupportedOperation("JSON overlaps"))
    ));

    let mut transaction = db.begin_transaction().await.unwrap();
    let changed = transaction
        .table("dbo.json_probe")
        .where_json_contains("document->settings->tags", json!("de"))
        .where_json_contains_key("document->settings->marker")
        .update(BTreeMap::from([("seen".into(), 1.into())]))
        .await
        .unwrap();
    assert_eq!(changed, 1);
    assert_eq!(
        transaction
            .table("dbo.json_probe")
            .where_json_contains_key("document->settings->marker")
            .value_untyped("seen")
            .await
            .unwrap(),
        1.into()
    );
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        table()
            .where_json_contains_key(marker)
            .value_untyped("j.seen")
            .await
            .unwrap(),
        0.into()
    );
    db.statement("DROP TABLE dbo.app_json_probe", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn json_predicates_run_on_postgres_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_JSON_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_JSON").is_none());
        return;
    };
    for (capacity, storage) in [(100, "jsonb"), (100, "json"), (0, "jsonb"), (0, "json")] {
        let db = connection(json!({"url":url,"prefix":"app_","statement_cache_capacity":capacity}));
        db.statement(
            &format!("CREATE TABLE app_json_paths (id integer PRIMARY KEY, document {storage}, seen integer DEFAULT 0)"),
            &[],
        )
        .await
        .unwrap();
        for (id, document) in [
            (
                1,
                Value::Json(json!({
                    "settings": {"tags": ["en", "de"], "marker": null},
                    "groups": [[{"x": null}]],
                    "nested'\\?": {"dotted.key?'": null},
                })),
            ),
            (
                2,
                Value::Json(json!({"settings": {"tags": []}, "groups": {"0": [null]}})),
            ),
            (3, Value::Null),
        ] {
            db.insert(
                "INSERT INTO app_json_paths (id, document) VALUES (?, ?)",
                &[id.into(), document],
            )
            .await
            .unwrap();
        }
        let table = || db.table("json_paths as j");
        let tags = "j.document->settings->tags";
        let marker = "j.document->settings->marker";
        let query = table()
            .where_nested(|group| {
                group
                    .where_json_contains(tags, json!(["en", "de"]))
                    .or_where_json_length(tags, "=", 0)
            })
            .r#where("j.id", ">", 0);
        assert_eq!(
            query.get_bindings().unwrap(),
            [Value::Json(json!(["en", "de"])), 0.into(), 0.into(),]
        );
        assert_eq!(
            query
                .order_by_column("j.id", "asc")
                .pluck_values("j.id")
                .await
                .unwrap(),
            [1.into(), 2.into()]
        );
        assert_eq!(
            table()
                .where_json_contains("j.document", json!({"settings":{"marker":null}}))
                .value_untyped("j.id")
                .await
                .unwrap(),
            1.into(),
        );
        assert_eq!(
            table()
                .where_json_doesnt_contain_key(marker)
                .order_by_column("id", "asc")
                .pluck_values("id")
                .await
                .unwrap(),
            [2.into(), 3.into()],
        );
        assert_eq!(
            table()
                .where_json_doesnt_contain(tags, json!("de"))
                .pluck_values("id")
                .await
                .unwrap(),
            [2.into()],
        );
        let quoted = "j.document->nested'\\?->dotted.key?'";
        assert_eq!(
            table()
                .where_json_contains_key(quoted)
                .value_untyped("j.id")
                .await
                .unwrap(),
            1.into(),
        );
        assert_eq!(
            table()
                .where_json_contains_key("j.document->groups[0][-1]")
                .value_untyped("j.id")
                .await
                .unwrap(),
            1.into()
        );
        assert_eq!(
            table()
                .where_json_contains_key("j.document->groups[0]")
                .value_untyped("j.id")
                .await
                .unwrap(),
            1.into()
        );
        assert_eq!(
            table()
                .where_json_contains_key("j.document->groups[9]")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        assert_eq!(
            table()
                .where_json_contains_key("j.document->groups[999999999999999999999]")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
        assert!(
            table()
                .where_json_contains_key("j.document->invalid\0key")
                .to_sql()
                .is_err()
        );

        let mut transaction = db.begin_transaction().await.unwrap();
        let changed = transaction
            .table("json_paths")
            .where_json_contains("document->settings->tags", json!("de"))
            .where_json_contains_key("document->settings->marker")
            .update(BTreeMap::from([("seen".into(), 1.into())]))
            .await
            .unwrap();
        assert_eq!(changed, 1);
        assert_eq!(
            transaction
                .table("json_paths")
                .where_json_contains_key("document->settings->marker")
                .value_untyped("seen")
                .await
                .unwrap(),
            1.into()
        );
        transaction.roll_back(None).await.unwrap();
        assert_eq!(
            table()
                .where_json_contains_key(marker)
                .value_untyped("j.seen")
                .await
                .unwrap(),
            0.into()
        );
        db.statement("DROP TABLE app_json_paths", &[])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn json_updates_run_on_postgres_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_JSON_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_JSON").is_none());
        return;
    };
    for (capacity, storage) in [(100, "jsonb"), (100, "json"), (0, "jsonb"), (0, "json")] {
        let db = connection(json!({"url":url,"prefix":"app_","statement_cache_capacity":capacity}));
        db.statement(
            &format!("CREATE TABLE app_json_updates (id integer PRIMARY KEY, options {storage}, seen integer DEFAULT 0)"),
            &[],
        )
        .await
        .unwrap();
        let original = json!({
            "items": [{"enabled":false}, {"enabled":false}],
            "profile": {"marker":true, "keep":10},
        });
        db.insert(
            "INSERT INTO app_json_updates (id, options) VALUES (?, ?), (?, NULL)",
            &[1.into(), Value::Json(original.clone()), 2.into()],
        )
        .await
        .unwrap();
        let mut transaction = db.begin_transaction().await.unwrap();
        let count = transaction
            .table("json_updates as j")
            .join_columns("json_updates as peer", "j.id", "=", "peer.id")
            .r#where("j.id", "=", 1)
            .where_json_contains_key("j.options->profile")
            .order_by_column("j.id", "asc")
            .limit(1)
            .update(BTreeMap::from([
                ("j.options->items[-1]->enabled".into(), true.into()),
                (
                    "options->profile->a.b'\\,?".into(),
                    Value::Json(json!([1, 2])),
                ),
                ("options->profile->display.name".into(), "O'Reilly".into()),
                ("options->profile->marker".into(), Value::Null),
                ("options->missing->nested".into(), true.into()),
                (
                    "options->added".into(),
                    Value::Json(json!({"kind":"native"})),
                ),
                ("seen".into(), 7.into()),
            ]))
            .await
            .unwrap();
        assert_eq!(count, 1);
        let row = transaction
            .table("json_updates")
            .r#where("id", "=", 1)
            .first_row()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.get("seen"), Some(&7.into()));
        assert_eq!(
            row.get("options"),
            Some(&Value::Json(json!({
                "items": [{"enabled":false}, {"enabled":true}],
                "profile": {
                    "a.b'\\,?": [1,2],
                    "display.name": "O'Reilly",
                    "marker": null,
                    "keep": 10,
                },
                "added": {"kind":"native"},
            })))
        );
        transaction.roll_back(None).await.unwrap();
        let row = db
            .table("json_updates")
            .r#where("id", "=", 1)
            .first_row()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.get("seen"), Some(&0.into()));
        assert_eq!(row.get("options"), Some(&Value::Json(original)));
        assert_eq!(
            db.table("json_updates")
                .r#where("id", "=", 2)
                .update(BTreeMap::from([("options->missing".into(), true.into()),]))
                .await
                .unwrap(),
            1,
        );
        assert_eq!(
            db.table("json_updates")
                .r#where("id", "=", 2)
                .value_untyped("options")
                .await
                .unwrap(),
            Value::Null
        );
        assert!(matches!(
            db.table("json_updates")
                .update(BTreeMap::from([(
                    "options->invalid\0key".into(),
                    true.into()
                )]))
                .await,
            Err(DatabaseError::InvalidQuery("JSON path"))
        ));
        assert!(
            db.table("json_updates")
                .update_or_insert_untyped(
                    BTreeMap::from([("id".into(), 1.into())]),
                    BTreeMap::from([("options->profile->committed".into(), true.into())]),
                )
                .await
                .unwrap()
        );
        assert_eq!(
            db.table("json_updates")
                .where_json_contains("options->profile", json!({"committed": true}))
                .value_untyped("id")
                .await
                .unwrap(),
            1.into(),
        );
        assert_eq!(
            db.table("json_updates")
                .order_by_column("id", "desc")
                .limit(1)
                .delete()
                .await
                .unwrap(),
            1,
        );
        assert_eq!(
            db.table("json_updates").pluck_values("id").await.unwrap(),
            [1.into()]
        );
        db.statement("DROP TABLE app_json_updates", &[])
            .await
            .unwrap();
    }
}

async fn verify_cursor(db: Connection) {
    db.statement("DROP TABLE IF EXISTS cursor_records", &[])
        .await
        .unwrap();
    db.statement(
        "CREATE TABLE cursor_records (id INTEGER PRIMARY KEY, payload VARCHAR(30))",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO cursor_records VALUES (1, 'one'), (2, 'two'), (3, 'three')",
        &[],
    )
    .await
    .unwrap();

    let mut unused = db.cursor("SELECT * FROM no_such_cursor_table", &[]);
    assert_eq!(db.scalar("SELECT 2", &[]).await.unwrap(), Value::Integer(2));
    // Errors are delivered by polling, never by creating the cursor.
    let error = unused.next().await.unwrap().unwrap_err();
    assert!(
        matches!(
            (db.driver(), error.original()),
            (
                openrust::database::Driver::Sqlite,
                DatabaseError::Sqlite { .. }
            ) | (
                openrust::database::Driver::MySql,
                DatabaseError::Mysql { .. }
            ) | (
                openrust::database::Driver::Postgres,
                DatabaseError::Postgres { .. }
            )
        ),
        "{error:?}"
    );
    assert!(unused.next().await.is_none());

    let mut invalid = db.cursor("SELECT ?", &[]);
    assert!(matches!(
        invalid.next().await,
        Some(Err(DatabaseError::InvalidBindings {
            expected: 1,
            actual: 0
        }))
    ));
    assert!(invalid.next().await.is_none());
    let mut rows = db
        .table("cursor_records")
        .order_by_column("id", "asc")
        .cursor_rows();
    assert_eq!(
        rows.try_next().await.unwrap().unwrap().get("id"),
        Some(&Value::Integer(1))
    );
    drop(rows);
    let count = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        db.table("cursor_records").count_column("*"),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(count, 3);

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("INSERT INTO cursor_records VALUES (4, 'draft')", &[])
        .await
        .unwrap();
    let rows: Vec<_> = transaction
        .table("cursor_records")
        .select(["id", "payload"])
        .r#where("id", ">", 1_i64)
        .order_by_column("id", "asc")
        .cursor_rows()
        .try_collect()
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row.get("id").unwrap().clone())
            .collect::<Vec<_>>(),
        [2, 3, 4].map(Value::Integer)
    );
    assert_eq!(rows[2].get("payload"), Some(&"draft".into()));
    transaction.roll_back(None).await.unwrap();
    assert_eq!(
        db.table("cursor_records").count_column("*").await.unwrap(),
        3
    );

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("INSERT INTO cursor_records VALUES (4, 'retained')", &[])
        .await
        .unwrap();
    let mut rows = transaction.cursor("SELECT id FROM cursor_records ORDER BY id", &[]);
    assert!(rows.try_next().await.unwrap().is_some());
    drop(rows);
    assert_eq!(
        transaction
            .table("cursor_records")
            .count_column("*")
            .await
            .unwrap(),
        4
    );
    transaction.commit().await.unwrap();

    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("INSERT INTO cursor_records VALUES (5, 'cancelled')", &[])
        .await
        .unwrap();
    let waiting = if db.get_driver_name() == "sqlite" {
        "WITH RECURSIVE rows(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM rows WHERE n < 5000000) SELECT sum(n) FROM rows"
    } else {
        "SELECT SLEEP(2)"
    };
    let mut rows = transaction.cursor(waiting, &[]);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(100), rows.try_next())
            .await
            .is_err()
    );
    drop(rows);
    assert!(matches!(
        transaction.commit().await,
        Err(DatabaseError::TransactionInterrupted)
    ));
    drop(transaction);
    assert_eq!(
        db.table("cursor_records").count_column("*").await.unwrap(),
        4
    );

    db.statement("DROP TABLE cursor_records", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn cursors_stream_on_sqlite() {
    verify_cursor(connection(
        json!({"driver":"sqlite","database":":memory:","max_connections":1}),
    ))
    .await;
}

#[tokio::test]
async fn sqlite_cursor_delivers_rows_before_a_later_query_error() {
    let db = connection(json!({"driver":"sqlite","database":":memory:","max_connections":1}));
    let mut rows = db.cursor(
        "SELECT json_extract(payload, '$.id') FROM (SELECT '{\"id\":1}' AS payload UNION ALL SELECT 'broken')",
        &[],
    );
    assert_eq!(
        rows.try_next().await.unwrap().unwrap().get_at(0),
        Some(&Value::Integer(1))
    );
    let error = rows.next().await.unwrap().unwrap_err();
    assert!(
        matches!(error.original(), DatabaseError::Sqlite { .. }),
        "{error:?}"
    );
    assert!(rows.next().await.is_none());
    assert_eq!(db.scalar("SELECT 2", &[]).await.unwrap(), Value::Integer(2));
}

#[tokio::test]
async fn cursors_stream_on_mysql() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    verify_cursor(connection(json!({"url":url,"max_connections":1}))).await;
}

#[tokio::test]
async fn prepared_mysql_rowsets_preserve_boundaries_and_connection_selection() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(
            std::env::var_os("REQUIRE_MYSQL").is_none(),
            "MySQL acceptance requires an isolated database"
        );
        return;
    };
    // 预先执行了建过程的写操作。显式关闭粘滞读取才能观察两个不同的物理连接。
    let db = connection(
        json!({"url":url,"max_connections":1,"read":{"max_connections":1},"sticky":false}),
    );
    db.unprepared("DROP PROCEDURE IF EXISTS query_rowsets")
        .await
        .unwrap();
    db.unprepared(
        "CREATE PROCEDURE query_rowsets(IN n INT) BEGIN
            SELECT n AS result;
            SELECT n AS result WHERE FALSE;
            SELECT n + 1 AS result;
        END",
    )
    .await
    .unwrap();
    db.unprepared("DROP PROCEDURE IF EXISTS query_no_rows")
        .await
        .unwrap();
    db.unprepared("CREATE PROCEDURE query_no_rows() DO 1")
        .await
        .unwrap();

    let sets = db
        .select_result_sets("CALL query_rowsets(?)", &[5.into()], true)
        .await
        .unwrap();
    assert_eq!(sets.iter().map(Vec::len).collect::<Vec<_>>(), [1, 0, 1, 0]);
    assert_eq!(sets[0][0].get("result"), Some(&5.into()));
    assert_eq!(sets[2][0].get("result"), Some(&6.into()));
    for sql in ["CALL query_no_rows()", "SELECT 5 WHERE FALSE"] {
        let sets = db.select_result_sets(sql, &[], true).await.unwrap();
        assert_eq!(sets.len(), 1);
        assert!(sets[0].is_empty());
    }
    assert!(matches!(
        db.select_result_sets("CALL query_rowsets(?)", &[], true)
            .await,
        Err(DatabaseError::InvalidBindings {
            expected: 1,
            actual: 0
        })
    ));
    assert!(
        db.select_result_sets("CALL nonexistent_rowsets()", &[], true)
            .await
            .is_err()
    );

    const CONNECTION_ID: &str = "SELECT CONNECTION_ID() AS id";
    let read = db
        .select_result_sets(CONNECTION_ID, &[], true)
        .await
        .unwrap();
    let write = db
        .select_result_sets(CONNECTION_ID, &[], false)
        .await
        .unwrap();
    assert_eq!(
        read[0][0].get("id"),
        Some(&db.scalar(CONNECTION_ID, &[]).await.unwrap())
    );
    assert_ne!(read[0][0].get("id"), write[0][0].get("id"));

    let mut tx = db.begin_transaction().await.unwrap();
    let pinned = tx.select_result_sets(CONNECTION_ID, &[]).await.unwrap();
    assert_eq!(pinned[0][0].get("id"), write[0][0].get("id"));
    let sets = tx
        .select_result_sets("CALL query_rowsets(?)", &[3.into()])
        .await
        .unwrap();
    assert_eq!(sets[0][0].get("result"), Some(&3.into()));
    assert_eq!(sets[2][0].get("result"), Some(&4.into()));
    tx.commit().await.unwrap();

    db.unprepared("DROP PROCEDURE query_rowsets").await.unwrap();
    db.unprepared("DROP PROCEDURE query_no_rows").await.unwrap();
}

#[tokio::test]
async fn sqlite_reports_unsupported_rowset_traversal() {
    let db = connection(json!({"driver":"sqlite","database":":memory:"}));
    assert!(matches!(
        db.select_result_sets("SELECT 1", &[], true).await,
        Err(DatabaseError::UnsupportedOperation("selectResultSets"))
    ));
}

#[tokio::test]
async fn integer_strings_bind_to_postgres_integer_columns_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    for capacity in [100, 0] {
        let db = connection(json!({"url":url,"statement_cache_capacity":capacity}));
        db.statement(
            "create table postgres_integer_strings (small smallint, regular integer, big bigint)",
            &[],
        )
        .await
        .unwrap();
        for (small, regular, big) in [
            ("-32768", "-2147483648", "-9223372036854775808"),
            ("32767", "2147483647", "9223372036854775807"),
            (" +1 ", " +1 ", " +1 "),
        ] {
            db.table("postgres_integer_strings")
                .insert(&[[
                    ("small".into(), small.into()),
                    ("regular".into(), regular.into()),
                    ("big".into(), big.into()),
                ]
                .into()])
                .await
                .unwrap();
            let row = db
                .table("postgres_integer_strings")
                .r#where("small", "=", small)
                .r#where("regular", "=", regular)
                .r#where("big", "=", big)
                .first_row()
                .await
                .unwrap()
                .unwrap();
            for (column, value) in [("small", small), ("regular", regular), ("big", big)] {
                assert_eq!(
                    row.get(column),
                    Some(&Value::Integer(value.trim().parse().unwrap()))
                );
            }
        }
        for (column, value) in [
            ("small", "32768"),
            ("small", "-32769"),
            ("regular", "2147483648"),
            ("regular", "-2147483649"),
            ("big", "9223372036854775808"),
            ("big", "not-an-integer"),
        ] {
            assert!(
                db.table("postgres_integer_strings")
                    .r#where(column, "=", value)
                    .first_row()
                    .await
                    .is_err()
            );
        }
        assert_eq!(
            db.table("postgres_integer_strings")
                .count_column("*")
                .await
                .unwrap(),
            3
        );
        db.statement("drop table postgres_integer_strings", &[])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn json_values_bind_to_postgres_native_and_text_columns_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    for capacity in [100, 0] {
        let db = connection(json!({"url":url,"statement_cache_capacity":capacity}));
        db.statement(
            "create table postgres_json_bindings (id integer primary key, text_value text, varchar_value varchar(255), json_value json, jsonb_value jsonb)",
            &[],
        )
        .await
        .unwrap();
        let first = json!(["personal_access", {"quoted": "a'\\b", "name": "你好"}]);
        let second = json!({"scopes": ["read", "write"], "enabled": true});
        for (id, document) in [
            (1, &first),
            (2, &Json::Null),
            (3, &json!([])),
            (4, &json!({})),
            (5, &json!("")),
        ] {
            let mut record = openrust::database::query::Record::from([("id".into(), id.into())]);
            for column in ["text_value", "varchar_value", "json_value", "jsonb_value"] {
                record.insert(column.into(), Value::Json(document.clone()));
            }
            db.table("postgres_json_bindings")
                .insert(&[record])
                .await
                .unwrap();
            let row = db
                .table("postgres_json_bindings")
                .r#where("id", "=", id)
                .first_row()
                .await
                .unwrap()
                .unwrap();
            for column in ["text_value", "varchar_value"] {
                let Some(Value::Text(text)) = row.get(column) else {
                    panic!("text JSON column");
                };
                assert_eq!(serde_json::from_str::<Json>(text).unwrap(), *document);
            }
            for column in ["json_value", "jsonb_value"] {
                assert_eq!(row.get(column), Some(&Value::Json(document.clone())));
            }
        }
        let mut update = openrust::database::query::Record::new();
        for column in ["text_value", "varchar_value", "json_value", "jsonb_value"] {
            update.insert(column.into(), Value::Json(second.clone()));
        }
        assert_eq!(
            db.table("postgres_json_bindings")
                .r#where("id", "=", 1)
                .update(update)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            db.table("postgres_json_bindings")
                .r#where("text_value", "=", Value::Json(second.clone()))
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        let row = db
            .table("postgres_json_bindings")
            .r#where("id", "=", 1)
            .first_row()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            row.get("text_value"),
            Some(&Value::Text(second.to_string()))
        );
        assert_eq!(row.get("jsonb_value"), Some(&Value::Json(second)));
        db.table("postgres_json_bindings")
            .r#where("id", "=", 1)
            .update(
                ["text_value", "varchar_value", "json_value", "jsonb_value"]
                    .into_iter()
                    .map(|column| (column.into(), Value::Null))
                    .collect::<openrust::database::query::Record>(),
            )
            .await
            .unwrap();
        let row = db
            .table("postgres_json_bindings")
            .r#where("id", "=", 1)
            .first_row()
            .await
            .unwrap()
            .unwrap();
        for column in ["text_value", "varchar_value", "json_value", "jsonb_value"] {
            assert_eq!(row.get(column), Some(&Value::Null));
        }
        db.statement("drop table postgres_json_bindings", &[])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn timestamp_bindings_run_on_postgres_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    for capacity in [100, 0] {
        let db = connection(json!({"url":url,"statement_cache_capacity":capacity}));
        let mut schema = db.get_schema_builder();
        schema
            .drop_if_exists("queue_timestamp_bindings")
            .await
            .unwrap();
        schema
            .create("queue_timestamp_bindings", |table| {
                table.string("id", 36).primary();
                table.timestamp("failed_at", None);
            })
            .await
            .unwrap();
        let stamp = "2026-11-20 12:34:56";
        db.table("queue_timestamp_bindings")
            .insert(&[[
                ("id".into(), "job".into()),
                ("failed_at".into(), stamp.into()),
            ]
            .into_iter()
            .collect()])
            .await
            .unwrap();
        let query = || {
            db.table("queue_timestamp_bindings")
                .r#where("failed_at", "=", stamp)
        };
        assert_eq!(query().count_column("*").await.unwrap(), 1);
        assert_eq!(
            query().first_row().await.unwrap().unwrap().get("failed_at"),
            Some(&Value::from(stamp))
        );
        assert_eq!(query().delete().await.unwrap(), 1);
        schema.drop("queue_timestamp_bindings").await.unwrap();
    }
}

#[tokio::test]
async fn time_bindings_run_on_postgres_in_both_prepare_modes() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    for capacity in [100, 0] {
        let db = connection(json!({"url":url,"statement_cache_capacity":capacity}));
        for (input, expected) in [
            ("00:00:00".into(), "00:00:00".into()),
            ("12:34:56.123456".into(), "12:34:56.123456".into()),
            (Value::Null, Value::Null),
        ] {
            let rows = db
                .select("select cast(cast(? as time) as text) as clock", &[input])
                .await
                .unwrap();
            assert_eq!(
                rows[0].get("clock"),
                Some(&expected),
                "statement_cache_capacity={capacity}"
            );
        }

        let invalid = db
            .select("select cast(? as time)", &["25:00:00".into()])
            .await
            .unwrap_err();
        assert_eq!(
            invalid
                .as_server_error()
                .and_then(|error| error.code.as_deref()),
            Some("22008")
        );
        let rows = db.select("select 1 as healthy", &[]).await.unwrap();
        assert_eq!(rows[0].get("healthy"), Some(&1.into()));
    }
}

#[tokio::test]
async fn postgres_abandoned_transaction_does_not_poison_the_pool() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    let db = connection(json!({"url":url,"max_connections":1}));
    db.statement(
        "create table queue_transaction_probe (id integer primary key)",
        &[],
    )
    .await
    .unwrap();
    let mut transaction = db.begin_transaction().await.unwrap();
    transaction
        .statement("insert into queue_transaction_probe values (1)", &[])
        .await
        .unwrap();
    assert!(
        transaction
            .statement("insert into queue_transaction_probe values (1)", &[])
            .await
            .is_err()
    );
    drop(transaction);
    assert_eq!(
        db.table("queue_transaction_probe")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    db.statement("insert into queue_transaction_probe values (2)", &[])
        .await
        .unwrap();
    assert_eq!(
        db.table("queue_transaction_probe")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    db.get_schema_builder()
        .drop("queue_transaction_probe")
        .await
        .unwrap();
}
