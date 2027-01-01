# 查詢建構器

## 執行資料庫查詢

在應用程式生命週期內使用 `Db::table("users")?`，或對具名連線呼叫 `connection.table("users")`。交易內使用 `transaction.table("users")`，讓查詢繼續使用同一條寫庫實體連線。查詢執行方法為非同步，傳回 `Result`。

`get::<T>()` 將所有符合的資料列解碼為 `Vec<T>`。`first::<T>()` 將第一筆結果解碼為 `Option<T>`，`find::<T>(id)` 依 `id` 欄位查找。這些方法在呼叫時擷取查詢與連線，等待執行時仍可重複使用建構器。需要框架 `Row` 或結果回呼時，使用 `get_rows`、`first_row` 或 `find_row`。明確借用交易的查詢可用這些資料列方法、`sole_row` 或 `into_query()` 在目前的交易連線上讀取。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn latest_report_ids(db: &Connection) -> DatabaseResult<(Vec<i64>, Option<i64>)> {
    let reports = db.table("reports").select(["id"]).order_by_desc("id");
    let latest = reports.first::<i64>();
    Ok((reports.get::<i64>().await?, latest.await?))
}
```

`value::<T>(column)` 解碼第一筆符合資料列的指定欄位，沒有符合資料列或該欄位為 SQL `NULL` 時傳回 `None`。`pluck::<T>(column)` 依查詢順序讀取該欄位，用 `pluck::<Option<T>>(column)` 保留空值。已選取的欄位和別名會保留。需要框架值、結果回呼或明確借用交易時，使用 `value_untyped` 或 `pluck_values`。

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

用 `exists` 或 `doesnt_exist` 判斷是否存在符合的資料列。設定讀取副本時，可用 `use_write_connection()` 將這次讀取送往寫入連線。既有的 `use_write_pdo()` 行為相同。

### 條件子句 {#conditional-clauses}

用 `scope` 套用可重複使用的查詢子句。`when` 只在條件為真時呼叫閉包。`when_some` 只在選用值為 `Some` 時呼叫閉包，並傳入其中的值。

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

### 彙總

`count()` 傳回無號整數。`min::<T>`、`max::<T>` 和 `sum::<T>` 將結果解碼為 `Option<T>`，`avg` 傳回 `Option<f64>`。這四個方法借用建構器，沒有非空輸入時傳回 `None`。需要原有 `Value` 結果時，改用 `min_untyped`、`max_untyped`、`sum_untyped` 或 `avg_untyped`。只有 `sum_untyped` 會將空集合的總和轉為零。

在未分組的查詢中使用 `min`、`max`、`sum` 和 `avg`。對於分組查詢，`count()` 統計經過 `having` 和分頁後保留的分組。若要讀取各分類的最高庫存，可依 `category_id` 分組，選取 `col("stock").max().alias("top_stock")`，再用 `get` 讀取各組結果。

Eloquent 彙總遵循全域作用域。即使只選取一個欄位，`distinct()` 也會保留模型欄位，因此欄位值相同的兩個不同模型仍按兩列計算。統計非空評分請用 `count_column("rating")`。

對沒有外層聯結的 `db::union` 或 `db::union_all` 做彙總時，可用 `b.id` 等限定欄名參照後續分支。建構器按欄位位置對應至首分支的輸出名稱（含別名），再執行排序與筆數限制。`count()` 統計聯集查詢的分頁結果時使用相同的欄位對應。

#### 彙總投影 {#aggregate-projections}

用 `col` 在同一次查詢中選取多個彙總值，再用 `alias` 命名結果欄位。`count_distinct` 統計不同的非空值，`col("*").count()` 統計資料列數。結果資料列保留驅動程式傳回的 SQL 值，包括空集合加總時的 `NULL`。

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

## 串流讀取結果 {#streaming-results}

用 `fetch_using(|row| ...)` 將框架資料列轉換成應用程式型別，再在映射查詢上呼叫 `get`、`first`、`sole` 或 `cursor`。閉包傳回 `DatabaseResult`，游標在讀取每一列時執行轉換。

呼叫 `cursor::<T>()` 逐列解碼。建立游標時擷取查詢和連線，首次輪詢時執行查詢，遇到第一個查詢或解碼錯誤後結束。需要框架資料列或建構器結果回呼時用 `cursor_rows()`。捨棄一般連線上的游標會釋放連線租約。

```rust
use openrust::database::{Connection, DatabaseResult};
use openrust::stream::TryStreamExt as _;

