# Query Builder

## Running Database Queries

Start with `Db::table("users")?` in an application lifecycle or `connection.table("users")` on a named connection. Use `transaction.table("users")` inside a transaction to keep the query on its physical write connection. The builder's terminal methods are asynchronous and return a `Result`.

`get::<T>()` decodes all matching rows into `Vec<T>`. `first::<T>()` decodes the first result into `Option<T>`, and `find::<T>(id)` looks up the `id` column. These methods capture the query and its connection when called, so you can reuse the builder while the reads are pending. Use `get_rows`, `first_row`, or `find_row` for framework `Row` values and row callbacks. For a query that explicitly borrows a transaction, use the row methods, `sole_row`, or `into_query()` to read on its active connection.

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn latest_report_ids(db: &Connection) -> DatabaseResult<(Vec<i64>, Option<i64>)> {
    let reports = db.table("reports").select(["id"]).order_by_desc("id");
    let latest = reports.first::<i64>();
    Ok((reports.get::<i64>().await?, latest.await?))
}
```

`value::<T>(column)` decodes the first matching row and returns `None` for a missing row or SQL `NULL`. `pluck::<T>(column)` reads the column in query order. Use `pluck::<Option<T>>(column)` to keep SQL `NULL` entries. A named projection or alias already present in the query is preserved. Use `value_untyped` or `pluck_values` to work with framework values and callbacks, including queries that explicitly borrow a transaction.

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn report_totals(db: &Connection) -> DatabaseResult<(Option<i64>, Vec<Option<i64>>)> {
    let reports = db.table("reports")
        .select(["total as amount"])
        .order_by("id");
    let first = reports.value::<i64>("amount");
    Ok((first.await?, reports.pluck::<Option<i64>>("amount").await?))
}
```

Use `exists` or `doesnt_exist` to test for rows. `use_write_connection()` sends a read to the writer when a replica is configured. The existing `use_write_pdo()` method has the same behavior.

### Conditional Clauses {#conditional-clauses}

Use `scope` to apply a reusable set of clauses. `when` calls its closure only when the condition is true. `when_some` calls its closure only when the option contains a value, and passes that value to it.

```rust
use openrust::{database::query::Builder, support::facades::Db};

fn visible(query: Builder<'_>) -> Builder<'_> {
    query.r#where("id", ">=", 2).order_by_column("id", "asc")
}

let read_from_writer = true;
let max_id = Some(4_i64);
let after_id = Some(3_i64);
let ids = Db::table("query_scope_items")?
    .scope(visible)
    .when(read_from_writer, |query| query.use_write_connection())
    .when_some(max_id, |query, id| query.r#where("id", "<=", id))
    .when_some(after_id, |query, id| query.r#where("id", ">", id))
    .pluck_values("id")
    .await?;
```

### Aggregates

`count()` returns an unsigned integer. `min::<T>`, `max::<T>` and `sum::<T>` decode the result as `Option<T>`, and `avg` returns `Option<f64>`. All four borrow the builder and return `None` when no non-null values match. For the previous `Value` results use `min_untyped`, `max_untyped`, `sum_untyped` or `avg_untyped`. Only `sum_untyped` substitutes zero for an empty sum.

Use `min`, `max`, `sum` and `avg` on ungrouped queries. For grouped queries, `count()` counts the groups that remain after `having` and pagination. To read the maximum stock in each category, group by `category_id`, select `col("stock").max().alias("top_stock")` and read the result rows with `get`.

For Eloquent, these aggregates respect global scopes. `distinct()` includes the model's columns even when you select a single field. Two different models with the same field value still contribute two rows. Use `count_column("rating")` to count non-null ratings.

When aggregating a `db::union` or `db::union_all` without an outer join, a qualified column such as `b.id` can refer to a later branch. The builder matches its position to the first branch's output, including aliases, before applying ordering and limits. `count()` uses that same mapping when counting a page of union results.

#### Aggregate Projections {#aggregate-projections}

Select several aggregates in one query with `col`. Use `alias` to name each result column. `count_distinct` counts different non-null values, and `col("*").count()` counts rows. The returned row preserves the driver's SQL values, including `NULL` for an empty sum.

```rust
use openrust::{database::query::col, support::facades::Db};

let totals = Db::table("scores")?
    .select([
        col("category"),
        col("*").count().alias("entries"),
        col("points").count_distinct().alias("different"),
        col("points").sum().alias("total"),
    ])
    .group_by(["category"])
    .order_by_column("category", "asc")
    .get_rows()
    .await?;
```

## Streaming Results {#streaming-results}

Use `fetch_using(|row| ...)` to map framework rows into an application type. Call `get`, `first`, `sole`, or `cursor` on the mapped query. The closure returns a `DatabaseResult`, and a cursor applies it as each row is read.

Use `cursor::<T>()` to decode one row per poll. The cursor captures the query and its connection when created. The first poll starts the query. The cursor ends after its first query or decoding error. Use `cursor_rows()` for framework rows and result callbacks. Dropping a cursor on a regular connection releases its lease.

```rust
use openrust::database::{Connection, DatabaseResult};
use openrust::stream::TryStreamExt as _;

pub async fn first_streamed_id(db: &Connection) -> DatabaseResult<Option<i64>> {
    let mut rows = db.table("reports").select(["id"]).order_by("id").cursor::<i64>();
    rows.try_next().await
}
```

For a query that explicitly borrows a transaction, use `cursor_rows()` or `into_query().cursor_as::<T>()` and read the cursor to completion before issuing another statement or committing. Dropping it while the statement is in flight interrupts the transaction and dropping the transaction rolls back its work.

### Chunking Results {#chunking-results}

Call `chunk::<T>(size)` on an ordered query to fetch and decode one nonempty page whenever you poll for the next page. The offset skips rows at the start and the limit caps the total. Use keyset pagination if processing changes which rows match.

Use `chunk_by_id::<T>(size, key)` for pages or `lazy_by_id::<T>(size, key)` for individual rows. Select a unique, non-null integer key. A column name uses ascending order. `col("id").desc()` uses descending order. Keyset pagination replaces the original ordering and applies an offset to the first page only. Wrap a union in `from_sub` to apply the boundary to all branches, including when a query callback adds the union. When a join has columns with the same name, pass a qualified key such as `orders.id`. Select that column explicitly or through `orders.*`. Other projections can include raw SQL expressions and aliases.

When joined columns share an output alias, the position of the qualified key column determines the next batch.

```rust
use openrust::{
    database::{Connection, DatabaseResult, query::col},
    stream::TryStreamExt as _,
};

pub async fn process_reports(db: &Connection) -> DatabaseResult<()> {
    let mut pages = db.table("reports")
        .select(["id"])
        .chunk_by_id::<i64>(200, col("id").desc());

    while let Some(ids) = pages.try_next().await? {
        println!("{}", ids.len());
    }
    Ok(())
}
```

On table and model queries, the typed streams report database and decoding errors when polled and then end. The native SQLite, PostgreSQL, MySQL, and MariaDB drivers support streaming. Drop the stream to stop fetching.

