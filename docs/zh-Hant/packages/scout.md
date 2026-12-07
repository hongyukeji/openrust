# Scout

Scout 為 Eloquent 模型提供搜尋引擎、模型生命週期同步和佇列整合。內建 `collection` 引擎在記憶體中搜尋模型資料，`null` 停用搜尋；應用程式可以註冊其他引擎。

## 安裝 {#installation}

使用 `./artisan` 時，在應用程式 `Cargo.toml` 的 `[features].default` 中加入 `"scout"`，保留既有功能。套件探索載入 `ScoutServiceProvider`，設定歸套件所有，不建立搜尋資料表。

```sh
./artisan vendor:publish --tag=scout-config
```

發佈後的 Rust 設定需要接入編譯型應用程式載入器並重新建置。重複發佈保留既有檔案；設定快取命中時不重新讀取套件環境變數。預設骨架無需額外登記擴充 Provider 或預裝設定。

## 設定 {#configuration}

`SCOUT_DRIVER` 預設 `collection`，`SCOUT_PREFIX` 預設空字串。`SCOUT_QUEUE`、`SCOUT_AFTER_COMMIT`、`SCOUT_SOFT_DELETE` 和 `SCOUT_IDENTIFY` 預設 `false`。匯入分塊預設 500。編譯型設定可使用 `scout.queue = {"connection":"database","queue":"search"}` 指定連線和佇列；設為 `true` 則使用原生預設佇列。

集合搜尋使用模型的 PostgreSQL、MySQL 或 SQLite 連線，讀取符合資料庫條件的所有候選模型，再對 `to_searchable_array` 執行不區分大小寫的子字串比對。空查詢保留符合條件的模型，空白按字面比對，`"0"` 是有效搜尋詞。該引擎適合較小資料集。

設定 `SCOUT_DRIVER=database` 後，文字比對、篩選、排序與分頁都透過模型的 SQL 連線執行。實作 `database_search_columns()`，以 `openrust::database::eloquent::SearchColumn` 宣告 `Contains`、`Prefix` 或 `FullText`。宣告為空時，引擎讀取新建模型的 `to_searchable_array()` 鍵，依字面子字串比對對應欄位。請使用持久化欄位，並在 MySQL 或 PostgreSQL 上建立全文索引。SQLite 以子字串比對全文欄位。可以透過 `database_full_text_options()` 設定框架的全文檢索選項。文字索引操作與清空會保留模型資料表。

在 PostgreSQL 上，`options(...)` 支援 `language`、`mode`（`plain`、`phrase`、`websearch` 或 `raw`）、用於已儲存 `tsvector` 的 `vector`，以及 `rank`（`ts_rank` 或 `ts_rank_cd`）。比對拼寫近似詞時，在連線的搜尋路徑中安裝 `pg_trgm`，並將 `trigram` 設為欄位名稱或欄位名稱陣列。`trigram_mode` 預設為 `fallback`，會先在完整篩選範圍內尋找一般文字比對。設為 `blend` 可同時傳回近似結果，並將相似度計入全文排名。MySQL 和 MariaDB 支援透過 `options(...)` 設定 `mode: "boolean"` 與 `expanded: true`。

使用 PostgreSQL 的 pgvector 或支援向量的 MariaDB 時，新增可空的向量欄位，並透過 `database_embedding_dimensions()` 傳回維度。欄位名稱預設為 `embedding`，也可覆寫 `searchable_embedding_column()`。`to_searchable_embedding()` 可以傳回 `SearchEmbedding::Text` 或 `SearchEmbedding::Vector`。預設串接可搜尋字串，傳回 `None` 會清除已儲存的向量。用 `services.search().embed_with(...)` 註冊搜尋詞的嵌入函式。透過 `semantic(Some(0.75))` 或 `hybrid(1.0, 2.0, Some(0.75))` 排名。預設餘弦相似度閾值為 `0.4`。模型索引更新、Artisan 匯入與佇列更新皆可寫入向量。

