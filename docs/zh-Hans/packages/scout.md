# Scout

Scout 为 Eloquent 模型提供搜索引擎、模型生命周期同步和队列接入。内置 `collection` 引擎在内存中搜索模型数据，`null` 禁用搜索；应用可以注册其他引擎。

## 安装 {#installation}

使用 `./artisan` 时，在应用 `Cargo.toml` 的 `[features].default` 中加入 `"scout"`，保留已有功能。包发现加载 `ScoutServiceProvider`，配置归包所有，不创建搜索数据表。

```sh
./artisan vendor:publish --tag=scout-config
```

发布后的 Rust 配置需要接入编译型应用加载器并重新构建。重复发布保留已有文件；配置缓存命中时不重新读取包环境变量。默认骨架无需额外登记扩展 Provider 或预装配置。

## 配置 {#configuration}

`SCOUT_DRIVER` 默认 `collection`，`SCOUT_PREFIX` 默认空字符串。`SCOUT_QUEUE`、`SCOUT_AFTER_COMMIT`、`SCOUT_SOFT_DELETE` 和 `SCOUT_IDENTIFY` 默认 `false`。导入分块默认 500。编译型配置可设置 `scout.queue = {"connection":"database","queue":"search"}` 指定连接和队列；设为 `true` 则使用原生默认队列。

集合搜索使用模型的 PostgreSQL、MySQL 或 SQLite 连接，读取符合数据库条件的所有候选模型，再对 `to_searchable_array` 执行不区分大小写的子串匹配。空查询保留符合条件的模型，空格按字面匹配，`"0"` 是有效搜索词。该引擎适合较小数据集。

设置 `SCOUT_DRIVER=database` 后，文字匹配、筛选、排序和分页都通过模型的 SQL 连接执行。实现 `database_search_columns()`，用 `openrust::database::eloquent::SearchColumn` 声明 `Contains`、`Prefix` 或 `FullText`。声明为空时，引擎读取新建模型的 `to_searchable_array()` 键，按字面子串匹配对应列。请使用持久化字段，并在 MySQL 或 PostgreSQL 上为全文检索创建索引。SQLite 对全文列使用子串匹配。可以通过 `database_full_text_options()` 配置框架的全文检索选项。文本索引操作和清空保留模型表数据。

在 PostgreSQL 上，`options(...)` 支持 `language`、`mode`（`plain`、`phrase`、`websearch` 或 `raw`）、用于已存储 `tsvector` 的 `vector`，以及 `rank`（`ts_rank` 或 `ts_rank_cd`）。匹配拼写近似词时，在连接的搜索路径中安装 `pg_trgm`，并将 `trigram` 设为列名或列名数组。`trigram_mode` 默认为 `fallback`，会先在完整筛选范围内查找常规文本匹配。设为 `blend` 可同时返回近似结果，并将其相似度计入全文排名。MySQL 和 MariaDB 支持通过 `options(...)` 设置 `mode: "boolean"` 和 `expanded: true`。

使用 PostgreSQL 的 pgvector 或支持向量的 MariaDB 时，添加可空向量列，并通过 `database_embedding_dimensions()` 返回维数。列名使用 `embedding`，也可覆盖 `searchable_embedding_column()`。`to_searchable_embedding()` 可以返回 `SearchEmbedding::Text` 或 `SearchEmbedding::Vector`。默认拼接可搜索字符串，返回 `None` 会清除已存向量。用 `services.search().embed_with(...)` 注册搜索词的嵌入函数。通过 `semantic(Some(0.75))` 或 `hybrid(1.0, 2.0, Some(0.75))` 排名。默认余弦相似度阈值为 `0.4`。模型索引更新、Artisan 导入和队列更新均可写入向量。

## Algolia {#algolia}

设置 `SCOUT_DRIVER=algolia`、`ALGOLIA_APP_ID` 和 `ALGOLIA_SECRET`。通过 `ALGOLIA_BASE_URL` 指定自定义服务地址。`ALGOLIA_BATCH_SIZE` 控制单个索引请求发送的记录数。Algolia 将 Scout 主键以字符串存入 `objectID`，首次写入时创建索引。`scout:flush` 清空记录，`scout:delete-index` 删除索引。

Scout 使用 Algolia 的读写主机，遇到连接失败、超时或服务端错误时尝试备用主机。使用自定义服务地址时，通过 `ALGOLIA_FALLBACK_URLS` 设置逗号分隔的备用地址。`ALGOLIA_CONNECT_TIMEOUT`、`ALGOLIA_READ_TIMEOUT` 和 `ALGOLIA_WRITE_TIMEOUT` 的单位均为秒，默认值分别为 2、5 和 30。`ALGOLIA_MAX_RATE_LIMIT_RETRIES` 控制 HTTP 429 后在同一主机重试的次数，默认值为 3。

