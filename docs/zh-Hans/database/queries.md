# 查询构造器

## 执行数据库查询

在应用生命周期内使用 `Db::table("users")?`，或对具名连接调用 `connection.table("users")`。事务中使用 `transaction.table("users")`，让查询继续使用同一条写库物理连接。查询执行方法为异步，返回 `Result`。

`get::<T>()` 将所有匹配行解码为 `Vec<T>`。`first::<T>()` 将首条结果解码为 `Option<T>`，`find::<T>(id)` 按 `id` 列查找。这些方法在调用时捕获查询和连接，等待执行时仍可复用构建器。需要框架 `Row` 或结果回调时，使用 `get_rows`、`first_row` 或 `find_row`。显式借用事务的查询可用这些行读取方法、`sole_row` 或 `into_query()` 在当前事务连接上读取。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn latest_report_ids(db: &Connection) -> DatabaseResult<(Vec<i64>, Option<i64>)> {
    let reports = db.table("reports").select(["id"]).order_by_desc("id");
    let latest = reports.first::<i64>();
    Ok((reports.get::<i64>().await?, latest.await?))
}
```

`value::<T>(column)` 解码首条匹配行的指定列，无匹配行或该列为 SQL `NULL` 时返回 `None`。`pluck::<T>(column)` 按查询顺序读取该列，用 `pluck::<Option<T>>(column)` 保留空值。已选中的列和别名会保留。需要框架值、结果回调或显式借用事务时，使用 `value_untyped` 或 `pluck_values`。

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

用 `exists` 或 `doesnt_exist` 判断是否存在匹配行。配置读库时，可用 `use_write_connection()` 将本次读取发送到写库。已有的 `use_write_pdo()` 行为相同。

### 条件子句 {#conditional-clauses}

用 `scope` 应用可复用的查询子句。`when` 只在条件为真时调用闭包。`when_some` 仅在可选值为 `Some` 时调用闭包，并将其中的值传入。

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

### 聚合

`count()` 返回无符号整数。`min::<T>`、`max::<T>` 和 `sum::<T>` 将结果解码为 `Option<T>`，`avg` 返回 `Option<f64>`。这四个方法借用构建器，没有非空输入时返回 `None`。需要原有 `Value` 结果时，改用 `min_untyped`、`max_untyped`、`sum_untyped` 或 `avg_untyped`。只有 `sum_untyped` 会将空集的和转换为零。

在未分组的查询中使用 `min`、`max`、`sum` 和 `avg`。对于分组查询，`count()` 统计经过 `having` 和分页后保留的分组。要读取各分类的最高库存，可按 `category_id` 分组，选择 `col("stock").max().alias("top_stock")`，再用 `get` 读取各组结果。

Eloquent 聚合遵循全局作用域。即使只选择一个字段，`distinct()` 也会保留模型列，因此字段值相同的两个不同模型仍按两行计算。统计非空评分用 `count_column("rating")`。

对没有外层联结的 `db::union` 或 `db::union_all` 做聚合时，可用 `b.id` 等限定列名引用后续分支。构建器按列位置映射到首分支的输出名（含别名），再执行排序和行数限制。`count()` 统计联合查询分页结果时使用相同的列映射。

#### 聚合投影 {#aggregate-projections}

用 `col` 在同一次查询中选择多个聚合值，再用 `alias` 命名结果列。`count_distinct` 统计不同的非空值，`col("*").count()` 统计行数。结果行保留驱动返回的 SQL 值，包括空集合求和时的 `NULL`。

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

## 流式读取结果 {#streaming-results}

用 `fetch_using(|row| ...)` 将框架行转换为应用类型，然后在映射查询上调用 `get`、`first`、`sole` 或 `cursor`。闭包返回 `DatabaseResult`，游标在读取每一行时执行转换。

调用 `cursor::<T>()` 逐行解码。创建游标时捕获查询和连接，首次轮询时执行查询，遇到第一个查询或解码错误后结束。需要框架行或构建器结果回调时用 `cursor_rows()`。丢弃普通连接上的游标会释放连接租约。

```rust
use openrust::database::{Connection, DatabaseResult};
use openrust::stream::TryStreamExt as _;