Use `chunk_with(count, callback)`, `chunk_by_id_with(count, callback, column, alias)`, or `chunk_by_id_desc` for async callbacks. The page number starts at 1, and `Ok(false)` stops processing. `each` and `each_by_id` visit individual rows. `lazy`, `lazy_by_id_column`, and `lazy_by_id_desc` stream ordinary rows or hydrated models. `chunk_map` maps rows asynchronously into one collection.

Offset batches use the ordering, offset, and total limit after `before_query` callbacks. The model implementations of `chunk_with` and `lazy` use the primary key when the query still has no order.

## Select Statements

`select` sets the projection and `add_select` extends it. Columns accept an `as` alias. Use `distinct()` to remove duplicate rows. The dialect quotes identifiers and applies the connection's table prefix. Pass a trusted expression explicitly with `select_raw` or `Db::raw`. Bind values separately and select identifiers from application-defined names.

Use `select_expression(expression, alias)` on Query Builder or an Eloquent query to append a trusted expression with bound values and a dialect-quoted alias.

`exists()` and `doesnt_exist()` borrow the query. You can reuse the same builder for a count or a read, including inside a transaction. The existence check removes ordering and its bindings after running query callbacks, except when group limits or row locks depend on the order. The original builder retains its ordering and bindings.

Typed `get`, `first`, `sole`, `find`, `cursor`, `value` and `pluck` reads on `tx.table(...)` use that transaction. Finish reading before committing or rolling back. A deferred read cannot switch to a pooled connection once its transaction has ended.

Chunked reads and pagination also stay in the transaction, including count queries and column discovery. Consume all pages before the transaction ends.

`timeout(Some(1))` sets a one-second server deadline for MySQL read-only queries, including `exists()` and `UNION`. Pass `None` to restore the server default. The hint only applies to MySQL.

### Mixing column names and expressions {#mixed-select-lists}

Pass a tuple of up to 12 items to mix column names and expressions in `select` or `add_select`. For items of one type, use an array, a vector, a borrowed slice, or an iterator.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col, raw};

pub async fn order_totals(connection: &Connection, minimum: i64) -> DatabaseResult<Vec<Row>> {
    connection
        .table("orders")
        .select(("account_id", col("total").sum().alias("lifetime_total")))
        .add_select((col("*").count().alias("order_count"), raw!("max(total) as largest")))
        .filter(col("total").ge(minimum))
        .group_by(["account_id"])
        .get_rows()
        .await
}
```

### Index hints {#index-hints}

The last index hint on a query takes effect. MySQL and MariaDB support `use_index`, `force_index`, and `ignore_index`, with one name or a comma-separated list. SQL Server applies `force_index` to a single index and combines it with any row-lock hints on the same table. SQLite applies `force_index` to a single index other than `PRIMARY`. SQL Server and SQLite ignore the other two methods. PostgreSQL ignores all three. Use index names defined by the application.

```rust
use openrust::database::{Connection, DatabaseResult, Row};

pub async fn indexed_items(connection: &Connection, score: i64) -> DatabaseResult<Vec<Row>> {
    connection
        .table("items")
        .force_index("idx_score")
        .r#where("score", "=", score)
        .order_by_column("id", "asc")
        .get_rows()
        .await
}
```

### Raw expressions {#raw-expressions}

Use `database::raw!` to build a SQL fragment for a projection, filter, ordering, or update. Bind a value with `{value}` and a nonempty list with `{...values}`. Use `alias` to name a projected expression. Combine raw filters with `&`, `|`, and `!`.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col, raw};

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
```

Pass `sqlx::AssertSqlSafe` for trusted SQL that contains a native operator such as PostgreSQL `?`. Schema defaults accept raw expressions without bound values. See [SQL templates](./getting-started.md#sql-templates) for complete statements.

## Joins

### Sources and ON conditions {#structured-joins}

Pass a table name, optionally with an alias, or a source from `Db::sub(query, alias)` to `join`, `left_join`, `right_join`, or `cross_join`. A cross join takes only the source. The other joins take an ON condition. Use `col("left.id").eq(col("right.id"))` to compare columns, and combine conditions with `&` and `|`. The same derived source can be passed to `Db::table`, `Connection::table`, or `Transaction::table`.

Use `join_columns` for an explicit column name, comparison operator, and second column name. `join_with` also accepts a closure that builds the ON condition.

```rust
use openrust::database::{Connection, DatabaseResult, Db, Row, query::col};

pub async fn items_in_region(connection: &Connection, region: &str) -> DatabaseResult<Vec<Row>> {
    let groups = connection.table("groups").select(["id"]).filter(col("region").eq(region));

    connection
        .table("items as i")
        .join(
            Db::sub(groups, "regional"),
            col("i.group_id").eq(col("regional.id")) & col("i.stock").gt(0),
        )
        .select(["i.code", "i.stock"])
        .order_by_column("i.code", "asc")
        .get_rows()
        .await
}
```

### Cross and straight joins {#cross-and-straight-joins}

Use `cross_join(Db::sub(query, alias))` to pair each outer row with every row of a derived query. On MySQL and MariaDB, `straight_join` keeps the left source before the right source in the join order. Use `straight_join_where` to bind a value in the join condition, `straight_join_with` for a closure, or `straight_join_sub` for a derived source.

```rust
use openrust::database::{Connection, DatabaseResult, Db, Row};

pub async fn label_paid_orders(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    let orders = connection.table("orders as o");
    let labels = orders.subquery("labels").r#where("active", "=", 1);

    orders
        .straight_join("payments as p", "o.id", "=", "p.order_id")
        .cross_join(Db::sub(labels, "label"))
        .r#where("p.state", "=", "paid")
        .select(["o.id", "label.code"])
        .order_by_column("label.code", "asc")
        .get_rows()
        .await
}
```

### Lateral Joins {#lateral-joins}

Use `join_lateral` or `left_join_lateral` on PostgreSQL, MySQL 8.0.14+, and SQL Server. Put the correlation in the subquery with `where_column`. The left join keeps outer rows with no match and returns null for their right-side columns. PostgreSQL and MySQL use `JOIN LATERAL`, and SQL Server uses `CROSS APPLY` or `OUTER APPLY`.

```rust
use openrust::database::{Connection, DatabaseResult, Row};

pub async fn latest_posts(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    let users = connection.table("users as u");
    let mut posts = users
        .subquery("posts as p")
        .select(["p.id as post_id"])
        .where_column("p.user_id", "=", "u.id")
        .r#where("p.published", "=", 1)
        .order_by_desc("p.id")
        .limit(1);

    users
        .left_join_lateral(&mut posts, "latest")?
        .select(["u.id", "latest.post_id"])
        .order_by_column("u.id", "asc")
        .get_rows()
        .await
}
```

## Unions

Call `union(&other)?` to remove duplicate rows, or `union_all(&other)?` to keep them. An order or limit applied before the union belongs to the first query. Apply an order or limit after the union to affect the combined result.

`openrust::db::table` builds a query without resolving the default connection immediately. Use `db::union([left, right])` for distinct rows or `db::union_all([left, right])` to keep duplicates. Both accept table queries or queries for the same model. An empty input fails when previewed or executed. The `Db` facade still returns an error immediately for empty input.

### Composing subqueries {#composing-subqueries}

Use `from_sub` to read from a derived table. `join_sub`, `where_exists`, `where_in_sub`, and `union_all` also accept another query builder. The outer statement compiles its subqueries and binds their parameters in SQL clause order. SQL compilation errors in an inner query can surface when you call `to_sql()` or execute the outer query.

```rust
use openrust::database::Db;

let mut source = Db::table("probe")?.select(["id"]).where_null("marker");
let selected = Db::table("probe")?
    .from_sub(&mut source, "p")?
    .use_write_connection()
    .value_untyped("p.id")
    .await?;
```

## Basic Where Clauses

Use `r#where(column, operator, value)` for `where`, since `where` is reserved in Rust. `or_where` combines predicates with OR. Group them with `where_nested` or negate the group with `where_not`. Use `where_null`, `where_not_null`, `where_in`, `where_not_in`, `where_between`, or `where_column` for those comparisons. An empty IN matches no rows. An empty NOT IN matches all rows.

Call `merge_wheres(&other)` to append another Query Builder's WHERE predicates and bindings in order, without adding parentheses.

Use `dynamic_where("whereFirstNameOrOrderNumber", vec!["Ada".into(), 7.into()])?` on a Query or Eloquent builder to build equality predicates from a camelCase name starting with `where`. `And` and `Or` preserve SQL precedence, and null values produce `IS NULL`.

`where_like` accepts a case-sensitivity flag. `where_date` and `where_time` use `jiff::civil::Date` and `jiff::civil::Time`. Use the result of `to_sql()` to inspect the SQL and parameters in execution order. Eloquent queries expose the same date and time predicates, including the `or_where_*` variants.

```rust
use openrust::database::{Connection, DatabaseResult, Row, Value};

pub async fn active_users(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    connection
        .table("users")
        .select(["id", "name"])
        .r#where("active", "=", true)
        .where_nested(|query| {
            query
                .where_null("archived_at")
                .or_where("name", "=", "Admin")
        })
        .order_by_column("id", "asc")
        .for_page(1, 20)
        .get_rows()
        .await
}

pub async fn active_count(connection: &Connection) -> DatabaseResult<u64> {
    connection
        .table("users")
        .r#where("active", "=", Value::Bool(true))
        .count()
        .await
}
```

### Text patterns {#text-patterns}

Use `like` for SQL patterns. `%` matches any sequence and `_` matches one character. Pass a string to bind the pattern or `col` to read it from another column. PostgreSQL uses `ILIKE`, MySQL and MariaDB follow the expression's collation, and SQLite's default `LIKE` folds ASCII case only.

Use `like_case_sensitive` to distinguish case. SQLite compiles it to `GLOB` and accepts only bound text or `NULL` as the pattern. Use `starts_with`, `ends_with`, or `contains` for literal searches. They escape `%`, `_`, and backslashes and follow the case rules of `like`. The same five methods are available on declared text columns, including nullable text columns and text newtypes. Negate a condition with `!`. Rows where the matched value is `NULL` are excluded from both the match and its negation.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col};

