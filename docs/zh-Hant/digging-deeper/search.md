# 搜尋

預設保留資料庫查詢和模型搜尋契約。啟用 `search` 後，骨架載入搜尋設定，框架編譯 Meilisearch、Typesense 和 Turbopuffer 用戶端。選用的 `scout` 套件重用這些用戶端。

`config/search.rs` 呼叫 `openrust::config::search::Search::from_env(env)?`，只讀取所選引擎的環境設定。Meilisearch 可指定現有嵌入器，也可指定嵌入來源及模型，兩種方式不能同時使用。`openAi` 來源還需要 API 金鑰。設定衝突會中止載入。

對於已註冊的驅動程式，在呼叫 `search.into_value()?` 前設定 `search.engine = EngineConfig::custom("catalog").json_settings(options)?.into()`。設定必須可序列化，讓設定快取和 Worker 讀取相同的值。

行程內的 Rust 參數在每個應用中透過 `services.search().define_engine(EngineConfig::custom("catalog").settings(options))` 註冊。工廠透過 `definition.config()` 查看設定，透過 `definition.settings::<Options>()?` 借用原物件。參數缺失或型別不符時回傳錯誤。這些物件不能寫入設定快取。

需要同時指定引擎與全部搜尋選項時，在首次使用前將 `config::search::Search` 傳給 `services.search().configure(search)`。它會同時替換索引前綴、佇列開關和防抖視窗。每個 Worker 啟動時都需要註冊行程內參數。

模型觀察器、佇列同步和可擴充集合搜尋請見可選的 [Scout 擴充](../packages/scout.md)。

## 全文搜尋 {#full-text-search}

使用 MySQL 相容連線，建立欄位清單與查詢一致的全文索引。查詢建構器將搜尋字串繫結為參數。`where_full_text` 使用自然語言模式。用 `where_full_text_with` 可選擇 `Boolean` 或 `QueryExpansion`。

範例使用既有資料庫連線 `db`，建立資料表及全文索引後執行分頁搜尋。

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

Eloquent 查詢與巢狀條件群組也支援此述詞。記錄變更提交後，資料庫更新原生索引。SQLite 使用此述詞時回傳查詢錯誤。

### PostgreSQL {#postgresql-full-text}

將連線驅動設為 `pgsql`。Blueprint 用與查詢相同的文字向量運算式建立 GIN 索引，預設語言組態為英語。下例的 `db` 使用 PostgreSQL 連線。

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

透過 `where_full_text_with` 傳入 `FullTextOptions::Postgres`，可選擇 `Plain`、`Phrase`、`WebSearch` 或 `Raw` 剖析方式。用 `vector: true` 搜尋既有的 `tsvector` 欄位。索引與查詢使用相同的語言組態。PostgreSQL 上的 `where_full_text` 負責篩選，排序由查詢指定。

## 資料庫模型搜尋 {#database-engine}

為 Eloquent 模型實作 `Searchable` 即可搜尋該模型的資料表。用 `FullText` 宣告全文索引欄位，用 `Prefix` 比對前綴，用 `Contains` 比對包含內容。搜尋條件放在同一個條件群組內，模型作用域和附加篩選適用於每筆比對。下例在前一個範例的模型加入 `slug` 欄位。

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

在應用程式內用 `Article::search(term)?` 取得模型連線。用 `with_trashed` 或 `only_trashed` 調整軟刪除篩選。空搜尋詞保留模型的一般篩選。資料庫在寫入交易中維護索引。

```rust
let search = Article::search(term)?.limit(10);
let matches = search.get().await?;
let first = search.first().await?;
let keys = search.keys().await?;
```

`get()` 依搜尋順序傳回模型清單 `Vec`。需要模型集合工廠或自訂集合鍵時，使用 `get_collection()`。`first()` 讀取首筆符合的資料，沒有符合時傳回 `None`。`keys()` 依搜尋順序讀取主鍵，無需裝配模型。主鍵型別使用與型別化 SQL 相同的 `QueryDecode`。`limit` 限制 `get()` 和 `keys()` 的回傳筆數，普通分頁和簡易分頁查詢全部符合的資料。資料庫模型搜尋呼叫 `raw()` 時會傳回不支援操作的錯誤。