pub async fn first_streamed_id(db: &Connection) -> DatabaseResult<Option<i64>> {
    let mut rows = db.table("reports").select(["id"]).order_by("id").cursor::<i64>();
    rows.try_next().await
}
```

显式借用事务的查询可用 `cursor_rows()` 或 `into_query().cursor_as::<T>()`。先读完游标，再执行下一条语句或提交。语句尚未执行完时丢弃游标会中断事务，丢弃该事务会回滚。

### 分批读取结果 {#chunking-results}

在已排序的查询上调用 `chunk::<T>(size)`。读取流的下一页时，才查询并解码一个非空批次。偏移量跳过开头的行，限制控制总行数。如果处理过程会改变哪些行符合查询条件，请使用按键分批。

用 `chunk_by_id::<T>(size, key)` 逐批读取，或用 `lazy_by_id::<T>(size, key)` 逐行读取。投影须包含唯一且非空的整数键。传列名按升序，传 `col("id").desc()` 按降序。按键分批会替换原排序，偏移量仅用于首批。用 `from_sub` 包装联合查询，可让边界条件作用于所有分支。查询回调添加的联合也需包装。联结中有同名列时，传入 `orders.id` 之类的限定键，并显式选取此列，或通过 `orders.*` 选取。其他投影可以包含原始 SQL 表达式和别名。

联结列使用同一个输出别名时，限定键在投影中的位置决定下一批的起点。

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

表查询和模型查询的类型化流在轮询时报告数据库或解码错误，随后结束。SQLite、PostgreSQL、MySQL 和 MariaDB 的原生驱动均支持流式查询。丢弃流会停止后续查询。

使用异步回调时，可调用 `chunk_with(count, callback)`、`chunk_by_id_with(count, callback, column, alias)` 或 `chunk_by_id_desc`。回调页码从 1 开始，返回 `Ok(false)` 会停止。`each` 和 `each_by_id` 逐行处理。`lazy`、`lazy_by_id_column` 和 `lazy_by_id_desc` 流式返回普通行或装配后的模型。`chunk_map` 异步映射各行并返回一个集合。

偏移分批采用 `before_query` 回调后的排序、偏移量和总行数上限。模型的 `chunk_with` 和 `lazy` 在查询仍无排序时使用主键排序。

## SELECT 语句

用 `select` 指定返回列，用 `add_select` 追加列。列名支持 `as` 别名。`distinct()` 去除重复行。语法编译器引用标识符并应用连接的表前缀。用 `select_raw` 或 `Db::raw` 显式传入可信表达式。值单独绑定，标识符从应用预先定义的名称中选择。

在 Query Builder 或 Eloquent 查询上用 `select_expression(expression, alias)` 追加带绑定值的可信表达式，别名按数据库方言引用。

`exists()` 和 `doesnt_exist()` 只借用查询。检查后可以继续用同一构建器计数或读取记录，事务内也一样。存在性检查在查询回调执行后移除排序及其绑定参数，分组限额和行锁需要排序时予以保留。原构建器保留其排序和绑定参数。

`tx.table(...)` 上的类型化 `get`、`first`、`sole`、`find`、`cursor`、`value` 和 `pluck` 使用当前事务。请在提交或回滚前完成读取。事务结束后，延迟执行的读取不会改用连接池。

分块与分页读取也使用当前事务，包括总数查询和列名探测。请在事务结束前读完所需页面。

`timeout(Some(1))` 为 MySQL 只读查询设置一秒服务端时限，支持 `exists()` 和 `UNION`。传入 `None` 恢复服务端默认值。该提示仅在 MySQL 生效。

### 混用列名与表达式 {#mixed-select-lists}

`select` 和 `add_select` 接受最多 12 项的元组，可在同一个投影中混用列名和表达式。同类型的投影项可以通过数组、向量、借用切片或迭代器传入。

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

### 索引提示 {#index-hints}

同一查询以最后设置的索引提示为准。MySQL 和 MariaDB 支持 `use_index`、`force_index` 和 `ignore_index`，可指定单个或以逗号分隔的多个名称。SQL Server 的 `force_index` 接收一个索引，并与同表的行锁提示合并。SQLite 的 `force_index` 对单个非 `PRIMARY` 索引生效。SQL Server 和 SQLite 忽略其余两种方法。PostgreSQL 忽略这三种提示。请使用应用定义的索引名称。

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

### 原始 SQL 表达式 {#raw-expressions}

用 `database::raw!` 构造投影、过滤、排序或更新中的 SQL 片段。用 `{value}` 绑定一个值，用 `{...values}` 绑定非空列表。用 `alias` 为投影表达式命名。可以用 `&`、`|` 和 `!` 组合原始过滤条件。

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

对于含 PostgreSQL `?` 等原生运算符的可信 SQL，传入 `sqlx::AssertSqlSafe`。Schema 默认值接受无绑定参数的原始表达式。完整 SQL 语句见 [SQL 模板](./getting-started.md#sql-templates)。

## 联结

### 来源与 ON 条件 {#structured-joins}

向 `join`、`left_join`、`right_join` 或 `cross_join` 传入表名或 `Db::sub(query, alias)` 构造的派生来源。表名可以带别名。交叉联结只接收来源，其他联结接收 ON 条件。使用 `col("left.id").eq(col("right.id"))` 比较列，使用 `&` 和 `|` 组合条件。同一个派生来源也可以传给 `Db::table`、`Connection::table` 或 `Transaction::table`。

显式传入两个列名和比较运算符时使用 `join_columns`。`join_with` 也接受构造 ON 条件的闭包。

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

### 交叉联结与固定顺序联结 {#cross-and-straight-joins}

使用 `cross_join(Db::sub(query, alias))` 将每一条外层记录与派生查询的每一条记录配对。MySQL 和 MariaDB 的 `straight_join` 保持左侧来源先于右侧来源。使用 `straight_join_where` 在联结条件中绑定值，`straight_join_with` 接收闭包，`straight_join_sub` 接收派生查询。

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

### 关联子查询联结 {#lateral-joins}

PostgreSQL、MySQL 8.0.14+ 和 SQL Server 支持 `join_lateral` 与 `left_join_lateral`。在子查询中用 `where_column` 引用外层列。左联结保留未匹配的外层行，右侧列返回 null。PostgreSQL 与 MySQL 使用 `JOIN LATERAL`，SQL Server 使用 `CROSS APPLY` 或 `OUTER APPLY`。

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

## UNION

调用 `union(&other)?` 去重，或用 `union_all(&other)?` 保留重复行。合并前设置的排序或行数限制作用于第一条查询，合并后设置的作用于合并结果。

`openrust::db::table` 构建查询时不会立即解析默认连接。用 `db::union([left, right])` 去重，或用 `db::union_all([left, right])` 保留重复行。两者都接受表查询或同一模型的查询。空输入在预览或执行时返回错误；原有 `Db` 门面仍在收到空输入时立即返回错误。

### 组合子查询 {#composing-subqueries}

使用 `from_sub` 读取派生表。`join_sub`、`where_exists`、`where_in_sub` 和 `union_all` 也接受另一个查询构建器。外层语句编译这些子查询，并按照 SQL 子句顺序传入绑定值。内层 SQL 的编译错误可能在调用外层查询的 `to_sql()` 或执行时返回。

```rust
use openrust::database::Db;