pub async fn first_streamed_id(db: &Connection) -> DatabaseResult<Option<i64>> {
    let mut rows = db.table("reports").select(["id"]).order_by("id").cursor::<i64>();
    rows.try_next().await
}
```

明確借用交易的查詢可用 `cursor_rows()` 或 `into_query().cursor_as::<T>()`。先讀完游標，再執行下一條陳述式或提交。陳述式尚未執行完畢時捨棄游標會中斷交易，捨棄該交易會回滾。

### 分批讀取結果 {#chunking-results}

在已排序的查詢上呼叫 `chunk::<T>(size)`。讀取串流的下一頁時，才查詢並解碼一個非空批次。偏移量跳過開頭的列，限制控制總列數。如果處理過程會改變哪些列符合查詢條件，請依鍵分批。

用 `chunk_by_id::<T>(size, key)` 逐批讀取，或用 `lazy_by_id::<T>(size, key)` 逐列讀取。投影須包含唯一且非空的整數鍵。傳欄位名稱依升序，傳 `col("id").desc()` 依降序。依鍵分批會取代原排序，偏移量只用於首批。用 `from_sub` 包裝聯集查詢，可讓邊界條件套用到所有分支。查詢回呼加入的聯集也需包裝。聯結中有同名欄位時，傳入 `orders.id` 等限定鍵，並明確選取此欄位，或透過 `orders.*` 選取。其他投影可包含原始 SQL 運算式和別名。

聯結欄位使用相同的輸出別名時，限定鍵在投影中的位置決定下一批的起點。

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

資料表查詢和模型查詢的型別化串流會在輪詢時回報資料庫或解碼錯誤，隨後結束。SQLite、PostgreSQL、MySQL 和 MariaDB 的原生驅動程式均支援串流查詢。丟棄串流會停止後續查詢。

使用非同步回呼時，可呼叫 `chunk_with(count, callback)`、`chunk_by_id_with(count, callback, column, alias)` 或 `chunk_by_id_desc`。回呼頁碼從 1 開始，回傳 `Ok(false)` 會停止。`each` 和 `each_by_id` 逐列處理。`lazy`、`lazy_by_id_column` 和 `lazy_by_id_desc` 串流回傳一般列或裝配完成的模型。`chunk_map` 非同步映射各列並回傳一個集合。

偏移分批採用 `before_query` 回呼後的排序、偏移量和總列數上限。模型的 `chunk_with` 和 `lazy` 在查詢仍無排序時使用主鍵排序。

## SELECT 陳述式

用 `select` 指定傳回欄位，用 `add_select` 附加欄位。欄名支援 `as` 別名。`distinct()` 去除重複資料列。語法編譯器引用識別字並套用連線的資料表前綴。用 `select_raw` 或 `Db::raw` 明確傳入受信任的運算式。值個別繫結，識別字從應用程式預先定義的名稱中選擇。

在 Query Builder 或 Eloquent 查詢上用 `select_expression(expression, alias)` 附加帶繫結值的受信任運算式，別名依資料庫方言引用。

`exists()` 和 `doesnt_exist()` 只借用查詢。檢查後可繼續使用同一個建構器計數或讀取記錄，交易內也一樣。存在性檢查在查詢回呼執行後移除排序及其繫結參數，分組限額和資料列鎖需要排序時予以保留。原建構器保留其排序和繫結參數。

`tx.table(...)` 上的型別化 `get`、`first`、`sole`、`find`、`cursor`、`value` 和 `pluck` 使用目前交易。請在提交或回復前完成讀取。交易結束後，延遲執行的讀取不會改用連線池。

分批與分頁讀取也使用目前交易，包括總數查詢和欄位名稱探測。請在交易結束前讀完所需頁面。

`timeout(Some(1))` 為 MySQL 唯讀查詢設定一秒伺服器時限，支援 `exists()` 和 `UNION`。傳入 `None` 恢復伺服器預設值。此提示僅在 MySQL 生效。

### 混用欄名與運算式 {#mixed-select-lists}

`select` 和 `add_select` 接受最多 12 項的元組，可在同一個投影中混用欄名和運算式。相同型別的投影項目可透過陣列、向量、借用切片或迭代器傳入。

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

同一查詢以最後設定的索引提示為準。MySQL 和 MariaDB 支援 `use_index`、`force_index` 及 `ignore_index`，可指定單一名稱或以逗號分隔的多個名稱。SQL Server 的 `force_index` 接收單一索引，並與同表的資料列鎖定提示合併。SQLite 的 `force_index` 對單一非 `PRIMARY` 索引生效。SQL Server 與 SQLite 忽略其餘兩種方法。PostgreSQL 忽略這三種提示。請使用應用程式定義的索引名稱。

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

### 原始 SQL 運算式 {#raw-expressions}

用 `database::raw!` 建立投影、篩選、排序或更新中的 SQL 片段。用 `{value}` 繫結單一值，用 `{...values}` 繫結非空清單。用 `alias` 為投影運算式命名。可用 `&`、`|` 和 `!` 組合原始篩選條件。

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

對包含 PostgreSQL `?` 等原生運算子的可信 SQL，傳入 `sqlx::AssertSqlSafe`。Schema 預設值接受無繫結參數的原始運算式。完整 SQL 陳述式請參閱 [SQL 範本](./getting-started.md#sql-templates)。

## 聯結

### 來源與 ON 條件 {#structured-joins}

向 `join`、`left_join`、`right_join` 或 `cross_join` 傳入資料表名稱，或用 `Db::sub(query, alias)` 建立的衍生來源。資料表名稱可以包含別名。交叉聯結只接收來源，其餘聯結接收 ON 條件。使用 `col("left.id").eq(col("right.id"))` 比較欄位，使用 `&` 和 `|` 組合條件。同一個衍生來源也可以傳給 `Db::table`、`Connection::table` 或 `Transaction::table`。

明確傳入兩個欄位名稱和比較運算子時使用 `join_columns`。`join_with` 也接受建立 ON 條件的閉包。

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

### 交叉聯結與固定順序聯結 {#cross-and-straight-joins}

使用 `cross_join(Db::sub(query, alias))` 將每一筆外層資料與衍生查詢的每一筆資料配對。MySQL 和 MariaDB 的 `straight_join` 維持左側來源先於右側來源。使用 `straight_join_where` 在聯結條件中繫結值，`straight_join_with` 接收閉包，`straight_join_sub` 接收衍生查詢。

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

### 關聯子查詢聯結 {#lateral-joins}

PostgreSQL、MySQL 8.0.14+ 與 SQL Server 支援 `join_lateral` 和 `left_join_lateral`。在子查詢中以 `where_column` 參照外層欄位。左聯結保留未配對的外層資料列，右側欄位傳回 null。PostgreSQL 與 MySQL 使用 `JOIN LATERAL`，SQL Server 使用 `CROSS APPLY` 或 `OUTER APPLY`。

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

呼叫 `union(&other)?` 去除重複資料列，或用 `union_all(&other)?` 保留重複資料列。合併前設定的排序或資料列數限制套用到第一個查詢，合併後設定的套用到合併結果。

`openrust::db::table` 建立查詢時不會立即解析預設連線。用 `db::union([left, right])` 去除重複資料列，或用 `db::union_all([left, right])` 保留重複資料列。兩者都接受資料表查詢或同一模型的查詢。空輸入在預覽或執行時傳回錯誤；原有 `Db` 門面仍在收到空輸入時立即傳回錯誤。

### 組合子查詢 {#composing-subqueries}

使用 `from_sub` 讀取衍生資料表。`join_sub`、`where_exists`、`where_in_sub` 和 `union_all` 也接受另一個查詢建構器。外層陳述式會編譯這些子查詢，並依 SQL 子句順序傳入繫結值。內層 SQL 的編譯錯誤可能在呼叫外層查詢的 `to_sql()` 或執行時回傳。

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

Rust 中 `where` 是關鍵字，使用 `r#where(column, operator, value)` 對應 `where`。`or_where` 用 OR 連接條件，用 `where_nested` 加上括號分組，用 `where_not` 否定分組。可用 `where_null`、`where_not_null`、`where_in`、`where_not_in`、`where_between` 或 `where_column` 表達對應比較。空 IN 不符合任何資料列，空 NOT IN 符合所有資料列。