pub async fn matching_coupons(connection: &Connection, search: &str) -> DatabaseResult<Vec<Row>> {
    connection
        .table("coupons")
        .filter(col("code").like(col("campaign_pattern")))
        .filter(col("description").contains(search))
        .filter(!col("code").like_case_sensitive("INTERNAL%"))
        .get_rows()
        .await
}
```

### Date and time expressions {#date-and-time-expressions}

Use `date`, `time`, `year`, `month`, and `day` in projections, filters, sorting, and grouping. `year`, `month`, and `day` return integers. Bind a `civil::Date` or `civil::Time` to compare a date or time part. Declared date and time columns expose the matching methods.

`is_past`, `is_future`, `is_today`, `is_before_today`, and `is_after_today` read the UTC application clock when the condition is built. Build these conditions inside the application scope. The same methods are available on nullable and non-nullable timestamp columns. `!` negates a condition while still excluding rows whose value is SQL `NULL`. Keep the database session in UTC when querying timezone-aware columns by UTC day.

```rust
use openrust::{
    database::{Connection, DatabaseResult, Row, query::col},
    time::civil::Date,
};

pub async fn orders_by_day(connection: &Connection, first_day: Date) -> DatabaseResult<Vec<Row>> {
    connection
        .table("orders")
        .select((col("created_at").date().alias("day"), col("*").count().alias("total")))
        .filter(col("created_at").date().ge(first_day))
        .filter(!col("created_at").is_future())
        .group_by([col("created_at").date()])
        .order_by(col("created_at").date().asc())
        .get_rows()
        .await
}
```

## Advanced Where Clauses

Use `where_exists`, `where_not_exists`, `where_in_sub` or `where_sub` to embed a query. `select_sub` adds a scalar projection and `from_sub` selects from a derived table. Inside a transaction, build the embedded query with `subquery` on the outer builder. The outer query executes the whole statement on its transaction connection.

### Scalar subqueries in projections and sorting {#scalar-subqueries}

Call `alias` on a query that returns one value to use it as a named column in `select` or `add_select`. When there is no explicit projection, `add_select` with a scalar subquery also reads all columns from the query's source. Use `asc` or `desc` on the inner query to sort by its value.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col};

pub async fn users_by_post_count(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    let posts = || {
        connection
            .table("posts")
            .select([col("*").count()])
            .filter(col("posts.user_id").eq(col("users.id")))
    };
    connection
        .table("users")
        .add_select([posts().alias("posts_count")])
        .order_by(posts().desc())
        .order_by("users.id")
        .get_rows()
        .await
}
```

### Values and queries in conditions {#query-value-expressions}

Use `expr` or `Db::expr` to start a condition with a bound value, a trusted expression, or a query that returns one value. Comparison methods also accept scalar queries directly on the right. A string passed as a value is bound as a parameter. Use `col` to refer to a column by name.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::{col, expr}};

pub async fn affordable_users(connection: &Connection, budget: i64) -> DatabaseResult<Vec<Row>> {
    let plan = connection
        .table("plans")
        .select(["name"])
        .filter(col("plans.id").eq(col("users.plan_id")));
    connection
        .table("users")
        .filter(expr(plan).eq("Pro") & expr(budget).between(col("min_price"), col("max_price")))
        .get_rows()
        .await
}
```

### Membership conditions {#query-membership-conditions}

`is_in` and `is_not_in` take an iterator of values or a query that returns one column. `is_in` with an empty list matches no rows, and `is_not_in` matches every row. Nonempty lists and subqueries follow SQL's `NULL` rules.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col};

pub async fn tagged_posts(connection: &Connection, tags: &[&str]) -> DatabaseResult<Vec<Row>> {
    let tagged = connection
        .table("post_tags")
        .select(["post_id"])
        .filter(col("tag").is_in(tags));
    connection
        .table("posts")
        .filter(col("id").is_in(tagged) & col("status").is_not_in(["draft", "archived"]))
        .get_rows()
        .await
}
```