兩個搜尋分頁方法都傳回 [`Paginate<P>`](../database/pagination.md)。用 `.page(2)` 覆寫請求頁碼，或用 `.page_name("search_page")` 讀取其他參數。分頁連結保留請求中的搜尋詞與篩選條件，包括重複的篩選鍵。只需要上一頁和下一頁連結時，使用 `simple_paginate` 可以省去總筆數查詢。傳給直接要求 `Future` 的介面時，匯入 `std::future::IntoFuture` 並呼叫 `.into_future()`。

PostgreSQL 模型有全文欄位且未明確指定排序時，先依 `ts_rank` 排序，分數相同時依主鍵遞減。排序在分頁前生效。可用模型的 `full_text_options()` 調整預設全文設定。

### 型別化篩選與排序 {#typed-search-controls}

在 `#[model]` 的欄位上用 `#[search]` 宣告文字比對與欄位權限。單獨使用該標記時採用子字串比對，使用 `prefix` 或 `full_text` 可選擇前綴或全文比對。`filterable` 和 `sortable` 分別宣告欄位可用於型別化篩選與排序。一個欄位可以同時帶兩個標記。模型主鍵一律可以篩選和排序。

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

每次 `filter` 接受一個欄位與值的比較、空值判斷或值清單條件。鏈式呼叫要求每個條件都成立。`when` 只在條件為真時執行閉包。`latest` 和 `oldest` 分別依可排序欄位遞減和遞增排列。無效欄位、運算式和組合條件在執行 SQL 前傳回錯誤。手動實作的模型可用 `ModelMetadata::search_fields` 宣告相同的欄位權限。用資料庫專用的 `order_by_column` 傳入欄位名稱和方向。

### 搜尋範圍與關聯 {#search-scope-and-relations}

覆寫 `Searchable::indexed` 可以限定該模型每次資料庫搜尋參與比對的資料列。方法內使用一般模型查詢條件。範例中的 `Post` 宣告了 `published`、`author` 與 `comments` 欄位，並以 `#[search]` 標記可搜尋的文字。

```rust
use openrust::database::eloquent::{Builder, Searchable};

impl Searchable for Post {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::published.eq(true)).with(Self::author)
    }
}

let posts = Post::search(term)?.with(Post::comments).paginate(10).await?;
```

`with` 接受一個關聯或關聯元組。模型預設預先載入的關聯與 `with` 指定的關聯都會出現在 `get`、`first` 和分頁讀取的結果中。`keys()` 仍只執行主鍵查詢。

`options` 接受 JSON 物件。`options(json!({}))` 維持原本的查詢。只要有一次呼叫傳入非空物件，資料庫引擎就會在執行 SQL 前回傳不支援錯誤。使用 `filter` 和 `limit` 控制資料庫查詢。傳入其他 JSON 型別會立即 panic。

### 宣告搜尋索引 {#declared-index}

用 `#[model(searchable)]` 註冊模型的搜尋宣告，索引名稱預設取模型的資料表名稱。多個模型共用同一張表時，可以用 `index = "published_posts"` 指定不同的索引名稱。`SEARCH_PREFIX` 會加在 `Index::of::<Post>()` 傳回的索引名稱前。資料庫搜尋仍會查詢模型的資料表。應用程式啟動時會回報重複的索引名稱。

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

產生的 `Post::search(term)` 只建立查詢，讀取結果時再解析資料庫連線。`SEARCH_ENGINE` 預設為 `database`。`full_text` 在 MySQL 與 PostgreSQL 使用原生全文比對，在 SQLite 使用不區分大小寫的子字串比對。空白搜尋詞會選取 `indexed` 允許的所有資料列，明確指定的排序優先於相關性。資料庫會將欄位權重保留在索引中繼資料中。

PostgreSQL 模型同時搜尋 `full_text` 與一般文字或前綴欄位時，全文分支可以使用 GIN 索引。兩個分支都套用模型範圍和搜尋篩選條件。同時符合兩個分支的資料列只傳回一次。

使用自訂搜尋文件時，宣告 `#[model(searchable(document = PostDocument))]`，為 `PostDocument` 衍生 `openrust::search::Document` 並實作 `From<&Post>`，再將搜尋標記移到文件中。資料庫只比對名稱對應模型實際資料行的文字欄位。依計算產生的文件欄位篩選或排序會在執行 SQL 前回報錯誤。