`merge_wheres(&other)` 按原順序附加另一個 Query Builder 的 WHERE 條件及繫結，並保留原有的 AND 和 OR 優先順序。

Query 和 Eloquent 構造器均可用 `dynamic_where("whereFirstNameOrOrderNumber", vec!["Ada".into(), 7.into()])?` 從以 `where` 開頭的駝峰式名稱產生等值條件。`And` 和 `Or` 保留 SQL 優先順序，空值產生 `IS NULL`。

`where_like` 接受區分大小寫參數。`where_date` 和 `where_time` 分別接受 `jiff::civil::Date` 和 `jiff::civil::Time`。用 `to_sql()` 的傳回值檢視 SQL 及依執行順序排列的參數。Eloquent 查詢同樣支援這些日期和時間條件，包括 `or_where_*` 變體。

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

### 文字模式比對 {#text-patterns}

用 `like` 比對 SQL 模式。`%` 比對任意長度的文字，`_` 比對一個字元。傳入字串會繫結模式，傳入 `col` 則從另一欄讀取模式。PostgreSQL 使用 `ILIKE`，MySQL 和 MariaDB 遵循運算式的定序，SQLite 預設的 `LIKE` 只忽略 ASCII 字母的大小寫。

用 `like_case_sensitive` 區分大小寫。SQLite 將它編譯為 `GLOB`，模式只接受繫結文字或 `NULL`。用 `starts_with`、`ends_with` 或 `contains` 搜尋字面文字。這些方法會跳脫 `%`、`_` 和反斜線，並沿用 `like` 的大小寫規則。宣告式文字欄位也提供這五種方法，包括可為空的文字欄位和文字 Newtype。用 `!` 將條件取反。比對值為 `NULL` 的列在比對和取反時都會被篩除。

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

### 日期與時間運算式 {#date-and-time-expressions}

用 `date`、`time`、`year`、`month` 和 `day` 進行投影、篩選、排序或分組。`year`、`month` 和 `day` 傳回整數。比對日期或時間部分時，可以繫結 `civil::Date` 或 `civil::Time`。宣告式日期和時間欄位提供對應方法。

`is_past`、`is_future`、`is_today`、`is_before_today` 和 `is_after_today` 在建構條件時讀取應用程式的 UTC 時鐘，須在應用程式作用域內呼叫。可為空和不可為空的宣告式時間戳記欄位均提供這些方法。用 `!` 將條件取反，SQL `NULL` 在兩種情況下都會被篩除。按 UTC 日期查詢帶時區的欄位時，資料庫工作階段應使用 UTC。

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

## 進階 WHERE 子句

用 `where_exists`、`where_not_exists`、`where_in_sub` 或 `where_sub` 引入子查詢。`select_sub` 加入純量投影，`from_sub` 從衍生資料表讀取。交易內用外層建構器的 `subquery` 建立子查詢，整條陳述式透過外層交易連線執行。

### 在投影與排序中使用純量子查詢 {#scalar-subqueries}

對傳回單一值的查詢呼叫 `alias`，即可在 `select` 或 `add_select` 中將它當成具名欄位。尚未明確選欄時，`add_select` 加入純量子查詢也會讀取查詢來源的全部欄位。對內層查詢呼叫 `asc` 或 `desc`，可依其結果排序。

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

### 在條件中使用值與查詢 {#query-value-expressions}

用 `expr` 或 `Db::expr` 將繫結值、受信任運算式或傳回單一值的查詢放在條件左側。比較方法的右側也可直接傳入純量查詢。當作值傳入的字串會繫結為參數。用 `col` 依欄名參照資料庫欄位。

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

### 成員條件 {#query-membership-conditions}

`is_in` 與 `is_not_in` 接受值迭代器或傳回一欄的查詢。空列表傳給 `is_in` 時不會比對任何資料列，傳給 `is_not_in` 時會比對全部資料列。非空列表與子查詢遵循 SQL 的 `NULL` 規則。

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

### 組合條件與檢查子查詢是否有結果 {#composable-existence-conditions}

`exists(query)` 檢查子查詢是否至少傳回一列。用 `!exists(query)` 比對沒有結果的情況。`all` 與 `any` 分別用 AND 和 OR 組合條件，並略過 `None`。沒有條件時，`all` 比對全部資料列，`any` 不會比對任何資料列。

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

### MySQL 跨資料庫子查詢 {#mysql-cross-schema-subqueries}

兩個 MySQL 連線設定的服務端點一致時，可以組合它們的查詢建構器。框架會為子查詢尚未限定的主資料表加上資料庫名稱，並保留已指定資料庫名稱的資料表。額外的 JOIN 資料表或預先建構的衍生查詢需明確指定資料庫名稱。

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

MySQL 使用外層連線的權限執行整個陳述式。外層連線的帳號需要有權存取引用的資料表。

### 全文檢索運算式 {#full-text-search-expressions}