## Algolia {#algolia}

設定 `SCOUT_DRIVER=algolia`、`ALGOLIA_APP_ID` 和 `ALGOLIA_SECRET`。透過 `ALGOLIA_BASE_URL` 指定自訂服務位址。`ALGOLIA_BATCH_SIZE` 控制單個索引請求傳送的記錄數。Algolia 將 Scout 主鍵以字串存入 `objectID`，首次寫入時建立索引。`scout:flush` 清空記錄，`scout:delete-index` 刪除索引。

Scout 使用 Algolia 的讀寫主機，遇到連線失敗、逾時或伺服器錯誤時嘗試備援主機。使用自訂服務位址時，透過 `ALGOLIA_FALLBACK_URLS` 設定以逗號分隔的備援位址。`ALGOLIA_CONNECT_TIMEOUT`、`ALGOLIA_READ_TIMEOUT` 和 `ALGOLIA_WRITE_TIMEOUT` 的單位皆為秒，預設值分別為 2、5 和 30。`ALGOLIA_MAX_RATE_LIMIT_RETRIES` 控制 HTTP 429 後在同一主機重試的次數，預設值為 3。

在 `scout.algolia.index-settings` 中依索引名稱或已註冊的模型別名配置索引設定，再執行 `scout:sync-index-settings --driver=algolia`。模型使用軟刪除且設定 `SCOUT_SOFT_DELETE=true` 時，命令會將 `filterOnly(__soft_deleted)` 加入分面屬性。查詢前請在索引設定中配置業務篩選欄位。

透過 `within(...)` 選擇索引或使用其他排序規則的複本索引。使用 `paginate_raw` 讀取 Algolia 的 `hits` 和 `nbHits`。透過 `getRankingInfo` 請求的排名詳情可從模型的 `scout_metadata()` 讀取。

## Meilisearch {#meilisearch}

設定 `SCOUT_DRIVER=meilisearch`，並設定 `MEILISEARCH_HOST` 和 `MEILISEARCH_KEY`。預設主機位址為 `http://localhost:7700`。Scout 使用獨立的驅動程式選擇和索引前綴。在編譯型設定的 `scout.meilisearch.index-settings` 中，依解析後的索引名稱或已註冊的模型別名設定 `searchableAttributes`、`filterableAttributes`、`sortableAttributes` 等 Meilisearch 參數。

執行 `./artisan scout:index Article --key=id` 建立索引並套用設定。模型使用軟刪除且設定 `SCOUT_SOFT_DELETE=true` 時，指令會將 `__soft_deleted` 加入可篩選屬性。執行 `./artisan scout:import Article` 匯入既有模型。服務以非同步方式處理文件寫入。Scout 依 `searchable_as()` 或明確指定的 `within(...)` 查詢，依 `indexable_as()` 寫入。

文字查詢支援篩選、排序、原始回應分頁和模型分頁。透過 `query(callback)` 自訂模型載入，透過 `with_raw_results` 轉換服務回應。若透過 `options(...)` 指定 `attributesToRetrieve`，Scout 也會要求模型主鍵以供對應。

執行 `./artisan scout:sync-index-settings --driver=meilisearch` 可套用所有已設定的索引參數。省略選項時，Artisan 使用 Scout 的預設驅動程式。指令解析已註冊的模型別名，並視需要為直接指定的索引名稱加入前綴。

若要使用語意搜尋，在 `scout.meilisearch.model-settings` 中以模型的完整 Rust 型別名稱為鍵。在 `embedding` 下將 `embedder` 設為 Meilisearch 索引中同名的嵌入器。使用 `driver: "meilisearch"` 由服務產生嵌入。應用程式產生嵌入是預設模式，需要設定正整數 `dimensions`，將索引嵌入器設為 `userProvided`，並用 `services.search().embed_with(...)` 註冊嵌入函式。模型的 `to_searchable_embedding()` 可傳回文字或預先計算的向量。