### Combining conditions and checking for matching rows {#composable-existence-conditions}

`exists(query)` checks whether a subquery returns at least one row. Use `!exists(query)` to match when it returns none. `all` and `any` group conditions with AND and OR. They skip `None` entries. With no conditions, `all` matches every row and `any` matches no rows.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::{all, any, col, exists}};

pub async fn customers_to_review(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    let orders = connection
        .table("orders")
        .filter(col("orders.customer_id").eq(col("customers.id")));
    connection
        .table("customers")
        .filter(all([
            col("active").eq(true),
            any([exists(orders), col("requires_review").eq(true)]),
        ]))
        .get_rows()
        .await
}
```

### MySQL Subqueries Across Schemas {#mysql-cross-schema-subqueries}

Builders for two MySQL schemas can be combined when their configured server endpoints match. The builder prefixes the inner query’s unqualified primary table with its schema. Tables that already include a schema retain it. Qualify any additional joined tables or prebuilt derived sources explicitly.

```rust
use openrust::database::{Connection, DatabaseResult, Value};

async fn active_customers(
    primary: &Connection,
    reporting: &Connection,
) -> DatabaseResult<Vec<Value>> {
    let mut active = reporting
        .table("customer_activity")
        .select(["customer_id"])
        .r#where("active", "=", 1);
    primary
        .table("customers")
        .where_in_sub("id", &mut active)?
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
}
```

MySQL runs the entire statement with the outer connection’s permissions. Grant that connection access to the referenced tables.

### Full-text search expressions {#full-text-search-expressions}

Pass an iterable of columns and the search terms to `query::search`. Pass the resulting expression to `filter` to match rows or to `order_by` to sort by descending relevance. Use `relevance()` to select the score or specify a sort direction explicitly. Search expressions can be combined with `&`, `|`, and `!`.

The default is natural-language search. PostgreSQL supports `phrase()`, `websearch()`, and `language(...)` (English by default). MySQL and MariaDB support `boolean()` and `expanded()` and use the columns in a matching `FULLTEXT` index. Other drivers return an unsupported-operation error.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::search};

pub async fn ranked_articles(connection: &Connection, term: &str) -> DatabaseResult<Vec<Row>> {
    let criteria = search(["title", "body"], term);

    connection
        .table("articles")
        .select(("title", criteria.relevance().alias("score")))
        .filter(criteria.clone())
        .order_by(criteria)
        .get_rows()
        .await
}
```

For PostgreSQL text columns, the query and the schema builder’s GIN index use the same text-vector expression. `NULL` text contributes an empty string. Use the same language and column order for both. Recreate a text GIN index created by an earlier OpenRust build if its expression lacks `coalesce`. Queries over an existing `tsvector` column can use `where_full_text_with` and `FullTextOptions::Postgres` with `vector: true`.

For text from a search box, use the default mode on MySQL and MariaDB or `websearch()` on PostgreSQL. Reserve MySQL and MariaDB `boolean()` for application-defined queries, since punctuation in input such as `C++` can produce a syntax error.

### Vector Similarity Clauses {#vector-similarity-clauses}

