# 搜索

模型观察器、队列同步和可扩展集合搜索见可选的 [Scout 扩展](../packages/scout.md)。

## 全文搜索 {#full-text-search}

使用 MySQL 兼容连接，创建列清单与查询一致的全文索引。查询构建器将搜索词绑定为参数。`where_full_text` 使用自然语言模式。用 `where_full_text_with` 可选择 `Boolean` 或 `QueryExpansion`。

示例使用已有数据库连接 `db`，创建表及全文索引后执行分页搜索。

```rust
use openrust::database::query::FullTextOptions;

db.get_schema_builder().create("articles", |table| {
    table.id();
    table.string("title", 150);
    table.text("body");
    table.full_text(&["title", "body"], None);
}).await?;

let results = db.table("articles")
    .where_full_text_with(&["title", "body"], "+openrust -draft", FullTextOptions::Boolean)
    .order_by_column("id", "asc")
    .paginate(10)
    .await?;
```

Eloquent 查询和嵌套条件组也支持该谓词。记录变更提交后，数据库更新原生索引。SQLite 使用该谓词时返回查询错误。

### PostgreSQL {#postgresql-full-text}

将连接驱动设为 `pgsql`。Blueprint 用与查询相同的文本向量表达式建立 GIN 索引，默认语言配置为英语。下例的 `db` 使用 PostgreSQL 连接。

```rust
db.get_schema_builder().create("articles", |table| {
    table.id();
    table.string("title", 150);
    table.text("body");
    table.string("slug", 80).default("");
    table.full_text(&["title", "body"], None).language("english");
}).await?;

let page = db.table("articles")
    .where_full_text(&["title", "body"], "running")
    .order_by_column("id", "asc")
    .paginate(10)
    .await?;
```

通过 `where_full_text_with` 传入 `FullTextOptions::Postgres`，可选择 `Plain`、`Phrase`、`WebSearch` 或 `Raw` 解析方式。用 `vector: true` 搜索已有的 `tsvector` 列。索引与查询使用相同的语言配置。PostgreSQL 上的 `where_full_text` 负责筛选，排序由查询指定。

## 数据库模型搜索 {#database-engine}

为 Eloquent 模型实现 `Searchable`，即可搜索该模型的表。用 `FullText` 声明全文索引列，用 `Prefix` 匹配前缀，用 `Contains` 匹配包含内容。搜索条件放在同一个条件组内，模型作用域和附加过滤适用于每条匹配。下例在前一示例的模型上增加了 `slug` 列。

```rust
use openrust::database::eloquent::{SearchColumn, Searchable};

impl Searchable for Article {
    fn searchable_columns() -> &'static [SearchColumn] {
        &[
            SearchColumn::FullText("title"),
            SearchColumn::FullText("body"),
            SearchColumn::Prefix("slug"),
        ]
    }
}

let page = Article::search_on(&db, "openrust")
    .order_by("id", "asc")
    .paginate(10)
    .page_name("search_page")
    .await?;
```

在应用内用 `Article::search(term)?` 解析模型连接。用 `with_trashed` 或 `only_trashed` 调整软删除过滤。空搜索词保留模型的常规过滤。数据库在写事务中维护索引。

```rust
let search = Article::search(term)?.limit(10);
let matches = search.get().await?;
let first = search.first().await?;
let keys = search.keys().await?;
```

`get()` 按搜索顺序返回模型列表 `Vec`。需要模型集合工厂或自定义集合键时，使用 `get_collection()`。`first()` 读取首条匹配结果，无匹配时返回 `None`。`keys()` 按搜索顺序读取主键，无需装配模型。主键类型使用与类型化 SQL 相同的 `QueryDecode`。`limit` 限制 `get()` 和 `keys()` 的返回条数，普通分页和简易分页查询全部匹配结果。数据库模型搜索调用 `raw()` 会返回不支持操作的错误。

两个搜索分页方法都返回 [`Paginate<P>`](../database/pagination.md)。用 `.page(2)` 覆盖请求页码，或用 `.page_name("search_page")` 读取其他参数。分页链接保留请求中的搜索词和筛选条件，包括重复的筛选键。只需要上一页和下一页链接时，使用 `simple_paginate` 可以省去总数查询。传给直接要求 `Future` 的接口时，导入 `std::future::IntoFuture` 并调用 `.into_future()`。

PostgreSQL 模型有全文列且未明确指定排序时，先按 `ts_rank` 排序，分数相同时按主键降序。排序在分页前生效。可用模型的 `full_text_options()` 调整默认全文设置。

### 事务后的索引可见性 {#index-transactions}

PostgreSQL 在同一事务中维护表和 GIN 索引。写事务内的搜索能看到自身更新或删除，其他会话在提交前仍看到上次提交的数据。回滚保留先前的搜索结果。可通过连接的事务尝试次数参数重试序列化失败和死锁。

## 搜索能力 {#search-capabilities}

内置数据库搜索支持 MySQL 兼容及 PostgreSQL 全文谓词和 Eloquent 模型搜索。向量索引、嵌入生成、重排和独立 Scout 引擎各自需要对应驱动。