### Meilisearch {#meilisearch}

設定 `SEARCH_ENGINE=meilisearch` 可將已宣告的模型搜尋文件儲存到 Meilisearch。`MEILISEARCH_HOST` 預設為 `http://localhost:7700`。啟用驗證的伺服器需要透過 `MEILISEARCH_KEY` 設定 API 金鑰。

```dotenv
SEARCH_ENGINE=meilisearch
MEILISEARCH_HOST=http://127.0.0.1:7700
```

執行 `search:index` 同步文字、篩選和排序欄位，再用 `search:import Post` 匯入既有記錄。索引依 `#[search(weight = …)]` 由高到低排列可搜尋屬性。查詢明確指定的排序優先，同值預設依主鍵遞減排序，已有主鍵排序時沿用查詢設定。`search:index` 返回時索引和設定已就緒。文件寫入和刪除在 Meilisearch 處理對應任務後可見。

模型未宣告應用程式向量時，可以用 `MEILISEARCH_EMBEDDER` 選擇索引中既有的嵌入器。若由 `search:index` 設定嵌入器，請將 `MEILISEARCH_EMBEDDING_SOURCE` 設為 `huggingFace` 或 `openAi`，並設定 `MEILISEARCH_EMBEDDING_MODEL`。`openAi` 也需要 `MEILISEARCH_EMBEDDING_API_KEY`。兩種設定擇一使用。框架管理的嵌入器使用保留名稱 `application`，以模型的可搜尋文字欄位作為輸入。變更或移除受管理的模型後，請執行 `search:index Post`。使用 `semantic()` 或 `hybrid()` 檢索，並以 `min_similarity(...)` 設定排名分數閾值。

選擇 `huggingFace` 時，Meilisearch 負責載入模型並產生文件與查詢向量。例如，Meilisearch 1.15.2 支援 `sentence-transformers/all-MiniLM-L6-v2`。請讓 Meilisearch 執行個體能透過網路存取模型檔案，或提前在該執行個體的模型快取中準備所需檔案。索引和匯入均成功後再開放語意查詢。

對可篩選欄位使用 `is_null()` 或 `is_not_null()` 來尋找空值或非空值。Meilisearch 引擎送出 `IS NULL` 和 `IS NOT NULL`。串接多個 `filter(...)` 可用 AND 組合條件。

### Typesense {#typesense}

設定 `SEARCH_ENGINE=typesense` 並提供伺服器的 `TYPESENSE_API_KEY`。`TYPESENSE_HOST`、`TYPESENSE_PORT` 和 `TYPESENSE_PROTOCOL` 分別預設為 `localhost`、`8108` 和 `http`。

首次寫入會依模型的欄位宣告建立缺少的集合。可在匯入前執行 `search:index` 建立集合，也可用它為既有集合新增宣告的欄位。加到既有集合的欄位為選填。Typesense 依 `#[search(weight = …)]` 計算文字排名，每次請求最多取得 250 筆結果。模型主鍵以文字 `id` 儲存，支援等值和集合篩選，排序時請選擇其他可排序欄位。

Typesense 接受模型宣告了嵌入維度的應用程式向量。其他模型可透過 `TYPESENSE_EMBEDDING_MODEL` 選擇伺服器支援的模型，例如 `ts/all-MiniLM-L12-v2`。匯入既有記錄前先執行 `search:index Post` 設定向量欄位。由 Typesense 產生嵌入時，輸入來自模型的可搜尋文字欄位。使用 `semantic()` 或 `hybrid()` 檢索向量，並用 `min_similarity(...)` 設定相似度閾值。

### Turbopuffer {#turbopuffer}

設定 `SEARCH_ENGINE=turbopuffer` 和 `TURBOPUFFER_API_KEY`。`TURBOPUFFER_REGION` 預設為 `gcp-us-central1`。使用 `TURBOPUFFER_BASE_URL` 可覆寫區域服務位址。

首次寫入會建立缺少的命名空間。`search:index` 傳送宣告的欄位結構，`search:flush` 刪除命名空間。文字查詢依加權 BM25 排名，並依最後一個詞比對前綴。空詞查詢可依一個欄位排序，預設依主鍵遞增。分頁最多回報 10,000 筆符合的記錄。