let mut source = Db::table("probe")?.select(["id"]).where_null("marker");
let selected = Db::table("probe")?
    .from_sub(&mut source, "p")?
    .use_write_connection()
    .value_untyped("p.id")
    .await?;
```

## 基本 WHERE 子句

Rust 中 `where` 是关键字，使用 `r#where(column, operator, value)` 对应 `where`。`or_where` 用 OR 连接条件，用 `where_nested` 加括号分组，用 `where_not` 否定分组。可用 `where_null`、`where_not_null`、`where_in`、`where_not_in`、`where_between` 或 `where_column` 表达相应比较。空 IN 不匹配任何行，空 NOT IN 匹配所有行。

`merge_wheres(&other)` 按原顺序追加另一个 Query Builder 的 WHERE 条件及绑定，并保留原有的 AND 和 OR 优先级。

Query 和 Eloquent 构造器均可用 `dynamic_where("whereFirstNameOrOrderNumber", vec!["Ada".into(), 7.into()])?` 从以 `where` 开头的驼峰式名称生成等值条件。`And` 和 `Or` 保留 SQL 优先级，空值生成 `IS NULL`。

`where_like` 接受区分大小写参数。`where_date` 和 `where_time` 分别接收 `jiff::civil::Date` 和 `jiff::civil::Time`。用 `to_sql()` 的返回值查看 SQL 和按执行顺序排列的参数。Eloquent 查询同样支持这些日期和时间条件，包括 `or_where_*` 变体。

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

### 文本模式匹配 {#text-patterns}

用 `like` 匹配 SQL 模式。`%` 匹配任意长度文本，`_` 匹配一个字符。传入字符串会绑定模式，传入 `col` 则从另一列读取模式。PostgreSQL 使用 `ILIKE`，MySQL 和 MariaDB 遵循表达式的排序规则，SQLite 默认的 `LIKE` 只忽略 ASCII 字母的大小写。

用 `like_case_sensitive` 区分大小写。SQLite 将它编译为 `GLOB`，模式只接受绑定文本或 `NULL`。用 `starts_with`、`ends_with` 或 `contains` 搜索字面文本。这些方法会转义 `%`、`_` 和反斜线，并沿用 `like` 的大小写规则。声明式文本列也提供这五种方法，包括可空文本列和文本 Newtype。用 `!` 将条件取反。被匹配值为 `NULL` 的行在匹配和取反时都会被过滤。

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

### 日期和时间表达式 {#date-and-time-expressions}

用 `date`、`time`、`year`、`month` 和 `day` 进行投影、筛选、排序或分组。`year`、`month` 和 `day` 返回整数。比较日期或时间部分时，可以绑定 `civil::Date` 或 `civil::Time`。声明式日期和时间列提供对应方法。

`is_past`、`is_future`、`is_today`、`is_before_today` 和 `is_after_today` 在构造条件时读取应用的 UTC 时钟，须在应用作用域内调用。可空和非空的声明式时间戳列均提供这些方法。用 `!` 将条件取反，SQL `NULL` 在两种情况下都会被过滤。按 UTC 日期查询带时区的列时，数据库会话应使用 UTC。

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

## 高级 WHERE 子句

用 `where_exists`、`where_not_exists`、`where_in_sub` 或 `where_sub` 引入子查询。`select_sub` 添加标量投影，`from_sub` 从派生表读取。事务中用外层构造器的 `subquery` 创建子查询，整条语句通过外层事务连接执行。

### 在投影和排序中使用标量子查询 {#scalar-subqueries}

对返回单个值的查询调用 `alias`，即可在 `select` 或 `add_select` 中把它作为具名列。尚未显式选列时，`add_select` 追加标量子查询也会读取查询来源的全部列。对内层查询调用 `asc` 或 `desc`，可按其结果排序。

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

### 在条件中使用值和查询 {#query-value-expressions}

用 `expr` 或 `Db::expr` 把绑定值、可信表达式或返回单个值的查询放在条件的左侧。比较方法的右侧也可直接传入标量查询。作为值传入的字符串会绑定为参数。用 `col` 按列名引用数据库列。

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

### 成员条件 {#query-membership-conditions}

`is_in` 和 `is_not_in` 接受值迭代器或返回一列的查询。空列表传给 `is_in` 时不匹配任意行，传给 `is_not_in` 时匹配所有行。非空列表和子查询遵循 SQL 的 `NULL` 规则。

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

### 组合条件与检查子查询是否有结果 {#composable-existence-conditions}

`exists(query)` 检查子查询是否至少返回一行。用 `!exists(query)` 匹配没有结果的情况。`all` 和 `any` 分别用 AND 和 OR 组合条件，并跳过 `None`。没有条件时，`all` 匹配所有行，`any` 匹配不到任何行。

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

### MySQL 跨库子查询 {#mysql-cross-schema-subqueries}

两个 MySQL 连接配置的服务端点一致时，可以组合它们的查询构建器。框架会给子查询尚未限定的主表加上库名，保留已指定库名的表。额外的 JOIN 表或预先构造的派生查询需显式指定库名。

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

