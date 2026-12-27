# 搜索

默认保留数据库查询和模型搜索契约。启用 `search` 后，骨架加载搜索配置，框架编译 Meilisearch、Typesense 和 Turbopuffer 客户端。可选的 `scout` 包复用这些客户端。

`config/search.rs` 调用 `openrust::config::search::Search::from_env(env)?`，只读取所选引擎的环境设置。Meilisearch 可指定已有嵌入器，也可指定嵌入来源和模型，两种方式不能同时使用。`openAi` 来源还需要 API 密钥。配置冲突会中止加载。

对于已注册的驱动，在调用 `search.into_value()?` 前设置 `search.engine = EngineConfig::custom("catalog").json_settings(options)?.into()`。设置必须可序列化，以便配置缓存和 Worker 读取相同的值。

进程内的 Rust 参数在每个应用中通过 `services.search().define_engine(EngineConfig::custom("catalog").settings(options))` 注册。工厂通过 `definition.config()` 查看配置，通过 `definition.settings::<Options>()?` 借用原对象。参数缺失或类型不符时返回错误。这些对象不能写入配置缓存。

需要同时指定引擎和全部搜索选项时，在首次使用前把 `config::search::Search` 传给 `services.search().configure(search)`。它会同时替换索引前缀、队列开关和防抖窗口。每个 Worker 启动时都需要注册进程内参数。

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
    .order_by("id")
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

### 类型化筛选和排序 {#typed-search-controls}

在 `#[model]` 的字段上用 `#[search]` 声明文本匹配和字段权限。单独使用该标记时按子串匹配，使用 `prefix` 或 `full_text` 可选择前缀或全文匹配。`filterable` 和 `sortable` 分别声明字段可用于类型化筛选和排序。一个字段可以同时带两个标记。模型主键始终可以筛选和排序。

```rust
use openrust::{database::eloquent::Searchable, model::model};

#[model(table = "articles")]
struct IndexedArticle {
    id: i64,
    #[search(full_text)]
    title: String,
    #[search(full_text)]
    body: Option<String>,
    #[search(prefix, filterable, sortable)]
    slug: String,
}

impl Searchable for IndexedArticle {}

let articles = IndexedArticle::search(term)?
    .when_some(slug, |search, slug| search.filter(IndexedArticle::slug.eq(slug)))
    .order_by(IndexedArticle::id.desc())
    .get()
    .await?;
```

每次 `filter` 接受一个字段与值的比较、空值判断或值列表条件。链式调用要求每个条件都成立。`when` 只在条件为真时执行闭包。`latest` 和 `oldest` 分别按可排序列降序和升序排列。无效字段、表达式和组合条件在执行 SQL 前报错。手工实现的模型可以通过 `ModelMetadata::search_fields` 声明同样的字段权限。用数据库专用的 `order_by_column` 传入列名和方向。

### 搜索范围和关系 {#search-scope-and-relations}

重写 `Searchable::indexed` 可以限定该模型每次数据库搜索参与匹配的记录。方法内使用普通模型查询条件。示例中的 `Post` 声明了 `published`、`author` 和 `comments` 字段，并用 `#[search]` 标记可搜索的文本。

```rust
use openrust::database::eloquent::{Builder, Searchable};

impl Searchable for Post {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::published.eq(true)).with(Self::author)
    }
}

let posts = Post::search(term)?.with(Post::comments).paginate(10).await?;
```

`with` 接受一个关系或关系元组。模型默认预加载的关系与 `with` 指定的关系都会出现在 `get`、`first` 和分页读取的结果中。`keys()` 仍只执行主键查询。

`options` 接受 JSON 对象。`options(json!({}))` 保持查询原样。任意一次调用传入非空对象，数据库引擎都会在执行 SQL 前返回不支持错误。用 `filter` 和 `limit` 控制数据库查询。传入其他 JSON 类型会立即 panic。

### 声明搜索索引 {#declared-index}

用 `#[model(searchable)]` 注册模型的搜索声明，索引名默认取模型表名。多个模型共用同一张表时，可以用 `index = "published_posts"` 指定不同的索引名。`SEARCH_PREFIX` 会加在 `Index::of::<Post>()` 返回的索引名前。数据库搜索仍查询模型表。应用启动时会报告重复的索引名。