將可迭代的欄位和搜尋詞傳給 `query::search`。將回傳的運算式傳給 `filter` 可篩選相符的資料列，傳給 `order_by` 可按相關程度遞減排序。使用 `relevance()` 可以選取相關性分數或明確指定排序方向。檢索運算式可以透過 `&`、`|` 和 `!` 組合。

預設使用自然語言檢索。PostgreSQL 支援 `phrase()`、`websearch()` 和 `language(...)`，預設語言為英語。MySQL 和 MariaDB 支援 `boolean()` 和 `expanded()`，使用與查詢欄位相符的 `FULLTEXT` 索引。其他驅動程式會回傳不支援該操作的錯誤。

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

對於 PostgreSQL 文字欄位，查詢和 Schema 建構器建立的 GIN 索引使用相同的文字向量運算式。`NULL` 文字視為空字串，查詢和索引的語言與欄位順序應相同。如果較早的 OpenRust 建置建立的文字 GIN 索引運算式缺少 `coalesce`，請重新建立該索引。查詢現有的 `tsvector` 欄位時，可使用 `where_full_text_with`，並在 `FullTextOptions::Postgres` 中設定 `vector: true`。

對於搜尋框中的文字，MySQL 和 MariaDB 使用預設模式，PostgreSQL 使用 `websearch()`。MySQL 和 MariaDB 的 `boolean()` 適合應用程式自行建構的查詢，因為 `C++` 等輸入中的標點符號可能引發語法錯誤。

### 向量相似度子句 {#vector-similarity-clauses}