Vector queries use cosine distance on PostgreSQL with the `pgvector` extension and on MariaDB 11.7 or later. See [vector columns](./migrations.md#vector-columns) for enabling the PostgreSQL extension and declaring the column and index.

In typed SQL, bind a `Vector` directly. The native MariaDB driver sends packed little-endian `f32` components. Use a nonempty vector of finite numbers. SQLite and MySQL reject typed vector parameters, including `None::<Vector>`.

On PostgreSQL, include the schema containing the `vector` extension in the connection's search path. Both `Vector` and `None::<Vector>` are bound as `vector` even when the SQL does not specify a target column or cast.

#### Vector expressions {#vector-expressions}

Use `vector(&[f32])` in `Values` to write an embedding. Decode a stored vector into `Vector`, or use `Option<Vector>` for a nullable column. `database::query!` also accepts a `Vector` as a bound parameter on the vector-capable drivers.

Use `cosine_distance` in a projection, condition, or ordering. A declared `Vector` column exposes the same method. Ordering the distance expression puts rows with `NULL` distance last in both directions. `similar_to` filters by minimum cosine similarity and orders closest first. Similarity ranges from `-1` to `1`, and embeddings must have the same dimensions as the column.

```rust
use openrust::database::{Connection, DatabaseResult, Row, Vector, Values, query::col, vector};

pub async fn store_embedding(
    connection: &Connection,
    id: i64,
    embedding: &[f32],
) -> DatabaseResult<bool> {
    connection.table("documents")
        .insert_values(&[Values::new().set("id", id).set("embedding", vector(embedding))])
        .await
}

pub async fn nearest_documents(connection: &Connection, embedding: &Vector) -> DatabaseResult<Vec<Row>> {
    let distance = col("embedding").cosine_distance(embedding);
    connection.table("documents")
        .select(("id", distance.clone().alias("distance")))
        .filter(distance.clone().le(0.3))
        .order_by(distance)
        .get_rows()
        .await
}
```

#### Vector query clauses

`where_vector_similar_to` takes a numeric embedding, a minimum similarity from 0 to 1, and a flag for sorting the closest rows first. Pass `false` to provide your own sort. A score of 1 matches an identical direction.

```rust
use openrust::database::{Connection, DatabaseResult, Row};

pub async fn related_documents(
    connection: &Connection,
    embedding: &[f64],
) -> DatabaseResult<Vec<Row>> {
    connection
        .table("documents")
        .select(["id"])
        .select_vector_distance("embedding", embedding, Some("distance"))?
        .where_vector_similar_to("embedding", embedding, 0.7, true)?
        .limit(10)
        .get_rows()
        .await
}
```

Use `select_vector_distance`, `where_vector_distance_less_than`, `or_where_vector_distance_less_than`, and `order_by_vector_distance` independently when you need finer control. The distance filter includes the maximum distance. When projecting a PostgreSQL vector column, the result contains the vector as text. MariaDB returns the vector as bytes.

Eloquent builders expose the same vector methods. Use the distance predicates inside `where_nested` to group them with other conditions. Eloquent applies global scopes to the full group, including every `or_where_vector_distance_less_than` branch.

```rust
use openrust::database::eloquent::Model;

let mut query = Document::query_on(&connection).select(["id"]);
query.where_nested(|group| {
    group
        .where_vector_distance_less_than("embedding", &primary, 0.3)
        .or_where_vector_distance_less_than("embedding", &alternate, 0.2)
});
let documents = query.order_by_vector_distance("embedding", &primary)?.get().await?;
```

#### Text Embeddings {#text-embeddings}

Register an `Embeddings` service in the application container. The built-in `HttpEmbeddingProvider` accepts the complete URL of an OpenAI-compatible embeddings endpoint, the model, its token, and optional dimensions. Read these settings from trusted application configuration. For another provider, implement `EmbeddingProvider` and register it with `Embeddings::new`.

```rust
use std::sync::Arc;
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::query::embeddings::{Embeddings, HttpEmbeddingProvider},
};

let provider = HttpEmbeddingProvider::new(&endpoint, model, token, Some(1536))?;
app.container().instance(Arc::new(Embeddings::new(provider)))?;
```

In Query Builder and Eloquent, the vector methods with a `Text` suffix resolve the embedding asynchronously before adding the SQL clause. The numeric methods remain synchronous. Query text is sent to the configured provider on a cache miss. Successful embeddings are cached for 30 days in the application’s default cache, keyed by provider identity and input. The built-in identity includes the endpoint, model, credentials, and dimensions.

```rust
let documents = connection
    .table("documents")
    .select(["id"])
    .select_vector_distance_text("embedding", "Rust web frameworks", Some("distance"))
    .await?
    .where_vector_similar_to_text("embedding", "Rust web frameworks", 0.7, true)
    .await?
    .limit(10)
    .get_rows()
    .await?;
```

## JSON Where Clauses

Use `where_json_contains` and `where_json_doesnt_contain` to test JSON containment, `where_json_contains_key` and `where_json_doesnt_contain_key` to check path existence, and `where_json_length` to compare the length. Separate path segments with `->` and append indexes such as `groups[0]`. Each method has an `or_where` variant.

```rust
use openrust::database::{Connection, DatabaseResult, Row};
use serde_json::json;

pub async fn matching_users(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    connection
        .table("users")
        .where_json_contains("options->languages", json!("en"))
        .where_json_contains_key("options->timezone")
        .where_json_length("options->languages", ">", 1)
        .get_rows()
        .await
}
```

MySQL and PostgreSQL accept scalar, array, and object candidates. SQLite containment accepts scalar candidates. A key whose value is JSON null still exists. PostgreSQL uses native JSONB containment for both `json` and `jsonb` columns. Its length predicate uses `jsonb_array_length` on the selected array. Key checks support object keys and array indexes, including negative indexes such as `options->languages[-1]`. Missing keys and SQL NULL documents return false for key existence. PostgreSQL escapes path segments as SQL literals and binds the candidate and object key separately.

SQL Server uses `OPENJSON` for scalar containment, key existence, and length comparisons. A length comparison counts array items or object members, and an absent path or SQL NULL document produces a count of zero. Member names are case-sensitive, and array positions can be checked with paths such as `options->languages[0]`. These queries require database compatibility level 130 or higher.

On MySQL and MariaDB, a JSON path expression such as `col("options->timezone")` returns SQL NULL for a JSON `null` value or a missing path. The JSON string `"null"` remains text. Use `.is_null()` for either empty result or `.json_has_key()` to check whether the path exists.

### JSON Overlap {#json-overlap}

`where_json_overlaps` checks whether the selected JSON value shares an element or key-value pair with the candidate. MySQL uses `JSON_OVERLAPS`. `where_json_doesnt_overlap` negates the predicate, and both have `or_where` variants. For a missing path or SQL NULL document, MySQL returns SQL NULL, which a WHERE clause filters out even when the predicate is negated.

```rust
use openrust::database::{Connection, DatabaseResult, Value};
use serde_json::json;

async fn eligible_user_ids(connection: &Connection) -> DatabaseResult<Vec<Value>> {
    connection
        .table("users")
        .where_json_overlaps("options->languages", json!(["en", "fr"]))
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
}
```

Use a JSON value or an `Expression` containing trusted SQL with separate bindings. SQLite returns an unsupported operation error for these predicates.

## Ordering, Grouping, Limit and Offset

Use `order_by("id")` to sort ascending or `order_by(col("id").desc())` to sort descending. If the direction is supplied separately, call `order_by_column(column, direction)`. `reorder()` clears the current sort. Use `group_by` and `having` to filter groups. `limit` and `offset` select a range of rows. `for_page(page, per_page)` takes a one-based page number. When only an offset is supplied, the builder adds the dialect’s unbounded limit for SQLite and MySQL. Include a deterministic sort when selecting pages.

### Grouping and filtering results {#grouping-expressions}

Pass column names or expressions to `group_by`. Use `having` with a condition on the resulting groups, and combine conditions with `&` and `|`. For a column name, operator and value, use `having_column`.

`count()` counts the rows or groups the query would return, including the effects of `distinct`, unions, limits and offsets. It borrows the builder so it can be used again. Call `count_column("rating")` for the SQL aggregate that ignores NULL ratings.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::col};

pub async fn departments(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    let total = col("*").count();

    connection
        .table("users")
        .select([col("department"), total.clone().alias("total")])
        .group_by([col("department")])
        .having(total.ge(2))
        .order_by_desc("total")
        .get_rows()
        .await
}
```

### Random ordering {#random-ordering}

Pass `random()` to `order_by` when the query should choose rows at random. The query compiles the function for its SQL dialect. `in_random_order(Some(seed))` accepts a seed on MySQL and MariaDB. Use a deterministic ordering when paging through results.

```rust
use openrust::database::{Db, query::random};

let sampled = Db::table("probe")?
    .use_write_connection()
    .where_null("marker")
    .order_by_column(random(), "asc")
    .value_untyped("id")
    .await?;
```

### Value ranges and explicit ordering {#value-ranges-and-ordering}

Use `where_value_between(value, [lower, upper])` to test a bound value against two columns in each row. The bounds are inclusive. The negated form is `where_value_not_between`, and both forms have an OR variant.

`in_order_of` puts listed values first in the supplied order. Pass an array, a vector, or another iterator of values. Include `None` to give `NULL` a position. Unlisted values come last, and an empty list leaves the existing sort intact. Add a second sort for ties. When you pass a declared model column, use values compatible with its field type. For cursor pagination, use a regular column order. To apply list ordering to a union across databases, wrap the union in a derived table first.

```rust
use openrust::database::{Connection, DatabaseResult, Value};

pub async fn ordered_matches(connection: &Connection) -> DatabaseResult<Vec<Value>> {
    connection.table("order_ranges")
        .where_value_between(5, ["lower_bound", "upper_bound"])
        .in_order_of("status", ["active", "pending"])
        .order_by_column("id", "asc")
        .pluck_values("id")
        .await
}
```

#### Reset ordering and sort by recency {#reset-ordering-and-sort-by-recency}

`unordered()` removes existing sort clauses and their bindings. `latest` adds descending order, and `oldest` adds ascending order. Table queries accept names and SQL expressions. Model queries also accept declared model columns.

Parse a request parameter with `let direction = input.direction.parse::<openrust::db::Direction>()?;` and use `.order_by(col("id").order(direction))`. Declared model columns also accept `.order(direction)`. Only `asc` and `desc` are valid, ignoring ASCII case. Propagating the parse error from an HTTP handler returns 400.

```rust
use openrust::database::{query::{Builder, col}, raw};