MySQL 用外层连接的权限执行整条语句。外层连接的账号需要有权访问引用的表。

### 全文检索表达式 {#full-text-search-expressions}

向 `query::search` 传入可迭代的列和搜索词。将返回的表达式传给 `filter` 可筛选匹配行，传给 `order_by` 可按相关度降序排列。使用 `relevance()` 可以选择相关度分数或显式指定排序方向。检索表达式可以通过 `&`、`|` 和 `!` 组合。

默认使用自然语言检索。PostgreSQL 支持 `phrase()`、`websearch()` 和 `language(...)`，默认语言为英语。MySQL 和 MariaDB 支持 `boolean()` 和 `expanded()`，使用与查询列匹配的 `FULLTEXT` 索引。其他驱动会返回不支持该操作的错误。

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

对于 PostgreSQL 文本列，查询和 Schema 构建器创建的 GIN 索引使用相同的文本向量表达式。`NULL` 文本按空字符串处理，查询和索引的语言与列顺序应一致。如果早期 OpenRust 构建创建的文本 GIN 索引表达式缺少 `coalesce`，请重新创建该索引。查询已有的 `tsvector` 列时，可使用 `where_full_text_with`，并在 `FullTextOptions::Postgres` 中设定 `vector: true`。

对于搜索框中的文本，MySQL 和 MariaDB 使用默认模式，PostgreSQL 使用 `websearch()`。MySQL 和 MariaDB 的 `boolean()` 适合应用自行构造的查询，因为 `C++` 等输入中的标点可能引发语法错误。

### 向量相似度子句 {#vector-similarity-clauses}