使用 `semantic(Some(0.8))` 或 `hybrid(1.0, 3.0, Some(0.8))`。也可透過 `options(...)` 的 `vector` 陣列直接提供查詢向量。啟用 `showRankingScore` 後，從原始命中讀取 `_rankingScore`。

Meilisearch 將 `_rankingScore` 等以底線開頭的命中欄位附加到 `get()`、`first()`、模型分頁及 `cursor()` 傳回的模型。使用 `model.scout_metadata()` 讀取這些欄位。使用 `model.with_scout_metadata(key, value)` 設定自訂中繼資料，隨模型寫入 Meilisearch 文件。Scout 中繼資料屬於模型實例，獨立於 Eloquent 屬性及其 JSON 表示。

## Typesense {#typesense}

設定 `SCOUT_DRIVER=typesense`，並設定 `TYPESENSE_API_KEY`、`TYPESENSE_HOST`、`TYPESENSE_PORT` 和 `TYPESENSE_PROTOCOL`。Scout 預設透過 HTTP 連線至 `localhost:8108`。在 `scout.typesense.client-settings` 設定 API 金鑰、有序的 `nodes` 和選用的優先節點 `nearest_node`。透過 `TYPESENSE_PATH` 或節點的 `path` 設定反向代理前綴。Scout 在 `healthcheck_interval_seconds` 後重新嘗試故障節點。使用 `num_retries`、`connection_timeout_seconds` 和 `retry_interval_seconds` 調整容錯移轉。

在 `scout.typesense.model-settings` 中使用模型的完整 Rust 型別名稱作為鍵。透過 `collection-schema.fields` 定義集合欄位，並將 `search-parameters.query_by` 設為以逗號分隔的文字欄位。模型可透過 `typesense_collection_schema()` 覆寫集合結構，透過 `typesense_search_parameters()` 新增查詢參數。

`scout:import` 和模型同步會在首次寫入時建立集合。Typesense 將 Scout 主鍵儲存為字串 `id`，排序請使用其他可排序欄位。`scout:flush` 刪除模型的集合，`scout:delete-index` 接收註冊別名或索引名稱。使用 `within(...)` 查詢指定集合，透過 `paginate_raw` 檢視服務回應。

在模型的 `embedding` 設定中透過 `attribute` 指定向量欄位。預設的 `application` 驅動程式要求正整數 `dimensions`，並使用 `services.search().embed_with(...)` 註冊的函式。模型的 `to_searchable_embedding()` 可提供文字或預先計算的向量。使用 `driver: "typesense"` 時，在集合結構中定義 `float[]` 欄位及其 `embed` 設定，由 Typesense 產生嵌入。

使用 `semantic(Some(0.8))` 或 `hybrid(1.0, 3.0, Some(0.8))`。也可透過 `options(...)` 的 `vector` 陣列直接提供查詢向量。混合搜尋要求 `query_by` 至少包含一個文字欄位。Typesense 傳回的 `vector_distance` 可從原始命中讀取。

## Turbopuffer {#turbopuffer}

設定 `SCOUT_DRIVER=turbopuffer`、`TURBOPUFFER_API_KEY` 和 `TURBOPUFFER_REGION`。預設區域是 `gcp-us-central1`。可透過 `TURBOPUFFER_BASE_URL` 指定自訂服務位址。

在 `scout.turbopuffer.model-settings` 中，以完整 Rust 模型型別名稱為鍵。`searchable-attributes` 接收 BM25 欄位清單或欄位到權重的對應。透過 `schema` 定義其他命名空間欄位。Scout 在第一次寫入時建立命名空間。`scout:flush` 刪除命名空間，`scout:delete-index` 接收模型別名或索引名稱。

透過 `paginate_raw` 檢視命中資料列及符合總數。`options(...)` 中的原生 `filters` 與 Scout 條件合併。空詞查詢可指定一個排序欄位，全文查詢使用 BM25 排名。