```rust
use openrust::{model::model, search::{Index, Searchable}};

#[model(searchable(index = "published_posts"))]
struct Post {
    id: i64,
    #[search(full_text, weight = 2)]
    title: String,
    #[search(filterable)]
    published: bool,
}

impl Searchable for Post {}

let index = Index::of::<Post>();
let posts = Post::search(term)
    .filter(Post::published.eq(true))
    .get()
    .await?;
```

生成的 `Post::search(term)` 只构建查询，读取结果时再解析数据库连接。`SEARCH_ENGINE` 默认为 `database`。`full_text` 在 MySQL 和 PostgreSQL 使用原生全文匹配，在 SQLite 使用不区分大小写的子串匹配。空搜索词选取 `indexed` 允许的所有记录，显式排序优先于相关度。数据库把字段权重保留在索引元数据中。

PostgreSQL 模型同时搜索 `full_text` 与普通文本或前缀字段时，全文分支可以使用 GIN 索引。两个分支都应用模型范围和搜索筛选条件。同时命中两个分支的记录只返回一次。

使用自定义搜索文档时，声明 `#[model(searchable(document = PostDocument))]`，为 `PostDocument` 派生 `openrust::search::Document` 并实现 `From<&Post>`，再将搜索标记移到文档。数据库只匹配名称对应模型真实列的文本字段。按计算出的文档字段筛选或排序会在执行 SQL 前报错。

### Meilisearch {#meilisearch}

设置 `SEARCH_ENGINE=meilisearch` 可将已声明的模型搜索文档存入 Meilisearch。`MEILISEARCH_HOST` 默认为 `http://localhost:7700`。启用认证的服务需要通过 `MEILISEARCH_KEY` 配置 API 密钥。

```dotenv
SEARCH_ENGINE=meilisearch
MEILISEARCH_HOST=http://127.0.0.1:7700
```

运行 `search:index` 同步文本、筛选和排序字段，再用 `search:import Post` 导入已有记录。索引按 `#[search(weight = …)]` 从高到低排列可搜索属性。查询显式指定的排序优先，同值默认按主键降序，已有主键排序时沿用查询设定。`search:index` 返回时索引和设置已就绪。文档写入和删除在 Meilisearch 处理对应任务后可见。

模型未声明应用向量时，可以用 `MEILISEARCH_EMBEDDER` 选择索引中已有的嵌入器。若由 `search:index` 配置嵌入器，将 `MEILISEARCH_EMBEDDING_SOURCE` 设为 `huggingFace` 或 `openAi`，并设置 `MEILISEARCH_EMBEDDING_MODEL`。`openAi` 还需要 `MEILISEARCH_EMBEDDING_API_KEY`。两种配置任选其一。框架管理的嵌入器使用保留名称 `application`，以模型的可搜索文本字段作为输入。变更或移除受管理的模型后，运行 `search:index Post`。使用 `semantic()` 或 `hybrid()` 检索，使用 `min_similarity(...)` 设置排名分数阈值。

选择 `huggingFace` 时，Meilisearch 负责载入模型并生成文档和查询向量。例如，Meilisearch 1.15.2 支持 `sentence-transformers/all-MiniLM-L6-v2`。请给 Meilisearch 实例提供访问模型文件的网络，或提前在该实例的模型缓存中准备所需文件。索引和导入均成功后再开放语义查询。

对可筛选字段使用 `is_null()` 或 `is_not_null()` 来查找空值或非空值。Meilisearch 引擎发送 `IS NULL` 和 `IS NOT NULL`。链式调用多个 `filter(...)` 可用 AND 组合条件。

### Typesense {#typesense}

设置 `SEARCH_ENGINE=typesense` 并提供服务的 `TYPESENSE_API_KEY`。`TYPESENSE_HOST`、`TYPESENSE_PORT` 和 `TYPESENSE_PROTOCOL` 分别默认为 `localhost`、`8108` 和 `http`。

首次写入会按模型的字段声明创建缺失的集合。可在导入前运行 `search:index` 创建集合，也可用它为已有集合添加新声明的字段。添加到已有集合的字段为可选字段。Typesense 按 `#[search(weight = …)]` 计算文本排名，每次请求最多获取 250 条结果。模型主键以文本 `id` 保存，支持等值和集合筛选，排序时请选择其他可排序字段。