模型宣告了嵌入維度時，Turbopuffer 使用餘弦距離索引應用程式向量。其他模型可透過 `TURBOPUFFER_EMBEDDING_MODEL` 選擇區域內可用的模型。Turbopuffer 會以宣告的可搜尋文字欄位產生嵌入。`semantic()` 執行最近鄰搜尋，`hybrid().weights(...)` 使用加權倒數排名融合合併文字和向量結果。Turbopuffer 驅動程式會拒絕 `min_similarity(...)`。

### 同步模型寫入 {#synchronize-model-writes}

實作 `openrust::search::Engine`，在 `with_services` 中用 `services.search().extend(...)` 註冊驅動程式工廠，再透過 `SEARCH_ENGINE` 選擇已註冊的名稱。工廠透過 `EngineDefinition::json_settings` 讀取 `search.engines.<name>` 下的應用程式設定，並在首次同步或搜尋時初始化。

### 語意與混合搜尋 {#semantic-and-hybrid-search}

使用 Meilisearch 或支援應用程式向量的自訂引擎時，宣告 `#[model(searchable(embedding(dimensions = 2)))]`，維度須與嵌入服務的輸出一致。在 `with_services` 中以 `services.search().embed_with(...)` 註冊非同步函式。它接收 `Vec<String>`，並依相同順序為每筆輸入傳回一個 `Vector`。預設輸入串接文件的可搜尋文字欄位，可實作 `Searchable::embedding_input` 指定其他文字。文件文字為空時，Meilisearch 會清除向量。

```rust
let matches = Post::search("green travel")
    .hybrid().weights(1.0, 2.0).min_similarity(0.5).get().await?;
```

僅依向量排名時使用 `semantic()`。向 Meilisearch 匯入向量文件前，先執行 `search:index Post`。自訂引擎從搜尋的 `Ranking` 讀取查詢向量，並從寫入文件的 `embedding` 欄位讀取文件向量。嵌入輸入為空時，寫入文件省略該欄位，引擎更新文件時應清除原有向量。模型由引擎產生嵌入時，`Ranking` 中的向量為空，引擎仍會收到搜尋詞。

使用 `SEARCH_ENGINE=database` 時，新增與宣告維度相符且允許空值的 `embedding` 向量欄位。資料庫使用啟用 pgvector 的 PostgreSQL，或支援向量的 MariaDB。執行 `search:import Post` 為既有記錄產生向量。模型寫入在交易提交後同步向量，`SEARCH_QUEUE=true` 將工作交給佇列工作程序。輸入為空會清除向量欄位。語意搜尋的最低餘弦相似度預設為 `0.4`。混合搜尋從兩種排名各取最多 1,000 筆候選，合併後最多傳回 1,000 筆結果。

資料庫混合搜尋的 `keys()` 直接讀取融合排名。`paginate()` 和 `paginate_with()` 預設以排名長度為總數，只載入當前頁的模型。`simple_paginate()` 最多額外載入一個模型來判斷是否有下一頁。

模型寫入會在資料庫交易提交後自動同步。驅動程式收到 `Searchable::indexed` 允許的最新資料列，並刪除已經超出範圍的主鍵。`needs_reindex` 決定更新是否觸發同步。具備索引範圍或自訂搜尋文件的模型預設檢查每次更新，其他模型檢查主鍵與已標記欄位。自動同步失敗會在資料庫寫入後回報，手動同步的錯誤會傳回呼叫端。

批次操作後可用 `search::sync` 同步單一模型、模型清單或查詢傳回的資料列。透過 `search::without_syncing` 包裹模型寫入，可在目前的非同步範圍內暫停自動同步。資料庫引擎直接查詢模型資料表，文字搜尋無須同步文件。

自動同步在派發時監聽 `Created<M>`、`Updated<M>` 和 `Deleted<M>`。符合條件的 `event::fake()` 會攔截事件，阻止該事件觸發索引同步。只需暫停索引同步時使用 `search::without_syncing`。索引寫入等待交易提交，回滾時捨棄。

```rust
use openrust::search;

search::sync(Post::query().filter(Post::published.eq(true))).await?;
```