在 `scout.algolia.index-settings` 中按索引名或已注册的模型别名配置索引设置，再运行 `scout:sync-index-settings --driver=algolia`。模型使用软删除且设置 `SCOUT_SOFT_DELETE=true` 时，命令会将 `filterOnly(__soft_deleted)` 加入分面属性。查询前请在索引设置中配置业务筛选字段。

通过 `within(...)` 选择索引或使用其他排序规则的副本索引。使用 `paginate_raw` 读取 Algolia 的 `hits` 和 `nbHits`。通过 `getRankingInfo` 请求的排名详情可从模型的 `scout_metadata()` 读取。

## Meilisearch {#meilisearch}

设置 `SCOUT_DRIVER=meilisearch`，并配置 `MEILISEARCH_HOST` 和 `MEILISEARCH_KEY`。主机地址默认为 `http://localhost:7700`。Scout 使用独立的驱动选择和索引前缀。在编译型配置的 `scout.meilisearch.index-settings` 中，按解析后的索引名或已注册的模型别名设置 `searchableAttributes`、`filterableAttributes` 和 `sortableAttributes` 等 Meilisearch 参数。

运行 `./artisan scout:index Article --key=id` 创建索引并应用设置。模型使用软删除且设置 `SCOUT_SOFT_DELETE=true` 时，命令会将 `__soft_deleted` 加入可筛选属性。运行 `./artisan scout:import Article` 导入已有模型。服务异步处理文档写入。Scout 按 `searchable_as()` 或显式指定的 `within(...)` 查询，按 `indexable_as()` 写入。

文本查询支持筛选、排序、原始响应分页和模型分页。通过 `query(callback)` 定制模型加载，通过 `with_raw_results` 转换提供方响应。若通过 `options(...)` 指定 `attributesToRetrieve`，Scout 会一并请求模型主键用于映射。

运行 `./artisan scout:sync-index-settings --driver=meilisearch` 可应用全部已配置的索引设置。省略选项时，Artisan 使用 Scout 的默认驱动。命令解析已注册的模型别名，并按需为直接指定的索引名添加前缀。

要使用语义搜索，在 `scout.meilisearch.model-settings` 中以模型的完整 Rust 类型名为键。在 `embedding` 下将 `embedder` 设置为 Meilisearch 索引中的同名嵌入器。使用 `driver: "meilisearch"` 由服务生成嵌入。应用生成嵌入是默认模式，需要设置正整数 `dimensions`，将索引嵌入器配置为 `userProvided`，并用 `services.search().embed_with(...)` 注册嵌入函数。模型的 `to_searchable_embedding()` 可返回文本或预计算向量。

使用 `semantic(Some(0.8))` 或 `hybrid(1.0, 3.0, Some(0.8))`。也可通过 `options(...)` 的 `vector` 数组直接提供查询向量。启用 `showRankingScore` 后，从原始命中读取 `_rankingScore`。

Meilisearch 将 `_rankingScore` 等以下划线开头的命中字段附加到 `get()`、`first()`、模型分页和 `cursor()` 返回的模型。使用 `model.scout_metadata()` 读取这些字段。使用 `model.with_scout_metadata(key, value)` 设置自定义元数据，随模型写入 Meilisearch 文档。Scout 元数据属于模型实例，独立于 Eloquent 属性及其 JSON 表示。

## Typesense {#typesense}

设置 `SCOUT_DRIVER=typesense`，并配置 `TYPESENSE_API_KEY`、`TYPESENSE_HOST`、`TYPESENSE_PORT` 和 `TYPESENSE_PROTOCOL`。Scout 默认通过 HTTP 连接 `localhost:8108`。在 `scout.typesense.client-settings` 配置 API 密钥、有序的 `nodes` 和可选的首选节点 `nearest_node`。通过 `TYPESENSE_PATH` 或节点的 `path` 设置反向代理前缀。Scout 在 `healthcheck_interval_seconds` 后重新尝试故障节点。使用 `num_retries`、`connection_timeout_seconds` 和 `retry_interval_seconds` 调整故障转移。

在 `scout.typesense.model-settings` 中使用模型的完整 Rust 类型名作为键。通过 `collection-schema.fields` 定义集合字段，并把 `search-parameters.query_by` 设为以逗号分隔的文本字段。模型可通过 `typesense_collection_schema()` 覆盖集合结构，通过 `typesense_search_parameters()` 添加查询参数。