向量查詢透過模型的 `embedding.attribute` 指定嵌入欄位。預設的 `application` 驅動程式使用 `dimensions` 和透過 `services.search().embed_with(...)` 註冊的函式。使用 `driver: "turbopuffer"` 時，在該字串欄位的 schema 中設定 `embed`，由服務產生向量。使用 `semantic(None)` 進行向量查詢，或用 `hybrid(1.0, 2.0, None)` 依加權 RRF 合併 BM25 與向量排名。模型透過 `scout_metadata()` 中的 `_turbopuffer_dist` 提供服務分數。`TURBOPUFFER_TIMEOUT`、`TURBOPUFFER_CONNECT_TIMEOUT` 和 `TURBOPUFFER_RETRIES` 控制請求重試，逾時單位為秒。

## 可搜尋模型 {#searchable-models}

為既有 `Model + Clone` 實作 `openrust_scout::Searchable`。預設 `to_searchable_array` 使用 `to_array`，可以覆寫以選擇欄位。`should_be_searchable` 控制搜尋資格，`search_index_should_be_updated` 控制自動更新。

```rust
use openrust_scout::{EngineManager, Searchable};

impl Searchable for Article {}

// 在應用程式 Provider 的 boot 方法中：
app.make::<EngineManager>().await?
    .register::<Article>(app, "Article").await?;
```

明確註冊取代 PHP 動態 trait 啟動，並提供命令使用的模型別名。業務模型保留在應用程式目錄。`boot_searchable(app)` 可使用完整 Rust 型別名稱註冊。`searchable_as` 將前綴加到資料表名稱；可覆寫 `indexable_as`、`get_scout_key` 和 `get_scout_key_name`。自訂字串鍵還應從 `get_scout_key_type` 回傳 `ModelKeyType::String`。

原生觀察器處理儲存、刪除、強制刪除和還原。`after_commit=true` 時等待最外層交易提交，回滾捨棄相應回呼；關閉時，外部引擎可能在交易回滾前已經觀察到改動。`soft_delete=true` 保留軟刪除模型用於索引，普通搜尋仍排除它們。

## 搜尋 {#searching}

在已啟動的 HTTP、Artisan 或 Worker 生命週期中呼叫模型介面。

```rust
let page = Article::search("rust")?
    .where_in("category", vec![1_i64.into(), 2_i64.into()])
    .order_by("id", "asc")
    .paginate(15, 1).await?;
```

支援 `where(field, operator, value)`、`where_in`、`where_not_in`、`order_by`、`order_by_desc`、`latest`、`oldest` 和 `take`。Rust 使用明確運算子參數表達 PHP 兩參數 `where` 的多載。集合引擎未指定排序時按 Scout 鍵倒序。`with_trashed` 和 `only_trashed` 控制軟刪除結果。分頁使用原生分頁器，每頁筆數須為正數；集合分頁統計所有符合模型，設定 `take` 不改變該總數。

`raw` 回傳有序 ID、總數和提供方 JSON。`keys`、`first`、`get`、`paginate` 和 `simple_paginate` 回傳 ID、模型或分頁。`cursor` 回傳串流：集合比對先確定 ID，再透過原生 SQL 按結果順序串流讀取模型。`query(callback)` 修改模型載入查詢；`callback` 取代集合引擎初始資料庫篩選；`with_raw_results` 在映射模型前調整原始結果。回呼回傳 `Result` 並保留錯誤。`within` 和 `options` 向自訂引擎傳遞設定；集合引擎沒有具名索引。

`with_raw_results` 可以改變目前頁面傳回的模型。模型分頁和簡易分頁使用引擎傳回的原始總數。`paginate` 帶有 `query(callback)` 時，依套用回呼後的模型查詢計數，額外向引擎讀取主鍵時遵循 `take` 上限。