設定 `SEARCH_QUEUE=true` 可將同步任務送到應用程式的預設佇列。Worker 執行時透過 `indexed` 重新讀取目前的資料列，遇到驅動程式錯誤會重試。同一索引、資料庫連線和主鍵連續發生自動寫入時，後續任務會取代先前仍在等候的任務。應用程式設定 `search.debounce_for` 與 `search.max_wait` 可按秒設定靜默區間和最長等候時間，預設分別為 5 秒和 60 秒。不同主機上的 Worker 需要共用快取才能協調這些任務。明確呼叫 `search::sync` 時，每批最多派發 500 個主鍵，且無須等候靜默區間。

去重記錄保留時間取五分鐘、靜默期的十倍、最長等待時間加靜默期三者中的最大值。最新工作開始執行時只清除等待計時，不縮短記錄保留期。

佇列同步使用實際解析的預設佇列連線。同步連線不寫入防抖快取。佇列替身在交易提交後記錄符合條件的工作，不取代快取中既有的待執行工作。手動派發失敗時，原工作保留其防抖等待期間。

需要更短的靜默視窗時，在呼叫 `search.into_value()?` 前設定 `search.debounce_for = std::time::Duration::from_millis(250).into()`。`debounce_for` 和 `max_wait` 在派送時均保留不足一秒的部分。實際執行時間取決於佇列驅動的時間精度和 Worker 輪詢間隔。

手動同步與匯入不等待靜默視窗。在非同步佇列中，只有帶前綴的索引名稱、資料庫連線和主鍵清單（含順序）均相同，新任務才會取代仍在等待的任務。交易內的派送會等到提交後執行。

### 使用自訂引擎搜尋 {#custom-engine-search}

引擎會收到搜尋詞、型別化篩選與排序、分頁範圍及 JSON 選項。多次呼叫 `options` 時，後傳入的同名鍵會覆寫原值，其他設定會保留。SQL 查詢條件可放在 `Searchable::indexed` 中。可由引擎執行的篩選與排序使用 `filter` 和 `order_by`，亦可使用自訂文件中宣告的欄位。

`get`、`first` 和分頁會依引擎傳回的順序載入模型，包括 `with` 指定的關聯。已刪除或超出 `indexed` 範圍的資料列會跳過。`keys()` 讀取引擎傳回的有序主鍵，`raw()` 讀取引擎原始回應，這兩種方法都不載入模型。一般分頁使用引擎傳回的總數，簡易分頁多讀一個比對項目並略過計數。

### 交易後的索引可見性 {#index-transactions}

PostgreSQL 在同一筆交易中維護資料表與 GIN 索引。寫入交易內的搜尋能看到自身的更新或刪除，其他工作階段在提交前仍看到上次提交的資料。回復會保留先前的搜尋結果。可透過連線的交易嘗試次數參數重試序列化失敗和死結。

### 使用 Artisan 管理索引 {#search-index-commands}

部署時執行 `search:index`，建立或更新所有已註冊模型的索引。傳入模型可單獨同步其索引。`search:import` 使用模型的 `Searchable::indexed` 範圍篩選記錄，並將範圍中的排序替換為主鍵遞增順序後分批匯入。啟用 `SEARCH_QUEUE=true` 時由 Worker 執行各批次。`--fresh` 會在派送或寫入第一批記錄前清空索引。

```shell
cargo run -- artisan search:index
cargo run -- artisan search:import Post --fresh
cargo run -- artisan search:flush posts
cargo run -- artisan search:delete-index old_posts
```

可傳入 Rust 模型名稱、索引名稱或已加前綴的索引名稱。`search:flush` 清除索引中的文件。`search:delete-index` 也接受已停用的索引名稱，並在需要時加上 `SEARCH_PREFIX`。索引不存在時，刪除命令仍會成功。`database` 和 `discard` 驅動會提示沒有獨立索引可管理。

## 搜尋功能 {#search-capabilities}

內建資料庫搜尋支援 MySQL 相容及 PostgreSQL 全文述詞、Eloquent 模型搜尋，以及啟用 pgvector 的 PostgreSQL 或支援向量的 MariaDB 上的向量排名。啟用選用的 Scout 擴充套件後，可以使用它的引擎註冊與模型觀察器。