`scout:import` 和模型同步在首次写入时创建集合。Typesense 将 Scout 主键存为字符串 `id`，排序请使用其他可排序字段。`scout:flush` 删除模型的集合，`scout:delete-index` 接收注册别名或索引名。使用 `within(...)` 查询指定集合，通过 `paginate_raw` 查看服务响应。

在模型的 `embedding` 设置中通过 `attribute` 指定向量字段。默认的 `application` 驱动要求正整数 `dimensions`，并使用 `services.search().embed_with(...)` 注册的函数。模型的 `to_searchable_embedding()` 可提供文本或预计算向量。使用 `driver: "typesense"` 时，在集合结构中定义 `float[]` 字段及其 `embed` 设置，由 Typesense 生成嵌入。

使用 `semantic(Some(0.8))` 或 `hybrid(1.0, 3.0, Some(0.8))`。也可通过 `options(...)` 的 `vector` 数组直接提供查询向量。混合搜索要求 `query_by` 至少包含一个文本字段。Typesense 返回的 `vector_distance` 可从原始命中读取。

## Turbopuffer {#turbopuffer}

设置 `SCOUT_DRIVER=turbopuffer`、`TURBOPUFFER_API_KEY` 和 `TURBOPUFFER_REGION`。默认区域是 `gcp-us-central1`。可通过 `TURBOPUFFER_BASE_URL` 指定自定义服务地址。

在 `scout.turbopuffer.model-settings` 中，以完整 Rust 模型类型名为键。`searchable-attributes` 接收 BM25 字段列表或字段到权重的映射。通过 `schema` 定义其他命名空间字段。Scout 在第一次写入时创建命名空间。`scout:flush` 删除命名空间，`scout:delete-index` 接收模型别名或索引名。

通过 `paginate_raw` 查看命中行及匹配总数。`options(...)` 中的原生 `filters` 与 Scout 条件合并。空词查询可指定一个排序字段，全文查询使用 BM25 排名。

向量查询通过模型的 `embedding.attribute` 指定嵌入字段。默认的 `application` 驱动使用 `dimensions` 和通过 `services.search().embed_with(...)` 注册的函数。使用 `driver: "turbopuffer"` 时，在该字符串字段的 schema 中设置 `embed`，由服务生成向量。使用 `semantic(None)` 进行向量查询，或用 `hybrid(1.0, 2.0, None)` 按加权 RRF 合并 BM25 与向量排名。模型通过 `scout_metadata()` 中的 `_turbopuffer_dist` 公开服务分数。`TURBOPUFFER_TIMEOUT`、`TURBOPUFFER_CONNECT_TIMEOUT` 和 `TURBOPUFFER_RETRIES` 控制请求重试，超时单位为秒。

## 可搜索模型 {#searchable-models}

为已有 `Model + Clone` 实现 `openrust_scout::Searchable`。默认 `to_searchable_array` 使用 `to_array`，可以覆盖以选择字段。`should_be_searchable` 控制搜索资格，`search_index_should_be_updated` 控制自动更新。

```rust
use openrust_scout::{EngineManager, Searchable};

impl Searchable for Article {}

// 在应用 Provider 的 boot 方法中：
app.make::<EngineManager>().await?
    .register::<Article>(app, "Article").await?;
```

显式注册代替 PHP 动态 trait 启动，并提供命令使用的模型别名。业务模型保留在应用目录。`boot_searchable(app)` 可使用完整 Rust 类型名注册。`searchable_as` 将前缀加到表名；可覆盖 `indexable_as`、`get_scout_key` 和 `get_scout_key_name`。自定义字符串键还应从 `get_scout_key_type` 返回 `ModelKeyType::String`。

原生观察器处理保存、删除、强制删除和恢复。`after_commit=true` 时等待最外层事务提交，回滚丢弃相应回调；关闭时，外部引擎可能在事务回滚前已经观察到改动。`soft_delete=true` 保留软删除模型用于索引，普通搜索仍排除它们。

## 搜索 {#searching}

在已经启动的 HTTP、Artisan 或 Worker 生命周期中调用模型接口。

```rust
let page = Article::search("rust")?
    .where_in("category", vec![1_i64.into(), 2_i64.into()])
    .order_by("id", "asc")
    .paginate(15, 1).await?;
```

支持 `where(field, operator, value)`、`where_in`、`where_not_in`、`order_by`、`order_by_desc`、`latest`、`oldest` 和 `take`。Rust 使用显式运算符参数表达 PHP 两参数 `where` 的重载。集合引擎未指定排序时按 Scout 键倒序。`with_trashed` 和 `only_trashed` 控制软删除结果。分页使用原生分页器，页大小须为正数；集合分页统计所有匹配模型，设置 `take` 不改变该总数。