向量查询使用 PostgreSQL 的 `pgvector` 扩展或 MariaDB 11.7 及以上版本的余弦距离。启用 PostgreSQL 扩展、声明列和索引的方法见[向量列](./migrations.md#vector-columns)。

在类型化 SQL 中直接绑定 `Vector`。MariaDB 原生驱动按小端顺序打包并发送 `f32` 分量。向量不能为空，且所有分量必须是有限数。SQLite 和 MySQL 不接受类型化向量参数，包括 `None::<Vector>`。

在 PostgreSQL 上，请将安装 `vector` 扩展的模式加入连接的搜索路径。即使 SQL 没有指定目标列或显式类型转换，`Vector` 和 `None::<Vector>` 也会按 `vector` 类型绑定。

#### 向量表达式 {#vector-expressions}

在 `Values` 中使用 `vector(&[f32])` 写入嵌入。读取时将结果解码为 `Vector`，可空列使用 `Option<Vector>`。在支持向量的驱动上，也可以通过 `database::query!` 绑定 `Vector` 参数。

可在投影、条件或排序中使用 `cosine_distance`。声明为 `Vector` 的列也提供该方法。按距离表达式升序或降序时，距离为 `NULL` 的行均放在末尾。`similar_to` 按最低余弦相似度筛选，并将最相近的记录排在前面。相似度范围为 `-1` 到 `1`，嵌入维数须与列一致。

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

#### 向量查询子句

`where_vector_similar_to` 接收数值向量、0 到 1 的最低相似度，以及是否将最相似的行排在前面的标志。传入 `false` 可自行排序。相似度 1 匹配方向相同的向量。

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

可独立使用 `select_vector_distance`、`where_vector_distance_less_than`、`or_where_vector_distance_less_than` 和 `order_by_vector_distance`。距离过滤包含等于上限的结果。查询 PostgreSQL 向量列时，结果以文本表示向量。MariaDB 返回向量的字节值。

Eloquent 构建器提供同样的向量方法。在 `where_nested` 里可以将距离谓词与其他条件分组。Eloquent 全局作用域约束整个分组，包括每个 `or_where_vector_distance_less_than` 分支。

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

#### 文本嵌入 {#text-embeddings}

在应用容器中注册 `Embeddings`。内置的 `HttpEmbeddingProvider` 接收兼容 OpenAI 嵌入协议的完整端点 URL、模型、令牌及可选维度。请从受信任的应用配置读取这些值。其他服务可实现 `EmbeddingProvider`，并通过 `Embeddings::new` 注册。

```rust
use std::sync::Arc;
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::query::embeddings::{Embeddings, HttpEmbeddingProvider},
};

let provider = HttpEmbeddingProvider::new(&endpoint, model, token, Some(1536))?;
app.container().instance(Arc::new(Embeddings::new(provider)))?;
```

Query Builder 和 Eloquent 中带 `Text` 后缀的方法先异步生成向量，再组装 SQL 子句。数值向量方法仍是同步的。缓存未命中时，查询文本会发送给配置的 Provider。成功结果按 Provider 标识与文本在应用默认缓存中保存 30 天。内置标识包含端点、模型、凭据和维度。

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

## JSON WHERE 子句

用 `where_json_contains` 和 `where_json_doesnt_contain` 判断 JSON 是否包含指定值，用 `where_json_contains_key` 和 `where_json_doesnt_contain_key` 检查路径是否存在，用 `where_json_length` 比较长度。用 `->` 分隔路径段，也可附加 `groups[0]` 这样的索引。每个方法都有 `or_where` 变体。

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

MySQL 和 PostgreSQL 支持标量、数组及对象候选值。SQLite 的包含条件接受标量。值为 JSON null 的键仍存在。PostgreSQL 对 `json` 和 `jsonb` 列使用原生 JSONB 包含运算，并用 `jsonb_array_length` 检查所选数组的长度。键存在条件支持对象键和数组索引，包括 `options->languages[-1]` 这样的负索引。键缺失或文档为 SQL NULL 时，存在条件返回 false。PostgreSQL 将路径段转义为 SQL 字面量，候选值和对象键分别绑定。

SQL Server 使用 `OPENJSON` 检查标量包含、键存在和长度。长度条件统计数组元素或对象成员，路径缺失或文档为 SQL NULL 时计数为零。成员名区分大小写，可用 `options->languages[0]` 这类路径检查数组位置。数据库兼容级别须为 130 或更高。

在 MySQL 和 MariaDB 上，`col("options->timezone")` 这类 JSON 路径表达式在值为 JSON `null` 或路径缺失时返回 SQL NULL。JSON 字符串 `"null"` 按文本读取。用 `.is_null()` 匹配这两种空值，用 `.json_has_key()` 检查路径是否存在。

### JSON 重叠 {#json-overlap}

`where_json_overlaps` 检查选中的 JSON 值是否与候选值共享元素或键值对。MySQL 使用 `JSON_OVERLAPS`。`where_json_doesnt_overlap` 对谓词取反，两者均有 `or_where` 变体。路径不存在或文档为 SQL NULL 时，MySQL 返回 SQL NULL，WHERE 会过滤该行，取反时也是如此。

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

候选值可以是 JSON 值，也可以是含可信 SQL 和独立绑定的 `Expression`。SQLite 对这些谓词返回不支持操作的错误。

## 排序、分组、限制和偏移

用 `order_by("id")` 升序排列，或用 `order_by(col("id").desc())` 降序排列。需要单独传入方向时使用 `order_by_column(column, direction)`。`reorder()` 清除已有排序。用 `group_by` 和 `having` 筛选分组。`limit` 和 `offset` 选取指定范围的行。`for_page(page, per_page)` 的页码从 1 开始。只指定偏移量时，构建器会为 SQLite 和 MySQL 添加各自方言中表示不限行数的值。分页时请指定能稳定确定行顺序的排序条件。

### 分组与筛选结果 {#grouping-expressions}

将列名或表达式传给 `group_by`。用 `having` 筛选分组结果，条件可用 `&` 和 `|` 组合。按列名、运算符和值筛选时使用 `having_column`。

`count()` 统计查询返回的行数或分组数，应用去重、联合查询、限制和偏移。它借用构建器，调用后可继续使用同一查询。要用 SQL 聚合统计非空评分，调用 `count_column("rating")`。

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

### 随机排序 {#random-ordering}

在 `order_by` 中传入 `random()` 可随机选取记录。查询会按数据库方言编译随机函数。MySQL 和 MariaDB 支持用 `in_random_order(Some(seed))` 指定种子。分页时请使用确定性的排序条件。

```rust
use openrust::database::{Db, query::random};

let sampled = Db::table("probe")?
    .use_write_connection()
    .where_null("marker")
    .order_by_column(random(), "asc")
    .value_untyped("id")
    .await?;
```

### 值范围与指定顺序 {#value-ranges-and-ordering}

用 `where_value_between(value, [lower, upper])` 将绑定值与每行的两个列边界比较，范围包含端点。取反用 `where_value_not_between`，两种形式都有 OR 变体。

`in_order_of` 让列出的值按指定顺序排在前面，可以传入数组、向量或其他值迭代器。用 `None` 指定 `NULL` 的位置。未列出的值排在最后，空列表保留已有排序。需要固定同档顺序时再加一项排序。传入声明式模型列时，列表值须与字段类型兼容。游标分页应使用普通的列排序。要跨数据库对 UNION 结果使用列表排序，请先把 UNION 包装成派生表。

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

#### 清除排序并按时间排列 {#reset-ordering-and-sort-by-recency}

`unordered()` 清除已有的排序子句及其绑定。`latest` 追加降序，`oldest` 追加升序。数据表查询接受列名和 SQL 表达式，模型查询还接受声明式模型列。

用 `let direction = input.direction.parse::<openrust::db::Direction>()?;` 解析请求参数，再调用 `.order_by(col("id").order(direction))`。声明式模型列也支持 `.order(direction)`。仅接受 `asc` 和 `desc`，不区分 ASCII 大小写。HTTP 处理器向上传递解析错误时返回 400。

```rust
use openrust::database::{query::{Builder, col}, raw};

pub fn sort_recent(query: Builder<'_>) -> Builder<'_> {
    query
        .unordered()
        .latest(raw!("coalesce(updated_at, created_at)"))
        .oldest(col("id"))
}
```

### 限制每组返回的行数 {#group-limit}

调用 `group_limit(count, column)` 限制分区列每个值对应的返回行数。用 `order_by` 决定每组保留哪些行。需要确定顺序时，加入唯一列作为同值排序条件。`offset` 在每组内跳过指定行数，分组限额为零时返回空结果。

查询构造器使用 `row_number()` 排名，返回的行隐藏内部排名列。需要对 UNION 结果分组限额时，先把 UNION 构造成派生表。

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

## 插入语句

`insert` 和 `insert_or_ignore` 借用构建器。传入单个 `Values`、数组或 `Vec<Values>` 时，返回影响行数（`u64`）。空批次返回零。每行的列集合必须相同，列顺序可以不同。传入借用的 `Record` 切片时，`insert` 仍返回布尔值。

自定义批次类型可以实现 `db::IntoRows`，在 `into_rows(self)` 中返回 `Vec<Values>`。查询构建器的 `insert`、`insert_or_ignore` 和 `upsert` 都接受同一种批次类型。同一批的每行使用相同的列，可以按不同顺序声明。`"i.stock"` 这类有限定名的插入赋值写入物理列 `stock`。

`insert_or_ignore` 使用驱动原生的忽略行为，并返回影响行数。`insert_using` 接收目标列和选择查询。`insert_get_id` 从同一次执行结果取得主键。

`insert_using(["id", "name"], source)` 按值接收来源查询，在目标连接执行 `INSERT ... SELECT`。空列清单表示按表的列顺序插入。目标列不能是通配符、表达式或 JSON 路径。原先传入可变借用来源的调用改用 `insert_using_mut`。`insert_using` 和 `upsert` 均借用目标构建器。

Eloquent 来源查询会保留全局作用域和选择条件的绑定参数。来源与目标位于同一个 MySQL 实例时，目标连接用自己的凭据读取来源数据库。

使用 `table("items as i")` 时，插入目标为物理表 `items`。`upsert` 更新表达式中的 `col("i.stock")` 引用已有行。SQLite、PostgreSQL、MySQL 和 MariaDB 的 `truncate()` 也作用于 `items`。SQL Server 的 `truncate()` 要求使用无别名的表名。

在 MySQL 和 MariaDB 中，`insert_get_id_untyped` 将 `i64` 范围内的生成 ID 返回为 `Value::Integer`，更大的 ID 使用 `Value::Unsigned`。连接和事务均采用这一规则。

### 生成的主键与插入行 {#insert-results}

`insert_get_id(values, "id")` 借用构建器，返回 `i64`。SQLite 和 PostgreSQL 返回指定列，MySQL 和 MariaDB 读取本次插入结果的自增 ID。原先传入 `Record` 并读取 `Value` 的调用改用 `insert_get_id_untyped(record)`。

在 PostgreSQL 上使用 `insert_get_id_for(record, "item_key")` 返回指定主键列。其他驱动沿用原生生成 ID 的方式。PostgreSQL 的 `insert_or_ignore` 和 `insert_or_ignore_using` 使用 `ON CONFLICT DO NOTHING`。SQL Server 对这两种忽略冲突写入返回不支持。

PostgreSQL 和 SQLite 上的 `insert_or_ignore_returning` 只返回新插入的行。指定返回列，并可指定要忽略冲突的唯一列。其他约束发生冲突时仍返回错误。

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

### Upsert

向 `upsert` 传入单条 `Values` 记录、数组或向量，再指定冲突列和冲突时要复制的列。PostgreSQL 和 SQLite 使用指定的冲突目标。MySQL 和 MariaDB 通过表上的唯一键判断冲突。返回值为驱动报告的受影响行数，MySQL 和 MariaDB 可能将每条发生变更的记录计为两行。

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

#### 在冲突表达式中引用待插入行 {#upsert-incoming-values}

把 `values!` 作为第三个参数即可计算冲突行的新值。`excluded("stock")` 引用待插入行中的值。现有行的列应加上表名，以区分两者。没有冲突时按插入值和表默认值写入。

至少传入一个冲突列和一项更新赋值。同一批次的记录必须提供相同的列。没有记录时，可以传入空的 `Vec<Values>` 提前返回。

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

#### 冲突时赋值 {#upsert-conflict-assignments}

使用 `Values` 行时，SQLite、PostgreSQL、MySQL 和 MariaDB 的冲突赋值支持更新 JSON 路径。同一列的路径按声明顺序写入，例如先设置 `settings->flags`，再写入 `settings->flags->enabled`。使用 `excluded(...)` 读取待插入行的值。

传入借用的 `Record` 切片时，`upsert` 接受 `None` 以复制所有已提供的列，或接受 `Some(&[...])` 以复制指定列。也可以用 `upsert_with` 为这种记录格式指定冲突赋值。`UpsertUpdate::FromInsert` 复制待插入记录里的指定列，`UpsertUpdate::Value` 绑定固定值，`UpsertUpdate::Expression` 接收可信 SQL 和独立绑定。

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

## 更新语句

`update` 返回影响行数。`update_or_insert(attributes, values)` 接收两个 `Values`，从写库查找匹配行。命中时更新全部匹配行，若 `values` 为空则跳过更新。未命中时合并字段插入，同名字段以 `values` 为准。通过 `transaction.table(...)` 调用时，查询和写入都在该事务中执行。需要单条原子语句时使用 `upsert`。原先使用 `Record` 并返回布尔值的单行调用改用 `update_or_insert_untyped`。

PostgreSQL 的联结或限额更新和删除通过 `ctid` 子查询选出目标行。

### MySQL 与 MariaDB 的影响行数 {#mysql-affected-rows}

MySQL 和 MariaDB 的更新返回实际修改的行数。把匹配行更新为原值时返回 `0`。upsert 插入新行时返回 `1`，修改重复行时返回 `2`，重复行未变化时返回 `0`。在连接配置中设置 `"found_rows": true` 可改为统计匹配行。

### 更新表达式与标量子查询 {#update-expressions}

使用 `update_with` 混合绑定值、可信 SQL `Expression` 和 `UpdateValue::Subquery` 赋值。通过目标构造器的 `subquery` 创建关联子查询，数据库对每条匹配记录求值，并按自身规则处理空结果或多行结果。MySQL、MariaDB 和 PostgreSQL 的 JSON 路径支持表达式。SQLite 合并补丁接收字面值。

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

### PostgreSQL 联结来源更新 {#postgresql-update-from}

在 PostgreSQL 上调用 `update_from`，根据联结来源更新目标表。PostgreSQL 在 `FROM` 中列出来源，并将联结条件接在 `WHERE` 的查询条件之后。这种写法会忽略排序、限额和偏移。绑定普通值可使用 `Record`。需要混合绑定值和可信 SQL 表达式时使用 `ValueOperand`。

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

`update`、`increment`、`decrement`、`delete` 和 `truncate` 借用构建器。`update` 接收非空 `Values` 或 `Record`。可用 `increment("stock", 2)` 增加库存，或用 `decrement("stock", col("reserved"))` 扣除预留量。需要同时更新其他字段时，将三参数调用迁至 `increment_with` 或 `decrement_with`。事务回滚后，无法再执行该事务中创建的待处理写入。

### SQL Server 联结与限额写入 {#sql-server-bounded-writes}

联结更新和删除使用 `FROM` 指定目标表或其别名。无联结时，正数限额使用 `TOP`。有排序时，SQL Server 通过带排序的 `TOP` 子查询确定目标行。带联结或正数偏移的写入会忽略限额，限额为零也会省略 `TOP`。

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

### 更新 JSON 列 {#updating-json-columns}

向 `update` 传入形如 `options->preferences->enabled` 的键。MySQL 使用 `JSON_SET`，支持数组下标。SQLite 使用合并补丁，值为 null 的成员会删除对应键。

PostgreSQL 对 `json` 和 `jsonb` 列使用 `jsonb_set`，路径段和新的 JSON 值分别绑定。对象键用箭头分隔，数组索引用方括号，支持负索引。路径段内的点属于键名。同一列的多个路径按记录的键顺序在一个赋值中应用。JSON null 会写入成员。缺失的中间对象保持原状，SQL NULL 文档仍为 SQL NULL。

在 SQL Server 上，向 `update` 传入 JSON 路径会在执行 SQL 前返回不支持操作的错误。仍可传入列名和 `Value::Json` 值来替换整份文档。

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

## 删除语句

设置条件后调用 `delete()` 返回影响行数。未设置条件时，删除作用于整张表。`truncate()` 清空表并重置自增主键。SQLite 在同一事务中先删除数据并运行删除触发器，再重置序列。MySQL 的该语句会隐式提交，请在事务外运行。

查询使用筛选、联结、分组、`having`、排序、条数限制、偏移量或联合时，`truncate()` 会返回错误。删除匹配行请使用 `delete()`。

### PostgreSQL 清空表 {#postgresql-truncate}

PostgreSQL 默认使用 `TRUNCATE … RESTART IDENTITY CASCADE`，清空目标表及通过外键引用它的表，并重置这些表拥有的序列。在 PostgreSQL 连接中将 `cascade_on_truncate` 设为 `false` 时，若有其他表引用目标表，PostgreSQL 会拒绝清空。通过事务句柄执行时，回滚会恢复数据及序列。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn reset_events(connection: &Connection) -> DatabaseResult<()> {
    connection.table("event_archive").truncate().await
}
```

### SQL Server 清空表 {#sql-server-truncate}

SQL Server 执行原生 `TRUNCATE TABLE`，重置标识列起始值。若目标表被其他表的外键引用，数据库会拒绝清空。通过事务句柄执行时，回滚会恢复数据和标识列状态。

## 悲观锁

在事务内使用 `lock_for_update` 或 `shared_lock`。`lock(true)` 和 `lock(false)` 对应相同的模式。加锁查询使用写连接。SQLite 采用自身的事务锁定方式，省略行锁子句。

在 PostgreSQL 和 MySQL 上，加锁查询的 `count`、`max` 等聚合会将读取行的锁持有到事务结束。PostgreSQL 会拒绝与 `GROUP BY`、`DISTINCT` 或 `HAVING` 同用的行锁。在 PostgreSQL 上需要这些操作时，可先锁定底层数据行，再执行聚合。

用 `skip_locked()` 跳过已锁定的行，或用 `no_wait()` 在锁冲突时立即报错。两者默认使用更新锁。需要共享锁时先调用 `shared_lock()`。SQLite 省略行锁。自定义锁子句不能追加等待策略，联合查询结果不能加行锁。

MySQL 和 PostgreSQL 的类型化聚合会对读取的行应用锁。行数限制或 `skip_locked()` 决定哪些行参与聚合。

### 原生锁定子句 {#native-locking-clauses}

可向 `lock` 传入应用定义的 SQL 子句。MySQL 和 PostgreSQL 可用 `FOR UPDATE SKIP LOCKED`，SQL Server 可用 `WITH (UPDLOCK, ROWLOCK, READPAST)`。SQL Server 同时使用 `force_index` 时，自定义锁必须写成 `WITH (...)` 列表。请勿将请求输入拼入子句。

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

## 执行回调与 SQL 展开

`before_query` 返回修改后的 Builder。执行回调的构建器在成功后清除回调，失败时保留供重试。`after_query` 接收并返回 `Vec<Row>`，空集合表示空结果。`to_sql` 在构建器副本上执行查询回调。`to_raw_sql` 借用 `&mut self` 执行回调并展开绑定供调试。嵌入子查询时传入 `&mut Builder`，让子查询消耗待执行的回调。

```rust
let mut query = connection.table("users")
    .before_query(|query| Ok(query.r#where("active", "=", true)));
let sql = query.to_raw_sql()?;
let rows = query.after_query(|rows| Ok(rows)).get_rows().await?;
```

## 将构建器转换为驱动查询 {#compiled-select-query}

调用 `into_query()` 消费构建器，并以 `Query` 执行其中的 `SELECT`。模型构建器会在转换前应用全局作用域和默认关联计数。转换时会解析连接、应用 `before_query` 并编译 SQL 和绑定参数。返回的查询在执行时报告错误。由事务构建的查询会借用该事务，直到查询被消费。

托管查询和 `FromRow` 共用 `Row`。用 `try_get::<T>("name")` 或 `try_get::<T>(0usize)` 解码单列，用 `Option<T>` 读取 SQL `NULL`。`column_names()` 保留原列顺序和重复名称。用 `columns()?` 读取全部列值。任一列无法解码时，`columns()` 返回该错误。

转换后的查询携带构建器的参数。原始 SQL 子句中尚未绑定的占位符可用 `bind` 补齐。可用 `select`、`select_as` 或 `cursor` 读取原生结果，用 `use_write_connection` 将读取发往写连接。转换支持 SQLite、PostgreSQL、MySQL 和 MariaDB。SQL Server 使用构建器的 `get_rows` 或 `cursor_rows`。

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

## 绑定类别 {#binding-categories}

用 `let sql = query.to_sql()?;` 一次编译并预览表查询或模型查询。`sql.text()` 使用当前连接的占位符，例如 PostgreSQL 的 `$1` 或 SQL Server 的 `@P1`。`sql.bindings()` 按占位符顺序返回绑定值。调试输出只显示 SQL 和绑定数量。预览借用构建器，并在副本上执行查询回调。

`get_raw_bindings()` 按顺序返回 `select`、`from`、`join`、`where`、`group_by`、`having`、`order`、`union`、`unionOrder` 九类绑定。`set_bindings(values, kind)` 替换一类，`add_binding(value_or_values, kind)` 追加单值或一组值。类别传 `None` 默认使用 `where`，也可传 `Some("join")`；未知类别返回错误。这些方法通过 `Result` 消费并返回查询构建器。

```rust
let query = connection.table("users")
    .where_raw("id > ? and id < ?", Vec::new())
    .add_binding([1_i64, 10], None)?
    .set_bindings(vec![2.into(), 9.into()], None)?
    .r#where("active", "=", true);
let bindings = query.get_raw_bindings()?;
assert_eq!(bindings["where"], vec![2.into(), 9.into(), true.into()]);
```

手动替换后，新条件仍在已有绑定后追加参数。`select` 清空投影绑定，`reorder` 同时清空普通与联合排序绑定。`merge_bindings(&other)` 按类别追加绑定，不复制 SQL，须确保 SQL 中有对应占位符。所有类型化值始终使用参数绑定，包括包含 SQL 文本的值。`get_bindings()` 返回编译后实际执行的参数；分组限量查询会将排序参数移至窗口投影，并追加绑定的数值限额。`get_raw_bindings()` 则保留原始逻辑类别。

## 补充查询条件 {#additional-query-conditions}

`from_raw(sql, bindings)` 设置可信 SQL 来源。`join_where`、`left_join_where`、`right_join_where` 将连接列与绑定值比较。原始 SQL 由应用代码提供，用户输入通过绑定传入。

`where_binary`、`where_not_binary` 及其 `or` 变体使用 MySQL 二进制比较，其他驱动返回不支持错误。四种 `where_integer_in_raw` / `where_integer_not_in_raw` 变体接收 `Vec<i64>`；正向空集不匹配任何行，反向空集匹配全部行。`where_row_values` 和 `or_where_row_values` 返回 `Result`，列和值数量不一致或运算符非法时立即报错，所有值均通过绑定传入。

`having_null` / `having_not_null` 及其 `or` 变体接收列切片。`having_between` / `having_not_between` 及其 `or` 变体接收两个边界值。`having_nested` 和 `or_having_nested` 的回调接收查询构造器，返回的 HAVING 条件合并为一组；空回调不添加条件。

`in_random_order(None)` 使用驱动的随机函数，`Some(seed)` 为 MySQL 指定种子。`reorder()` 同时清除 union 排序，`reorder_desc(column)` 重新按指定列降序。`for_page_before_id(per_page, last_id, column)` 与 `for_page_after_id` 替换该列的排序并保留其他排序；`last_id` 传 `None` 时只过滤空 ID，不添加 ID 边界。

`raw_value(expression, bindings)` 追加原始投影，取首行首列；没有结果返回 `Value::Null`，既有投影仍优先。PostgreSQL 可将无类型的参数投影推断为文本，因此 `select ?` 可能返回 `Value::Text`；需要指定结果类型时显式使用 SQL 类型转换。

`exists_or` 和 `doesnt_exist_or` 接收返回 `DatabaseResult<T>` 的惰性异步回调。条件成立返回 `query::ExistsOr::Satisfied`，否则执行回调并返回 `Callback(T)`。查询失败不调用回调，回调错误继续向上传播。

用 `sole::<T>().await` 要求查询恰好解码一行，需要框架 `Row` 时使用 `sole_row().await`。 `sole_value("label").await` 返回该行选取的第一个值，已有投影保留列顺序。查无记录返回 `RecordNotFound`，至少两行返回 `MultipleRecordsFound`。

用 `find_or(id, callback).await` 在主键查询无记录时执行异步回调。通过 `FindOr::Found(row)` 和 `FindOr::Callback(value)` 分别读取记录或回调值。查询和回调错误会返回给调用方。

`implode("label", "|").await` 按查询结果顺序拼接指定列。空值占一个空字段，传入空分隔符可直接连接各值。