Typesense 接受模型声明了嵌入维数的应用向量。其他模型可通过 `TYPESENSE_EMBEDDING_MODEL` 选择服务支持的模型，例如 `ts/all-MiniLM-L12-v2`。导入已有记录前先运行 `search:index Post` 配置向量字段。由 Typesense 生成嵌入时，输入来自模型的可搜索文本字段。用 `semantic()` 或 `hybrid()` 检索向量，用 `min_similarity(...)` 设置相似度阈值。

### Turbopuffer {#turbopuffer}

设置 `SEARCH_ENGINE=turbopuffer` 和 `TURBOPUFFER_API_KEY`。`TURBOPUFFER_REGION` 默认为 `gcp-us-central1`。使用 `TURBOPUFFER_BASE_URL` 可覆盖区域服务地址。

首次写入会创建缺失的命名空间。`search:index` 发送声明的字段结构，`search:flush` 删除命名空间。文本查询按加权 BM25 排名，并按末词匹配前缀。空词查询可按一个字段排序，默认按主键升序。分页最多报告 10,000 条匹配记录。

模型声明了嵌入维数时，Turbopuffer 使用余弦距离索引应用向量。其他模型可通过 `TURBOPUFFER_EMBEDDING_MODEL` 选择区域内可用的模型。Turbopuffer 会用声明的可搜索文本字段生成嵌入。`semantic()` 执行最近邻搜索，`hybrid().weights(...)` 用加权倒数排名融合合并文本和向量结果。Turbopuffer 驱动会拒绝 `min_similarity(...)`。

### 同步模型写入 {#synchronize-model-writes}

实现 `openrust::search::Engine`，在 `with_services` 中用 `services.search().extend(...)` 注册驱动工厂，再通过 `SEARCH_ENGINE` 选择已注册的名称。工厂通过 `EngineDefinition::json_settings` 读取 `search.engines.<name>` 下的应用配置，并在首次同步或搜索时初始化。

### 语义与混合搜索 {#semantic-and-hybrid-search}

使用 Meilisearch 或支持应用向量的自定义引擎时，声明 `#[model(searchable(embedding(dimensions = 2)))]`，维数须与嵌入服务的输出一致。在 `with_services` 中用 `services.search().embed_with(...)` 注册异步函数。它接收 `Vec<String>`，并按同一顺序为每条输入返回一个 `Vector`。默认输入拼接文档的可搜索文本字段，可实现 `Searchable::embedding_input` 指定其他文本。文档文本为空时，Meilisearch 会清除向量。

```rust
let matches = Post::search("green travel")
    .hybrid().weights(1.0, 2.0).min_similarity(0.5).get().await?;
```

只按向量排名时使用 `semantic()`。向 Meilisearch 导入向量文档前，先运行 `search:index Post`。自定义引擎从查询的 `Ranking` 读取查询向量，从写入文档的 `embedding` 字段读取文档向量。嵌入输入为空时，写入文档省略该字段，引擎更新文档时应清除原有向量。模型由引擎生成嵌入时，`Ranking` 中的向量为空，引擎仍会收到搜索词。

使用 `SEARCH_ENGINE=database` 时，添加与声明维数一致且可空的 `embedding` 向量列。数据库使用启用 pgvector 的 PostgreSQL，或支持向量的 MariaDB。运行 `search:import Post` 为已有记录生成向量。模型写入在事务提交后同步向量，`SEARCH_QUEUE=true` 将这项工作交给队列工作进程。输入为空会清除向量列。语义搜索的最低余弦相似度默认为 `0.4`。混合搜索从两种排名各取最多 1,000 条候选，合并后最多返回 1,000 条结果。

数据库混合搜索的 `keys()` 直接读取融合排名。`paginate()` 和 `paginate_with()` 默认以排名长度为总数，只加载当前页的模型。`simple_paginate()` 最多额外加载一个模型来判断是否有下一页。

模型写入在数据库事务提交后自动同步。驱动收到 `Searchable::indexed` 允许的最新记录，并删除已经不符合范围的主键。`needs_reindex` 决定更新是否触发同步。带索引范围或自定义搜索文档的模型默认检查每次更新，其他模型检查主键和已标记字段。自动同步失败会在数据库写入后报告，手动同步的错误会返回给调用方。

批量操作后可用 `search::sync` 同步单个模型、模型列表或查询返回的记录。通过 `search::without_syncing` 包裹模型写入，可在当前异步作用域内暂停自动同步。数据库引擎直接查询模型表，文本搜索无需同步文档。