用 `paginate_raw(per_page, page)` 或 `simple_paginate_raw(per_page, page)` 分頁讀取提供方回應。`results()` 提供主鍵、總數及提供方資料，`pagination()` 提供分頁資訊和連結。序列化為 JSON 時，`data` 包含經 `with_raw_results` 處理的提供方資料。原始結果分頁採用回呼調整後的計數。設定 `query(callback)` 時，帶總數的原始分頁會統計符合條件的模型資料列，頁內資料仍來自提供方。若要從具名請求參數讀取頁碼，使用 `paginate_raw_with` 或 `simple_paginate_raw_with`，傳入 `None` 與 `PaginatorOptions { page_name: Some("hits"), ..Default::default() }`。

## 同步與佇列 {#synchronization}

模型支援 `searchable`、`unsearchable`、`searchable_sync` 和 `unsearchable_sync`。匯入 `SearchableCollection` 後，原生 Eloquent 集合也可使用這些方法。Sync 方法繞過佇列。佇列更新重新載入目前模型資料；刪除工作攜帶鍵值，資料列已經刪除時仍能移除索引。

為設定的連線和佇列執行普通[佇列 Worker](../digging-deeper/queues.md)。每次應用程式啟動都要註冊搜尋模型，確保新 Worker 程序知道工作處理器。佇列錯誤交由原生重試和失敗處理。集合引擎執行搜尋本身不需要 Worker。

`disable_search_syncing` 與 `enable_search_syncing` 按模型型別控制應用程式內自動同步。`without_syncing_to_search(future)` 暫時抑制目前非同步呼叫鏈的自動同步，並在巢狀呼叫和取消後還原；手動呼叫 `searchable` 仍表示明確執行要求。

## 命令 {#commands}

```sh
./artisan scout:import Article
./artisan scout:import Article --fresh --chunk=500
./artisan scout:flush Article
./artisan scout:index Article --key=external_id
./artisan scout:delete-index old_articles
```

`scout:index` 和 `scout:delete-index` 使用 Scout 設定中的預設驅動程式。模型別名透過 `Searchable::indexable_as()` 解析。直接傳入索引名稱時，命令視需要加入一次 `SCOUT_PREFIX`。建立時可用 `--key` 或 `-k` 將主鍵傳給引擎。內建 collection、database 和 null 驅動程式沒有獨立索引。引擎錯誤會使指令以非零狀態結束。

`scout:import` 遵循模型搜尋資格及佇列設定；`--fresh` 先清空引擎再匯入，`-c` 為 `--chunk` 的短選項。`scout:flush` 只清空引擎狀態。未知模型別名和零分塊大小明確失敗。部署後使用 `./main artisan`。

透過 `Searchable::make_all_searchable(Some(chunk))` 從模型入口批次匯入。它與命令共用匯入流程：`make_all_searchable_using` 約束查詢，`should_be_searchable` 篩選模型，並遵循已設定的軟刪除與佇列規則。傳入 `None` 使用設定中的 chunk，明確傳入零則失敗。保留這些模型鉤子，無須另外實作一套分頁迴圈。

## 自訂引擎 {#custom-engines}

如果指令需要直接接收索引名稱，再呼叫 `manager.manage_indexes_using::<Article>("custom")` 註冊驅動程式對應的型別化引擎。引擎收到解析後的索引名稱與建立選項。指定主鍵時，選項包含 `primaryKey`。

實作 `engines::Engine<Article>`，透過 `manager.extend::<Article>("custom", engine)` 註冊實例，再使用 `scout.driver` 或模型 `scout_driver` 選擇。引擎接收強型別模型與 `Builder` 設定，回傳 `SearchResults`，透過 `ScoutFuture` 保留錯誤。結果 ID 按引擎順序映射回原生模型。引擎註冊按應用程式隔離；自訂引擎自行提供網路用戶端、憑證、索引設定和一致性保證。

需要由模型直接選擇引擎時，覆寫 `Searchable::searchable_using`。實作可透過 `Self::scout_manager()` 解析已註冊的引擎。查詢、索引寫入、移除與 Artisan 清空都會呼叫該方法。Worker 在還原模型或刪除主鍵後解析引擎。對佇列刪除，應依模型類型、連線或主鍵選擇引擎，以支援資料列已刪除的情況。