pub fn sort_recent(query: Builder<'_>) -> Builder<'_> {
    query
        .unordered()
        .latest(raw!("coalesce(updated_at, created_at)"))
        .oldest(col("id"))
}
```

### Limit rows within each group {#group-limit}

Call `group_limit(count, column)` to limit the rows for each value of the partition column. `order_by` selects the rows retained within each group. Use a unique tie-breaker when the order must be deterministic. `offset` skips rows within each group, and a group limit of zero returns no rows.

The builder ranks rows with `row_number()` and hides the rank column from returned rows. Wrap a union in a derived table before applying a group limit.

```rust
use openrust::database::{Connection, DatabaseResult, Row};

pub async fn second_per_category(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    connection.table("group_items")
        .r#where("active", "=", true)
        .order_by_desc("score")
        .order_by_column("id", "asc")
        .group_limit(1, "category")
        .offset(1)
        .get_rows()
        .await
}
```

## Insert Statements

`insert` and `insert_or_ignore` borrow the builder. Pass a single `Values`, an array, or a `Vec<Values>` to get the affected row count (`u64`). An empty batch returns zero. Rows must have the same columns, but their order can differ. With a borrowed `Record` slice, `insert` still returns a boolean.

A custom batch type can implement `db::IntoRows` by returning a `Vec<Values>` from `into_rows(self)`. The query builder accepts the same batch type for `insert`, `insert_or_ignore` and `upsert`. Rows in one batch use the same columns and can list them in different orders. A qualified assignment such as `"i.stock"` targets the physical `stock` column in the insert.

`insert_or_ignore` returns the driver's affected-row count and uses its native ignore behavior. `insert_using` takes a column list and a select query. `insert_get_id` returns the key from the same execution result.

`insert_using(["id", "name"], source)` consumes the source query and executes `INSERT ... SELECT` on the target connection. Pass an empty column list to use table order. Wildcards, expressions and JSON paths are not target column names. Use `insert_using_mut` for the previous mutable source argument. Both `insert_using` and `upsert` borrow the target builder.

An Eloquent source query carries its global scopes and select bindings into the statement. For schemas on the same MySQL server, the target connection reads the source schema using its own credentials.

For `table("items as i")`, inserts target the physical `items` table. In an `upsert` update expression, `col("i.stock")` refers to the existing row. On SQLite, PostgreSQL, MySQL and MariaDB, `truncate()` also targets `items`. SQL Server requires an unaliased table name for `truncate()`.

On MySQL and MariaDB, `insert_get_id_untyped` returns generated IDs as `Value::Integer` when they fit in `i64`. Larger IDs use `Value::Unsigned`. This applies to both connections and transactions.

### Generated IDs and inserted rows {#insert-results}

`insert_get_id(values, "id")` borrows the builder and returns an `i64`. SQLite and PostgreSQL return the named column. MySQL and MariaDB use the generated ID from the insert result. For the previous `Record` input and `Value` result, use `insert_get_id_untyped(record)`.

Use `insert_get_id_for(record, "item_key")` to return a named key column on PostgreSQL. Other drivers keep their native generated ID behavior. PostgreSQL also uses `ON CONFLICT DO NOTHING` for `insert_or_ignore` and `insert_or_ignore_using`. SQL Server reports that these ignore operations are unsupported.

On PostgreSQL and SQLite, `insert_or_ignore_returning` returns only newly inserted rows. Supply the columns to return and optionally the unique columns whose conflict should be ignored. A conflict on another constraint still raises an error.

```rust
use openrust::database::{Connection, DatabaseResult, Row, query::Record};

pub async fn register_item(connection: &Connection, code: &str) -> DatabaseResult<Vec<Row>> {
    let item = Record::from([("code".into(), code.into())]);

    connection
        .table("items")
        .insert_or_ignore_returning(&[item], &["item_key", "code"], Some(&["code"]))
        .await
}
```

### Upserts

Pass one `Values` row, an array, or a vector to `upsert`, followed by the conflict columns and the columns to copy when a row already exists. PostgreSQL and SQLite match the supplied conflict target. MySQL and MariaDB detect conflicts using the table’s unique keys. The result is the driver’s affected-row count, which can count each changed row twice on MySQL and MariaDB.

```rust
use openrust::database::{Connection, DatabaseResult, values};

pub async fn save_stock(connection: &Connection, code: &str, stock: i64) -> DatabaseResult<u64> {
    let mut transaction = connection.begin_transaction().await?;
    let affected = transaction
        .table("items")
        .upsert(values! { code: code, stock: stock }, ["code"], ["stock"])
        .await?;
    transaction.commit().await?;
    Ok(affected)
}
```

#### Use the incoming row in a conflict expression {#upsert-incoming-values}

Pass `values!` as the third argument to compute values for a conflicting row. `excluded("stock")` references the attempted insert. Qualify existing columns with the table name to distinguish them from incoming values. A row inserted without a conflict uses the insert values and table defaults.

Pass at least one conflict column and one update assignment. All rows in a batch must supply the same columns. To leave early when there are no rows, pass an empty `Vec<Values>`.

```rust
use openrust::database::{Connection, DatabaseResult, excluded, query::col, values};

pub async fn receive_stock(connection: &Connection, code: &str, units: i64) -> DatabaseResult<u64> {
    connection
        .table("items")
        .upsert(
            values! { code: code, stock: units },
            ["code"],
            values! { stock: col("items.stock") + excluded("stock") },
        )
        .await
}
```

#### Assignments on Conflict {#upsert-conflict-assignments}

With `Values` rows, conflict assignments can update JSON paths on SQLite, PostgreSQL, MySQL and MariaDB. Paths on the same column apply in declaration order. For example, set `settings->flags` before writing `settings->flags->enabled`. Use `excluded(...)` to read a value from the attempted insert.

For a borrowed slice of `Record`, `upsert` accepts `None` to copy every supplied column or `Some(&[...])` to copy specific columns. `upsert_with` accepts assignments for this row format. `UpsertUpdate::FromInsert` copies the named insert column, `UpsertUpdate::Value` binds a fixed value, and `UpsertUpdate::Expression` accepts trusted SQL with separate bindings.

```rust
use openrust::database::{
    Connection, DatabaseResult,
    query::{Record, UpsertUpdate},
};

pub async fn import_stock(connection: &Connection, code: &str, stock: i64) -> DatabaseResult<u64> {
    let row = Record::from([("code".into(), code.into()), ("stock".into(), stock.into())]);
    connection
        .table("items")
        .upsert_with(
            &[row],
            &["code"],
            &[
                UpsertUpdate::FromInsert("stock"),
                UpsertUpdate::Value("source", "inventory import".into()),
            ],
        )
        .await
}
```

## Update Statements

`update` returns the affected row count. `update_or_insert(attributes, values)` takes two `Values` and checks the writer for matches. It updates all matching rows unless `values` is empty. If no row matches, it inserts the merged fields, with `values` taking precedence. Call it on `transaction.table(...)` to include the lookup and write in that transaction. Use `upsert` for a single atomic statement. For the previous single-row `Record` and boolean contract, use `update_or_insert_untyped`.

PostgreSQL applies joins and limits on updates or deletes by selecting the target rows in a subquery using `ctid`.

### Affected Rows on MySQL and MariaDB {#mysql-affected-rows}

MySQL and MariaDB count rows actually changed by an update. An update that sets a matching row to its current values returns `0`. An upsert reports `1` for an insert, `2` for a changed duplicate row, and `0` for an unchanged duplicate row. Set the connection option `"found_rows": true` to use matched-row counting instead.

### Update expressions and scalar subqueries {#update-expressions}

Use `update_with` to mix bound values, trusted SQL `Expression` values, and `UpdateValue::Subquery` assignments. Build a correlated subquery with `subquery` on the target builder. The database evaluates it for each matching row and determines the result of an empty or multi-row subquery. For JSON paths, MySQL, MariaDB, and PostgreSQL also accept expressions. SQLite merge patches accept literal values.

```rust
use std::collections::BTreeMap;

use openrust::database::{
    Connection, DatabaseResult,
    query::{Expression, UpdateValue},
};

pub async fn refresh_credits(connection: &Connection, id: i64) -> DatabaseResult<u64> {
    let accounts = connection.table("accounts as a");
    let mut credits = accounts
        .subquery("entries as e")
        .select_raw("sum(amount)", vec![])
        .where_column("e.account_id", "=", "a.id")
        .r#where("e.state", "=", "posted");

    accounts
        .r#where("a.id", "=", id)
        .update_with(BTreeMap::from([
            ("credits".into(), UpdateValue::Subquery(&mut credits)),
            (
                "note".into(),
                Expression::new("coalesce(?, 'pending')")
                    .with_bindings(vec!["refreshed".into()])
                    .into(),
            ),
        ]))
        .await
}
```

### PostgreSQL updates from joined sources {#postgresql-update-from}

Use `update_from` on PostgreSQL to update a target using joined sources. PostgreSQL lists the sources in `FROM` and applies their join conditions after the query predicates in `WHERE`. As in the framework, this form ignores ordering, limit, and offset. Use a `Record` for bound values or `ValueOperand` to mix bound values with trusted SQL expressions.

```rust
use openrust::database::{Connection, DatabaseResult, query::{Record, col}};

pub async fn verify_paid_orders(connection: &Connection) -> DatabaseResult<u64> {
    connection
        .table("orders as o")
        .join("payments as p", col("o.id").eq(col("p.order_id")))
        .r#where("p.state", "=", "paid")
        .update_from(Record::from([("status".into(), "verified".into())]))
        .await
}
```

`update`, `increment`, `decrement`, `delete` and `truncate` borrow the builder. Pass a nonempty `Values` or `Record` to `update`. Use `increment("stock", 2)` or `decrement("stock", col("reserved"))` for arithmetic. To update additional fields in the same statement, migrate three-argument calls to `increment_with` or `decrement_with`. A pending write captured in a transaction cannot run after rollback.

### SQL Server joined and limited writes {#sql-server-bounded-writes}

Update and delete operations with joins target the table or its alias using `FROM`. For writes without joins, a positive limit uses `TOP`. With an order, SQL Server selects the target rows using an ordered `TOP` subquery. Joined writes and writes with a positive offset apply no limit. A zero limit also omits `TOP`.

```rust
use std::collections::BTreeMap;
use openrust::database::{Connection, DatabaseResult};

pub async fn activate_latest(connection: &Connection) -> DatabaseResult<u64> {
    connection
        .table("event_archive")
        .r#where("score", "=", 0)
        .order_by_column("id", "desc")
        .limit(1)
        .update(BTreeMap::from([("score".into(), 1.into())]))
        .await
}
```

### Updating JSON Columns {#updating-json-columns}

Pass a key such as `options->preferences->enabled` to `update`. MySQL applies `JSON_SET` and supports array indexes. SQLite applies a merge patch, where a null member removes that key.

PostgreSQL uses `jsonb_set` on both `json` and `jsonb` columns. Each path segment and the new JSON value are bound separately. Use arrows for object keys and brackets for array indexes, including negative indexes. A dot within a path segment is part of the key. Multiple paths on the same column are applied in record key order within one assignment. JSON null is stored as a member value. Missing intermediate objects are left alone, and a SQL NULL document remains SQL NULL.

On SQL Server, passing a JSON path to `update` returns an unsupported-operation error before executing SQL. You can still replace the entire document by passing the column name and a `Value::Json` value.

```rust
use std::collections::BTreeMap;
use openrust::database::{Connection, DatabaseResult};

pub async fn enable_notifications(connection: &Connection, id: i64) -> DatabaseResult<u64> {
    connection
        .table("users")
        .r#where("id", "=", id)
        .update(BTreeMap::from([
            ("options->preferences->enabled".into(), true.into()),
            ("options->preferences->channel".into(), "email".into()),
        ]))
        .await
}
```

## Delete Statements

Apply conditions and call `delete()` to get the affected row count. Without a filter the deletion applies to the entire table. Use `truncate()` to clear a table and reset its generated IDs. On SQLite, row deletion and its triggers run before the sequence reset, within the same transaction. Run `truncate()` outside a MySQL transaction because MySQL implicitly commits this statement.

`truncate()` returns an error if the query uses filters, joins, groups, `having`, ordering, limits, offsets, or unions. Use `delete()` to remove matching rows.

### PostgreSQL table truncation {#postgresql-truncate}

PostgreSQL uses `TRUNCATE … RESTART IDENTITY CASCADE` by default. It clears the target table and the tables that reference it through foreign keys, and resets their owned sequences. Set `cascade_on_truncate` to `false` on a PostgreSQL connection to use PostgreSQL’s default refusal when other tables reference the target. When run on a transaction handle, the data and sequence resets roll back with that transaction.

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn reset_events(connection: &Connection) -> DatabaseResult<()> {
    connection.table("event_archive").truncate().await
}
```

### SQL Server table truncation {#sql-server-truncate}

SQL Server executes native `TRUNCATE TABLE`. It resets the identity seed and rejects truncation of a table referenced by a foreign key from another table. When run on a transaction handle, rollback restores the data and identity state.

## Pessimistic Locking

Use `lock_for_update` or `shared_lock` inside a transaction. `lock(true)` and `lock(false)` select the same modes. A locking query uses the write connection. SQLite applies its normal transaction locking and omits row-lock clauses.

On PostgreSQL and MySQL, `count`, `max`, and other aggregates on a locked query keep the lock on the rows they read until the transaction ends. PostgreSQL rejects row locks combined with `GROUP BY`, `DISTINCT`, or `HAVING`. Apply a lock to a query selecting base rows before aggregating when you need those shapes on PostgreSQL.

Use `skip_locked()` to skip locked rows or `no_wait()` to fail immediately on a lock conflict. Both request an update lock by default. Call `shared_lock()` first to keep a shared lock. SQLite omits row locks. Do not apply these policies to custom lock clauses or lock a union result.

On MySQL and PostgreSQL, typed aggregates apply the lock to the rows they read. A limit or `skip_locked()` determines which rows contribute to the result.

### Native locking clauses {#native-locking-clauses}

Pass an application-defined SQL clause to `lock` for options such as `FOR UPDATE SKIP LOCKED` on MySQL and PostgreSQL or `WITH (UPDLOCK, ROWLOCK, READPAST)` on SQL Server. On SQL Server, a custom lock combined with `force_index` must use a `WITH (...)` list. Never put request input into the clause.

```rust
use openrust::database::{DatabaseResult, Row, Transaction};

pub async fn next_unlocked(
    transaction: &mut Transaction,
    lock_clause: &'static str,
) -> DatabaseResult<Option<Row>> {
    transaction
        .table("job_slots")
        .order_by_column("id", "asc")
        .lock(lock_clause)
        .first_row()
        .await
}
```

## Execution callbacks and raw SQL

`before_query` returns the modified builder. The builder that runs a callback clears it on success and retains it for retry on failure. `after_query` receives and returns `Vec<Row>`. An empty vector means an empty result. `to_sql` applies query callbacks to a copy. `to_raw_sql` uses `&mut self` to apply callbacks and interpolate bindings for debugging. Pass `&mut Builder` when embedding a subquery so it can consume its pending callbacks.

```rust
let mut query = connection.table("users")
    .before_query(|query| Ok(query.r#where("active", "=", true)));
let sql = query.to_raw_sql()?;
let rows = query.after_query(|rows| Ok(rows)).get_rows().await?;
```

## Convert a builder to a driver query {#compiled-select-query}

Call `into_query()` to consume a builder and run its `SELECT` as a `Query`. Model builders apply global scopes and default relation counts before conversion. The conversion resolves the connection, applies `before_query`, and compiles the SQL and its bindings. The returned query reports errors when executed. A query built from a transaction borrows that transaction until the query is consumed.

Managed queries and `FromRow` use `Row`. Use `try_get::<T>("name")` or `try_get::<T>(0usize)` to decode one column, and use `Option<T>` for SQL `NULL`. `column_names()` preserves the order and repeated names of the selected columns. Use `columns()?` to read all values. If one column cannot be decoded, `columns()` returns that error.

The converted query carries the builder's parameters. Use `bind` for a remaining placeholder in a raw clause. Use `select`, `select_as`, or `cursor` to read native rows, and `use_write_connection` to route a read to the writer. The conversion supports SQLite, PostgreSQL, MySQL, and MariaDB. For SQL Server, use the builder’s `get_rows` or `cursor_rows` methods.

```rust
use openrust::database::{Row, Connection, DatabaseResult, query::col};

pub async fn active_users(connection: &Connection) -> DatabaseResult<Vec<Row>> {
    connection
        .table("users")
        .select(["id", "email"])
        .filter(col("active").eq(true))
        .into_query()
        .select()
        .await
}
```

## Binding Categories {#binding-categories}

Use `let sql = query.to_sql()?;` to preview a table or model query in one compilation. `sql.text()` contains the connection's placeholders, such as `$1` on PostgreSQL or `@P1` on SQL Server. `sql.bindings()` returns their values in order. Debug output includes only the SQL and binding count. Previewing borrows the builder and applies query callbacks to a copy.

`get_raw_bindings()` returns the ordered categories `select`, `from`, `join`, `where`, `group_by`, `having`, `order`, `union`, and `unionOrder`. `set_bindings(values, kind)` replaces a category; `add_binding(value_or_values, kind)` appends to it. Use `None` for the default `where` category or `Some("join")` for an explicit category. Unknown categories return an error. These methods consume and return the builder through `Result`.

```rust
let query = connection.table("users")
    .where_raw("id > ? and id < ?", Vec::new())
    .add_binding([1_i64, 10], None)?
    .set_bindings(vec![2.into(), 9.into()], None)?
    .r#where("active", "=", true);
let bindings = query.get_raw_bindings()?;
assert_eq!(bindings["where"], vec![2.into(), 9.into(), true.into()]);
```

Later conditions append their values after a manual replacement. `select` clears projection bindings, and `reorder` clears both regular and union order bindings. `merge_bindings(&other)` appends each category without copying SQL; ensure the SQL contains the matching placeholders. The typed values remain bound parameters, including values that contain SQL text. `get_bindings()` reports the parameters used by the compiled query; grouped limits move ordering parameters into the window projection and add bound numeric limits. `get_raw_bindings()` reports the original logical categories.

## Additional Query Conditions {#additional-query-conditions}

`from_raw(sql, bindings)` sets a trusted SQL source. `join_where`, `left_join_where` and `right_join_where` compare a join column with a bound value. Raw SQL must come from application code; pass user values through bindings.

`where_binary`, `where_not_binary` and their `or` variants use MySQL binary comparisons. Other drivers return an unsupported-operation error. The four `where_integer_in_raw` / `where_integer_not_in_raw` variants accept `Vec<i64>`; empty positive sets match nothing and empty negative sets match everything. `where_row_values` and `or_where_row_values` return `Result`, reject unequal column/value counts and invalid operators, and bind every value.

`having_null` / `having_not_null` and their `or` variants accept a column slice. `having_between` / `having_not_between` and their `or` variants accept two bounds. `having_nested` and `or_having_nested` receive a query builder and group its HAVING conditions; an empty callback adds no condition.

`in_random_order(None)` uses the driver's random function; `Some(seed)` supplies a MySQL seed. `reorder()` also clears union ordering, and `reorder_desc(column)` starts a new descending order. `for_page_before_id(per_page, last_id, column)` and `for_page_after_id` replace ordering for that column while keeping other sorts. Pass `None` for `last_id` to select non-null IDs without an ID boundary.

`raw_value(expression, bindings)` appends a raw projection and returns the first column of the first row, or `Value::Null` for no row. Existing projections retain priority. PostgreSQL can infer an untyped parameter projection as text, so `select ?` may return `Value::Text`; use an explicit SQL cast when the result needs a particular type.

`exists_or` and `doesnt_exist_or` accept a lazy async callback returning `DatabaseResult<T>`. They return `query::ExistsOr::Satisfied` when the condition holds, or `Callback(T)` after running the callback. Query errors skip the callback; callback errors propagate.

Use `sole::<T>().await` to require exactly one decoded row, or `sole_row().await` for a framework `Row`. `sole_value("label").await` returns the first selected value from that row. An existing projection keeps its column order. An empty result returns `RecordNotFound`, and a result with at least two rows returns `MultipleRecordsFound`.

Use `find_or(id, callback).await` to run an asynchronous fallback when the primary-key query finds no row. Match `FindOr::Found(row)` or `FindOr::Callback(value)` to distinguish the two results. Query errors and callback errors are returned to the caller.

`implode("label", "|").await` joins the selected column in query result order. Null values contribute an empty field. Use an empty separator to concatenate the values directly.