自动同步在派发时监听 `Created<M>`、`Updated<M>` 和 `Deleted<M>`。匹配的 `event::fake()` 会拦截事件，阻止该事件触发索引同步。只需暂停索引同步时使用 `search::without_syncing`。索引写入等待事务提交，回滚时丢弃。

```rust
use openrust::search;

search::sync(Post::query().filter(Post::published.eq(true))).await?;
```

设置 `SEARCH_QUEUE=true` 可将同步任务发到应用的默认队列。Worker 执行时通过 `indexed` 重读当前记录，遇到驱动错误会重试。同一索引、数据库连接和主键连续发生自动写入时，后续任务替代此前仍在等待的任务。应用配置 `search.debounce_for` 和 `search.max_wait` 可按秒设置静默窗口和最长等待时间，默认分别为 5 秒和 60 秒。不同主机上的 Worker 需要共享缓存才能协调这些任务。显式 `search::sync` 每批最多派发 500 个主键，无需等待静默窗口。

去重记录保留时间取五分钟、静默期的十倍、最长等待时间加静默期三者中的最大值。最新任务开始执行时只清除等待计时，不缩短记录保留期。

队列同步使用实际解析的默认队列连接。同步连接不写防抖缓存。队列替身在事务提交后记录匹配的任务，不替换缓存中已有的待执行任务。手动派发失败时，原任务保留其防抖等待窗口。

需要更短的静默窗口时，在调用 `search.into_value()?` 前设置 `search.debounce_for = std::time::Duration::from_millis(250).into()`。`debounce_for` 和 `max_wait` 在派发时均保留不足一秒的部分。实际执行时间取决于队列驱动的时间精度和 Worker 轮询间隔。

手动同步与导入不等待静默窗口。在异步队列中，只有带前缀的索引名、数据库连接和主键列表（含顺序）均相同，新任务才会替代仍在等待的任务。事务内的派发会等到提交后执行。

### 使用自定义引擎搜索 {#custom-engine-search}

引擎收到搜索词、类型化筛选与排序、分页范围和 JSON 选项。多次调用 `options` 时，后传入的同名键会覆盖原值，其他设置会保留。SQL 查询条件可以放在 `Searchable::indexed` 中。可由引擎执行的筛选与排序使用 `filter` 和 `order_by`，也可使用自定义文档中声明的字段。

`get`、`first` 和分页按引擎返回的顺序加载模型，包括 `with` 指定的关系。已删除或超出 `indexed` 范围的记录会跳过。`keys()` 读取引擎返回的有序主键，`raw()` 读取引擎原始响应，两者都不加载模型。普通分页使用引擎返回的总数，简易分页多读一个匹配项并跳过计数。

### 事务后的索引可见性 {#index-transactions}

PostgreSQL 在同一事务中维护表和 GIN 索引。写事务内的搜索能看到自身更新或删除，其他会话在提交前仍看到上次提交的数据。回滚保留先前的搜索结果。可通过连接的事务尝试次数参数重试序列化失败和死锁。

### 使用 Artisan 管理索引 {#search-index-commands}

部署时运行 `search:index`，创建或更新所有已注册模型的索引。传入模型可单独同步其索引。`search:import` 使用模型的 `Searchable::indexed` 范围筛选记录，并将范围中的排序替换为主键升序后分批导入。启用 `SEARCH_QUEUE=true` 时由 Worker 执行各批次。`--fresh` 在派发或写入首批记录前清空索引。

```shell
cargo run -- artisan search:index
cargo run -- artisan search:import Post --fresh
cargo run -- artisan search:flush posts
cargo run -- artisan search:delete-index old_posts
```

可传入 Rust 模型名、索引名或已加前缀的索引名。`search:flush` 清空索引中的文档。`search:delete-index` 也接受已经停用的索引名，并在需要时加上 `SEARCH_PREFIX`。索引不存在时，删除命令仍返回成功。`database` 和 `discard` 驱动会提示没有独立索引可管理。

## 搜索能力 {#search-capabilities}

内置数据库搜索支持 MySQL 兼容及 PostgreSQL 全文谓词、Eloquent 模型搜索，以及启用 pgvector 的 PostgreSQL 或支持向量的 MariaDB 上的向量排名。启用可选的 Scout 扩展后，可使用它的引擎注册和模型观察器。