向量查詢使用 PostgreSQL 的 `pgvector` 擴充功能或 MariaDB 11.7 及以上版本的餘弦距離。啟用 PostgreSQL 擴充功能、宣告欄位和索引的方法見[向量欄位](./migrations.md#vector-columns)。

在型別化 SQL 中直接繫結 `Vector`。MariaDB 原生驅動程式以小端序封裝並傳送 `f32` 分量。向量不可為空，且所有分量必須是有限數。SQLite 和 MySQL 不接受型別化向量參數，包括 `None::<Vector>`。

在 PostgreSQL 上，請將安裝 `vector` 擴充套件的結構描述加入連線的搜尋路徑。即使 SQL 沒有指定目標欄位或明確的型別轉換，`Vector` 和 `None::<Vector>` 也會以 `vector` 型別繫結。

#### 向量運算式 {#vector-expressions}

在 `Values` 中使用 `vector(&[f32])` 寫入嵌入。讀取時將結果解碼為 `Vector`，可為空的欄位使用 `Option<Vector>`。在支援向量的驅動上，也可以透過 `database::query!` 繫結 `Vector` 參數。

可在投影、條件或排序中使用 `cosine_distance`。宣告為 `Vector` 的欄位也提供該方法。依距離運算式遞增或遞減排序時，距離為 `NULL` 的列均放在最後。`similar_to` 按最低餘弦相似度篩選，並將最相近的記錄排在前面。相似度範圍為 `-1` 到 `1`，嵌入維度須與欄位一致。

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

#### 向量查詢子句

`where_vector_similar_to` 接收數值向量、0 到 1 的最低相似度，以及是否將最相似的資料列排在前面的旗標。傳入 `false` 可自訂排序。相似度 1 符合方向相同的向量。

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

可單獨使用 `select_vector_distance`、`where_vector_distance_less_than`、`or_where_vector_distance_less_than` 和 `order_by_vector_distance`。距離篩選包含等於上限的結果。查詢 PostgreSQL 向量欄位時，結果以文字表示向量。MariaDB 回傳向量的位元組值。

Eloquent 建構器提供相同的向量方法。可在 `where_nested` 中將距離述詞與其他條件分組。Eloquent 全域作用域約束整個群組，包括每個 `or_where_vector_distance_less_than` 分支。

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

#### 文字嵌入 {#text-embeddings}

在應用程式容器中註冊 `Embeddings`。內建的 `HttpEmbeddingProvider` 接受相容 OpenAI 嵌入協定的完整端點 URL、模型、權杖和選用維度。請從受信任的應用程式設定讀取這些值。其他服務可實作 `EmbeddingProvider`，再透過 `Embeddings::new` 註冊。

```rust
use std::sync::Arc;
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::query::embeddings::{Embeddings, HttpEmbeddingProvider},
};

let provider = HttpEmbeddingProvider::new(&endpoint, model, token, Some(1536))?;
app.container().instance(Arc::new(Embeddings::new(provider)))?;
```

Query Builder 和 Eloquent 中帶 `Text` 後綴的方法會先非同步產生向量，再組裝 SQL 子句。數值向量方法維持同步。快取未命中時，查詢文字會傳送給設定的 Provider。成功結果依 Provider 識別與文字在應用程式預設快取中保存 30 天。內建識別包含端點、模型、憑證及維度。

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

用 `where_json_contains` 和 `where_json_doesnt_contain` 判斷 JSON 是否包含指定值，用 `where_json_contains_key` 和 `where_json_doesnt_contain_key` 檢查路徑是否存在，用 `where_json_length` 比較長度。用 `->` 分隔路徑段，也可附加 `groups[0]` 這樣的索引。每個方法都有 `or_where` 變體。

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

MySQL 和 PostgreSQL 支援純量、陣列及物件候選值。SQLite 的包含條件接受純量。值為 JSON null 的鍵仍存在。PostgreSQL 對 `json` 和 `jsonb` 欄位使用原生 JSONB 包含運算，並用 `jsonb_array_length` 檢查所選陣列的長度。鍵存在條件支援物件鍵和陣列索引，包括 `options->languages[-1]` 這樣的負索引。鍵不存在或文件為 SQL NULL 時，存在條件會傳回 false。PostgreSQL 將路徑區段跳脫為 SQL 常值，候選值和物件鍵分開繫結。

SQL Server 使用 `OPENJSON` 檢查純量包含、鍵存在和長度。長度條件會計算陣列元素或物件成員，路徑不存在或文件為 SQL NULL 時，計數為零。成員名稱區分大小寫，可用 `options->languages[0]` 這類路徑檢查陣列位置。資料庫相容性層級須為 130 或更高。

在 MySQL 和 MariaDB 上，`col("options->timezone")` 這類 JSON 路徑運算式在值為 JSON `null` 或路徑缺失時會傳回 SQL NULL。JSON 字串 `"null"` 按文字讀取。使用 `.is_null()` 比對這兩種空值，使用 `.json_has_key()` 檢查路徑是否存在。

### JSON 重疊 {#json-overlap}

`where_json_overlaps` 檢查所選 JSON 值是否與候選值共享元素或鍵值對。MySQL 使用 `JSON_OVERLAPS`。`where_json_doesnt_overlap` 將述詞取反，兩者均有 `or_where` 變體。路徑不存在或文件為 SQL NULL 時，MySQL 傳回 SQL NULL，WHERE 會篩除該列，取反時亦然。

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

候選值可以是 JSON 值，也可以是含可信 SQL 和獨立繫結的 `Expression`。SQLite 對這些述詞傳回不支援操作的錯誤。

## 排序、分組、限制和位移

用 `order_by("id")` 遞增排列，或用 `order_by(col("id").desc())` 遞減排列。需要分開傳入方向時使用 `order_by_column(column, direction)`。`reorder()` 清除現有排序。用 `group_by` 和 `having` 篩選分組。`limit` 和 `offset` 選取指定範圍的資料列。`for_page(page, per_page)` 的頁碼從 1 開始。只指定偏移量時，構建器會為 SQLite 和 MySQL 加入各自方言中表示不限資料列數的值。分頁時請指定能穩定決定資料列順序的排序條件。

### 分組與篩選結果 {#grouping-expressions}

將欄位名稱或運算式傳給 `group_by`。用 `having` 篩選分組結果，條件可用 `&` 和 `|` 組合。按欄位名稱、運算符和值篩選時使用 `having_column`。

`count()` 計算查詢傳回的資料列數或群組數，套用去重、聯集查詢、限制和位移。它借用建構器，呼叫後可繼續使用同一查詢。若要用 SQL 聚合計算非空評分，請呼叫 `count_column("rating")`。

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

### 隨機排序 {#random-ordering}

在 `order_by` 中傳入 `random()` 可隨機選取記錄。查詢會依資料庫方言編譯隨機函式。MySQL 和 MariaDB 支援用 `in_random_order(Some(seed))` 指定種子。分頁時請使用可確定資料列順序的排序條件。

```rust
use openrust::database::{Db, query::random};

let sampled = Db::table("probe")?
    .use_write_connection()
    .where_null("marker")
    .order_by_column(random(), "asc")
    .value_untyped("id")
    .await?;
```

### 值範圍與指定順序 {#value-ranges-and-ordering}

用 `where_value_between(value, [lower, upper])` 將繫結值與每列的兩個欄位邊界比較，範圍包含端點。取反用 `where_value_not_between`，兩種形式都有 OR 變體。

`in_order_of` 讓列出的值依指定順序排在前面，可傳入陣列、向量或其他值迭代器。用 `None` 指定 `NULL` 的位置。未列出的值排在最後，空清單會保留既有排序。要固定同級順序時再加一項排序。傳入宣告式模型欄位時，清單值須與欄位型別相容。游標分頁應使用一般的欄位排序。若要跨資料庫對 UNION 結果使用清單排序，請先將 UNION 包裝成衍生資料表。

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

#### 清除排序並按時間排列 {#reset-ordering-and-sort-by-recency}

`unordered()` 清除既有的排序子句及其繫結。`latest` 加入遞減排序，`oldest` 加入遞增排序。資料表查詢接受欄位名稱和 SQL 運算式，模型查詢也接受宣告式模型欄位。

用 `let direction = input.direction.parse::<openrust::db::Direction>()?;` 解析請求參數，再呼叫 `.order_by(col("id").order(direction))`。宣告式模型欄位也支援 `.order(direction)`。僅接受 `asc` 和 `desc`，不區分 ASCII 大小寫。HTTP 處理器向上傳遞解析錯誤時回傳 400。

```rust
use openrust::database::{query::{Builder, col}, raw};

pub fn sort_recent(query: Builder<'_>) -> Builder<'_> {
    query
        .unordered()
        .latest(raw!("coalesce(updated_at, created_at)"))
        .oldest(col("id"))
}
```

### 限制每組回傳的資料列數 {#group-limit}

呼叫 `group_limit(count, column)` 限制分區欄位每個值對應的回傳列數。用 `order_by` 決定每組保留哪些資料列。需要固定順序時，加入唯一欄位作為同值排序條件。`offset` 在每組內略過指定列數，分組上限為零時回傳空結果。

查詢建構器使用 `row_number()` 排名，回傳的資料列會隱藏內部排名欄位。需要對 UNION 結果套用分組上限時，先將 UNION 組成衍生資料表。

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

## 插入陳述式

`insert` 和 `insert_or_ignore` 借用建構器。傳入單一 `Values`、陣列或 `Vec<Values>` 時，傳回受影響的資料列數（`u64`）。空批次傳回零。每筆資料的欄位集合必須相同，順序可以不同。傳入借用的 `Record` 切片時，`insert` 仍傳回布林值。

自訂批次型別可以實作 `db::IntoRows`，在 `into_rows(self)` 中傳回 `Vec<Values>`。查詢建構器的 `insert`、`insert_or_ignore` 和 `upsert` 都接受同一種批次型別。同一批的每筆資料使用相同的欄位，可以按不同順序宣告。`"i.stock"` 這類有限定名稱的新增賦值會寫入實體欄位 `stock`。

`insert_or_ignore` 使用驅動程式原生的忽略行為，並傳回受影響的資料列數。`insert_using` 接受目標欄位與選擇查詢。`insert_get_id` 從同一次執行結果取得主鍵。

`insert_using(["id", "name"], source)` 按值接收來源查詢，在目標連線執行 `INSERT ... SELECT`。空欄位清單表示按資料表的欄位順序新增。目標欄位不能是萬用字元、運算式或 JSON 路徑。原先傳入可變借用來源的呼叫改用 `insert_using_mut`。`insert_using` 和 `upsert` 均借用目標建構器。

Eloquent 來源查詢會保留全域範圍及選取查詢的繫結參數。來源與目標位於同一個 MySQL 執行個體時，目標連線以自己的認證資訊讀取來源資料庫。

使用 `table("items as i")` 時，新增資料的目標為實體資料表 `items`。`upsert` 更新運算式中的 `col("i.stock")` 參照既有資料列。SQLite、PostgreSQL、MySQL 與 MariaDB 的 `truncate()` 也作用於 `items`。SQL Server 的 `truncate()` 要求使用無別名的資料表名稱。

在 MySQL 和 MariaDB 中，`insert_get_id_untyped` 將 `i64` 範圍內產生的 ID 傳回為 `Value::Integer`，更大的 ID 使用 `Value::Unsigned`。連線和交易皆採用此規則。

### 產生的主索引鍵與插入資料列 {#insert-results}

`insert_get_id(values, "id")` 借用建構器，傳回 `i64`。SQLite 和 PostgreSQL 傳回指定欄位，MySQL 和 MariaDB 讀取本次插入結果的自動遞增 ID。原先傳入 `Record` 並讀取 `Value` 的呼叫改用 `insert_get_id_untyped(record)`。

在 PostgreSQL 上使用 `insert_get_id_for(record, "item_key")` 傳回指定主索引鍵欄位。其他驅動沿用原生產生 ID 的方式。PostgreSQL 的 `insert_or_ignore` 與 `insert_or_ignore_using` 使用 `ON CONFLICT DO NOTHING`。SQL Server 對這兩種忽略衝突寫入傳回不支援。

PostgreSQL 與 SQLite 上的 `insert_or_ignore_returning` 只傳回新插入的資料列。指定傳回欄位，並可指定要忽略衝突的唯一欄位。其他約束發生衝突時仍會傳回錯誤。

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

將單筆 `Values` 資料列、陣列或向量傳給 `upsert`，再指定衝突欄位和發生衝突時要複製的欄位。PostgreSQL 和 SQLite 使用指定的衝突目標。MySQL 和 MariaDB 透過資料表上的唯一鍵判斷衝突。傳回值為驅動程式回報的受影響資料列數，MySQL 和 MariaDB 可能將每筆變更的資料計為兩列。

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

#### 在衝突運算式中參照待插入的資料列 {#upsert-incoming-values}

將 `values!` 當作第三個引數，即可計算發生衝突時的新值。`excluded("stock")` 參照待插入資料列的值。現有資料列的欄位應加上資料表名稱來區分來源。未發生衝突時使用插入值和資料表預設值寫入。

至少傳入一個衝突欄位和一項更新賦值。同一批次的資料列必須提供相同的欄位。沒有資料列時，可以傳入空的 `Vec<Values>` 提早傳回。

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

#### 衝突時賦值 {#upsert-conflict-assignments}

使用 `Values` 資料列時，SQLite、PostgreSQL、MySQL 和 MariaDB 的衝突賦值支援更新 JSON 路徑。同一欄位的路徑按宣告順序寫入，例如先設定 `settings->flags`，再寫入 `settings->flags->enabled`。使用 `excluded(...)` 讀取待插入資料列的值。

傳入借用的 `Record` 切片時，`upsert` 接受 `None` 以複製所有已提供的欄位，或接受 `Some(&[...])` 以複製指定欄位。也可以用 `upsert_with` 為這種資料列格式指定衝突賦值。`UpsertUpdate::FromInsert` 複製待插入資料列中的指定欄位，`UpsertUpdate::Value` 繫結固定值，`UpsertUpdate::Expression` 接收可信 SQL 和獨立繫結值。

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

## 更新陳述式

`update` 傳回受影響的資料列數。`update_or_insert(attributes, values)` 接受兩個 `Values`，從寫入端查找符合條件的資料列。命中時更新全部符合的資料列，若 `values` 為空則略過更新。未命中時合併欄位新增資料，同名欄位以 `values` 為準。透過 `transaction.table(...)` 呼叫時，查詢和寫入均在該交易中執行。需要單一不可分割的陳述式時使用 `upsert`。原先使用 `Record` 並傳回布林值的單筆呼叫改用 `update_or_insert_untyped`。

PostgreSQL 的聯結或限額更新和刪除透過 `ctid` 子查詢選出目標列。

### MySQL 與 MariaDB 的影響列數 {#mysql-affected-rows}

MySQL 和 MariaDB 的更新回傳實際修改的列數。把符合條件的資料列更新為原值時回傳 `0`。upsert 插入新列時回傳 `1`，修改重複列時回傳 `2`，重複列未變更時回傳 `0`。在連線設定中設為 `"found_rows": true` 可改為統計符合條件的列。

### 更新運算式與純量子查詢 {#update-expressions}

使用 `update_with` 混合繫結值、可信的 SQL `Expression` 與 `UpdateValue::Subquery` 指派。透過目標建構器的 `subquery` 建立關聯子查詢，資料庫為每筆相符資料求值，並依自身規則處理空結果或多筆結果。MySQL、MariaDB 與 PostgreSQL 的 JSON 路徑支援運算式。SQLite 合併修補接收字面值。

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

### PostgreSQL 聯結來源更新 {#postgresql-update-from}

在 PostgreSQL 上呼叫 `update_from`，依聯結來源更新目標資料表。PostgreSQL 在 `FROM` 中列出來源，並將聯結條件接在 `WHERE` 的查詢條件之後。與框架相同，此寫法會忽略排序、限額與位移。繫結一般值可使用 `Record`。需要混合繫結值與可信的 SQL 運算式時使用 `ValueOperand`。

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

`update`、`increment`、`decrement`、`delete` 和 `truncate` 借用建構器。`update` 接受非空的 `Values` 或 `Record`。可用 `increment("stock", 2)` 增加庫存，或用 `decrement("stock", col("reserved"))` 扣除預留量。需要同時更新其他欄位時，將三參數呼叫遷至 `increment_with` 或 `decrement_with`。交易回滾後，無法再執行該交易中建立的待處理寫入。

### SQL Server 聯結與限額寫入 {#sql-server-bounded-writes}

聯結更新和刪除使用 `FROM` 指定目標資料表或其別名。無聯結時，正數限額使用 `TOP`。有排序時，SQL Server 透過帶排序的 `TOP` 子查詢決定目標資料列。帶聯結或正數位移的寫入會忽略限額，限額為零也會省略 `TOP`。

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

### 更新 JSON 欄位 {#updating-json-columns}

將 `options->preferences->enabled` 這類鍵傳給 `update`。MySQL 使用 `JSON_SET`，支援陣列索引。SQLite 使用合併修補，值為 null 的成員會移除對應的鍵。

PostgreSQL 對 `json` 和 `jsonb` 欄位使用 `jsonb_set`，路徑區段和新的 JSON 值分開繫結。物件鍵以箭頭分隔，陣列索引使用方括號，支援負索引。路徑區段內的點屬於鍵名。同一欄位的多個路徑依記錄的鍵順序在同一指派中套用。JSON null 會寫入成員。缺少的中間物件維持原樣，SQL NULL 文件仍為 SQL NULL。

在 SQL Server 上，將 JSON 路徑傳給 `update` 會在執行 SQL 前傳回不支援操作的錯誤。仍可傳入欄位名稱和 `Value::Json` 值來取代整份文件。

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

## 刪除陳述式

設定條件後呼叫 `delete()`，會傳回受影響的資料列數。未設定條件時，刪除會套用到整張資料表。`truncate()` 清空資料表並重設自動遞增主鍵。SQLite 在同一交易中先刪除資料並執行刪除觸發程序，再重設序列。MySQL 的此陳述式會隱含提交，請在交易外執行。

查詢使用篩選、聯結、分組、`having`、排序、筆數限制、偏移量或聯集時，`truncate()` 會傳回錯誤。刪除符合條件的資料列請使用 `delete()`。

### PostgreSQL 清空資料表 {#postgresql-truncate}

PostgreSQL 預設使用 `TRUNCATE … RESTART IDENTITY CASCADE`，清空目標資料表及透過外鍵參照它的資料表，並重設這些資料表擁有的序列。在 PostgreSQL 連線中將 `cascade_on_truncate` 設為 `false` 時，若其他資料表參照目標資料表，PostgreSQL 會拒絕清空。透過交易控制代碼執行時，回滾會還原資料和序列。

```rust
use openrust::database::{Connection, DatabaseResult};

pub async fn reset_events(connection: &Connection) -> DatabaseResult<()> {
    connection.table("event_archive").truncate().await
}
```

### SQL Server 清空資料表 {#sql-server-truncate}

SQL Server 執行原生 `TRUNCATE TABLE`，重設識別欄位的起始值。若其他資料表的外部索引鍵參照目標資料表，資料庫會拒絕清空。透過交易控制代碼執行時，回滾會還原資料與識別欄位狀態。

## 悲觀鎖定

在交易內使用 `lock_for_update` 或 `shared_lock`。`lock(true)` 和 `lock(false)` 對應相同模式。鎖定查詢使用寫入連線。SQLite 使用自身的交易鎖定方式，省略資料列鎖定子句。

在 PostgreSQL 和 MySQL 上，鎖定查詢的 `count`、`max` 等彙總會將讀取資料列的鎖保留到交易結束。PostgreSQL 會拒絕與 `GROUP BY`、`DISTINCT` 或 `HAVING` 一同使用的資料列鎖。在 PostgreSQL 上需要這些操作時，可先鎖定底層資料列，再執行彙總。

用 `skip_locked()` 跳過已鎖定的資料列，或用 `no_wait()` 在鎖定衝突時立即回報錯誤。兩者預設使用更新鎖。需要共用鎖時先呼叫 `shared_lock()`。SQLite 省略資料列鎖。自訂鎖定子句不能附加等待策略，聯合查詢結果不能加上資料列鎖。

MySQL 和 PostgreSQL 的型別化彙總會鎖定讀取的資料列。筆數限制或 `skip_locked()` 決定哪些資料列參與彙總。

### 原生鎖定子句 {#native-locking-clauses}

可將應用程式定義的 SQL 子句傳給 `lock`。MySQL 與 PostgreSQL 可用 `FOR UPDATE SKIP LOCKED`，SQL Server 可用 `WITH (UPDLOCK, ROWLOCK, READPAST)`。SQL Server 同時使用 `force_index` 時，自訂鎖必須寫成 `WITH (...)` 清單。請勿將請求輸入拼入子句。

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

## 執行回呼與 SQL 展開

`before_query` 傳回修改後的 Builder。執行回呼的建構器在成功後清除回呼，失敗時保留供重試。`after_query` 接收並傳回 `Vec<Row>`，空集合代表空結果。`to_sql` 在建構器副本上執行查詢回呼。`to_raw_sql` 借用 `&mut self` 執行回呼並展開繫結供除錯。嵌入子查詢時傳入 `&mut Builder`，讓子查詢消耗待執行的回呼。

```rust
let mut query = connection.table("users")
    .before_query(|query| Ok(query.r#where("active", "=", true)));
let sql = query.to_raw_sql()?;
let rows = query.after_query(|rows| Ok(rows)).get_rows().await?;
```

## 將建構器轉換為驅動程式查詢 {#compiled-select-query}

呼叫 `into_query()` 會消費建構器，並以 `Query` 執行其中的 `SELECT`。模型建構器會在轉換前套用全域作用域和預設關聯計數。轉換時會解析連線、套用 `before_query`，並編譯 SQL 和繫結參數。回傳的查詢會在執行時回報錯誤。由交易建構的查詢會借用該交易，直到查詢被消費。

受管理的查詢和 `FromRow` 共用 `Row`。用 `try_get::<T>("name")` 或 `try_get::<T>(0usize)` 解碼單欄，用 `Option<T>` 讀取 SQL `NULL`。`column_names()` 保留原始欄位順序與重複名稱。用 `columns()?` 讀取所有欄位的值。任一欄位無法解碼時，`columns()` 會傳回該錯誤。

轉換後的查詢會攜帶建構器的參數。原始 SQL 子句中尚未繫結的佔位符可用 `bind` 補齊。可用 `select`、`select_as` 或 `cursor` 讀取原生結果，用 `use_write_connection` 將讀取送往寫入連線。轉換支援 SQLite、PostgreSQL、MySQL 和 MariaDB。SQL Server 使用建構器的 `get_rows` 或 `cursor_rows`。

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

## 綁定類別 {#binding-categories}

用 `let sql = query.to_sql()?;` 一次編譯並預覽資料表查詢或模型查詢。`sql.text()` 使用目前連線的預留位置，例如 PostgreSQL 的 `$1` 或 SQL Server 的 `@P1`。`sql.bindings()` 依預留位置順序傳回綁定值。偵錯輸出只顯示 SQL 和綁定數量。預覽借用建構器，並在副本上執行查詢回呼。

`get_raw_bindings()` 依序傳回 `select`、`from`、`join`、`where`、`group_by`、`having`、`order`、`union`、`unionOrder` 九類綁定。`set_bindings(values, kind)` 取代一類，`add_binding(value_or_values, kind)` 附加單值或一組值。類別傳入 `None` 預設使用 `where`，也可傳入 `Some("join")`；未知類別傳回錯誤。這些方法透過 `Result` 消費並傳回查詢建構器。

```rust
let query = connection.table("users")
    .where_raw("id > ? and id < ?", Vec::new())
    .add_binding([1_i64, 10], None)?
    .set_bindings(vec![2.into(), 9.into()], None)?
    .r#where("active", "=", true);
let bindings = query.get_raw_bindings()?;
assert_eq!(bindings["where"], vec![2.into(), 9.into(), true.into()]);
```

手動取代後，新條件仍在既有綁定後附加參數。`select` 清空投影綁定，`reorder` 同時清空一般與聯合排序綁定。`merge_bindings(&other)` 依類別附加綁定，不複製 SQL，須確保 SQL 中有對應預留位置。所有型別化值始終使用參數綁定，包括含有 SQL 文字的值。`get_bindings()` 傳回編譯後實際執行的參數；分組限量查詢會將排序參數移至視窗投影，並附加綁定的數值限額。`get_raw_bindings()` 則保留原始邏輯類別。

## 補充查詢條件 {#additional-query-conditions}

`from_raw(sql, bindings)` 設定可信 SQL 來源。`join_where`、`left_join_where`、`right_join_where` 將連接欄位與綁定值比較。原始 SQL 由應用程式碼提供，使用者輸入透過綁定傳入。

`where_binary`、`where_not_binary` 及其 `or` 變體使用 MySQL 二進位比較，其他驅動回傳不支援錯誤。四種 `where_integer_in_raw` / `where_integer_not_in_raw` 變體接收 `Vec<i64>`；正向空集合不符合任何列，反向空集合符合全部列。`where_row_values` 和 `or_where_row_values` 回傳 `Result`，欄位和值數量不一致或運算子非法時立即報錯，所有值均透過綁定傳入。

`having_null` / `having_not_null` 及其 `or` 變體接收欄位切片。`having_between` / `having_not_between` 及其 `or` 變體接收兩個邊界值。`having_nested` 和 `or_having_nested` 的回呼接收查詢建構器，回傳的 HAVING 條件合併為一組；空回呼不新增條件。

`in_random_order(None)` 使用驅動的隨機函數，`Some(seed)` 為 MySQL 指定種子。`reorder()` 同時清除 union 排序，`reorder_desc(column)` 重新依指定欄位降冪。`for_page_before_id(per_page, last_id, column)` 與 `for_page_after_id` 替換該欄位的排序並保留其他排序；`last_id` 傳 `None` 時只過濾空 ID，不新增 ID 邊界。

`raw_value(expression, bindings)` 追加原始投影，取首列首欄；沒有結果回傳 `Value::Null`，既有投影仍優先。PostgreSQL 可將無型別的參數投影推斷為文字，因此 `select ?` 可能回傳 `Value::Text`；需要指定結果型別時明確使用 SQL 型別轉換。

`exists_or` 和 `doesnt_exist_or` 接收回傳 `DatabaseResult<T>` 的惰性非同步回呼。條件成立回傳 `query::ExistsOr::Satisfied`，否則執行回呼並回傳 `Callback(T)`。查詢失敗不呼叫回呼，回呼錯誤繼續向上傳播。

用 `sole::<T>().await` 要求查詢恰好解碼一列，需要框架 `Row` 時使用 `sole_row().await`。 `sole_value("label").await` 回傳該列選取的第一個值，既有投影保留欄位順序。查無記錄回傳 `RecordNotFound`，至少兩列回傳 `MultipleRecordsFound`。

用 `find_or(id, callback).await` 在主鍵查詢無記錄時執行非同步回呼。透過 `FindOr::Found(row)` 和 `FindOr::Callback(value)` 分別讀取記錄或回呼值。查詢和回呼錯誤會回傳給呼叫端。

`implode("label", "|").await` 按查詢結果順序拼接指定欄位。空值佔一個空欄位，傳入空分隔符可直接串接各值。