`raw` 返回有序 ID、总数和提供方 JSON。`keys`、`first`、`get`、`paginate` 和 `simple_paginate` 返回 ID、模型或分页。`cursor` 返回流：集合匹配先确定 ID，再通过原生 SQL 按结果顺序流式读取模型。`query(callback)` 修改模型加载查询；`callback` 替换集合引擎初始数据库筛选；`with_raw_results` 在映射模型前调整原始结果。回调返回 `Result` 并保留错误。`within` 和 `options` 向自定义引擎传递设置；集合引擎没有命名索引。

`with_raw_results` 可以改变当前页返回的模型。模型分页和简单分页使用引擎返回的原始总数。`paginate` 带有 `query(callback)` 时，按应用回调后的模型查询计数，额外向引擎读取主键时遵循 `take` 上限。

用 `paginate_raw(per_page, page)` 或 `simple_paginate_raw(per_page, page)` 分页读取提供方响应。`results()` 提供主键、总数和提供方数据，`pagination()` 提供分页信息和链接。序列化为 JSON 时，`data` 包含经过 `with_raw_results` 处理的提供方数据。原始结果分页采用回调调整后的计数。设置 `query(callback)` 时，带总数的原始分页会统计匹配的模型行，页内数据仍来自提供方。若要从具名请求参数读取页码，使用 `paginate_raw_with` 或 `simple_paginate_raw_with`，传入 `None` 和 `PaginatorOptions { page_name: Some("hits"), ..Default::default() }`。

## 同步与队列 {#synchronization}

模型支持 `searchable`、`unsearchable`、`searchable_sync` 和 `unsearchable_sync`。导入 `SearchableCollection` 后，原生 Eloquent 集合也可使用这些方法。Sync 方法绕过队列。队列更新重新加载当前模型数据；删除任务携带键值，数据行已经删除时仍能移除索引。

为配置的连接和队列运行普通[队列 Worker](../digging-deeper/queues.md)。每次应用启动都要注册搜索模型，确保新 Worker 进程知道任务处理器。队列错误交由原生重试和失败处理。集合引擎执行搜索本身不需要 Worker。

`disable_search_syncing` 与 `enable_search_syncing` 按模型类型控制应用内自动同步。`without_syncing_to_search(future)` 临时抑制当前异步调用链的自动同步，并在嵌套调用和取消后恢复；手动调用 `searchable` 仍表示明确执行请求。

## 命令 {#commands}

```sh
./artisan scout:import Article
./artisan scout:import Article --fresh --chunk=500
./artisan scout:flush Article
./artisan scout:index Article --key=external_id
./artisan scout:delete-index old_articles
```

`scout:index` 和 `scout:delete-index` 使用 Scout 配置中的默认驱动。模型别名通过 `Searchable::indexable_as()` 解析。直接传入索引名时，命令按需添加一次 `SCOUT_PREFIX`。创建时可用 `--key` 或 `-k` 向引擎传递主键。内置 collection、database 和 null 驱动没有独立索引。引擎错误会使命令以非零状态退出。

`scout:import` 遵循模型搜索资格及队列配置；`--fresh` 先清空引擎再导入，`-c` 为 `--chunk` 的短选项。`scout:flush` 只清空引擎状态。未知模型别名和零分块大小明确失败。部署后使用 `./main artisan`。

通过 `Searchable::make_all_searchable(Some(chunk))` 从模型入口批量导入。它与命令共用导入流程：`make_all_searchable_using` 约束查询，`should_be_searchable` 筛选模型，并遵循已配置的软删除和队列规则。传入 `None` 使用配置中的 chunk，显式传入零则失败。保留这些模型钩子，无需另写一套分页循环。

## 自定义引擎 {#custom-engines}

如果命令需要直接接收索引名，再调用 `manager.manage_indexes_using::<Article>("custom")` 注册驱动对应的类型化引擎。引擎收到解析后的索引名与创建选项。指定主键时，选项包含 `primaryKey`。

实现 `engines::Engine<Article>`，通过 `manager.extend::<Article>("custom", engine)` 注册实例，再使用 `scout.driver` 或模型 `scout_driver` 选择。引擎接收强类型模型与 `Builder` 设置，返回 `SearchResults`，通过 `ScoutFuture` 保留错误。结果 ID 按引擎顺序映射回原生模型。引擎注册按应用隔离；自定义引擎自行提供网络客户端、凭据、索引设置和一致性保证。

需要由模型直接选择引擎时，覆盖 `Searchable::searchable_using`。实现可通过 `Self::scout_manager()` 解析已注册的引擎。查询、索引写入、移除和 Artisan 清空都会调用该方法。Worker 在恢复模型或删除主键后解析引擎。对队列删除，应按模型类型、连接或主键选引擎，以支持数据行已删除的情况。
