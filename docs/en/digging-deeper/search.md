# Search

Database queries and model search contracts are available by default. Enable `search` to load the starter search configuration and compile the Meilisearch, Typesense and Turbopuffer clients. The optional `scout` package reuses these clients.

`config/search.rs` loads `openrust::config::search::Search::from_env(env)?`. Only the selected engine reads its environment settings. For Meilisearch, choose either a named embedder or an embedding source with a model. The `openAi` source also requires an API key. Invalid combinations stop configuration loading.

For a registered driver, set `search.engine = EngineConfig::custom("catalog").json_settings(options)?.into()` before calling `search.into_value()?`. Settings must be serializable so the configuration cache and workers receive the same values.

For process-local Rust options, call `services.search().define_engine(EngineConfig::custom("catalog").settings(options))` in each application. The factory inspects `definition.config()` and borrows `definition.settings::<Options>()?`. A missing or mismatched type returns an error. These objects cannot be written to the configuration cache.

To select the engine and replace all search settings together, pass a `config::search::Search` to `services.search().configure(search)` before first use. This replaces the prefix, queue flag and debounce window too. Register process-local settings in each Worker at startup.

For model observers, queue synchronization and pluggable collection search, see the optional [Scout package](../packages/scout.md).

## Full-text search {#full-text-search}

Use a MySQL-compatible connection and create a full-text index with the same column list as the query. The query builder binds the search text as a parameter. `where_full_text` uses natural language mode. Choose `Boolean` or `QueryExpansion` with `where_full_text_with`.

The example uses an existing database connection named `db`. It creates a table, applies its full-text index, and executes a paginated search.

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

The same predicate is available on Eloquent queries and nested condition groups. Changes to records update the native index when committed. SQLite returns a query error for this predicate.

### PostgreSQL {#postgresql-full-text}

Set the connection driver to `pgsql`. Blueprint creates a GIN index with the same text-vector expression used by the query. English is the default configuration. This example uses `db` as the PostgreSQL connection.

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

Use `FullTextOptions::Postgres` with `where_full_text_with` for `Plain`, `Phrase`, `WebSearch`, or `Raw` query parsing. Set `vector: true` to search existing `tsvector` columns. Use the same language configuration on the index and query. On PostgreSQL, `where_full_text` filters rows and leaves sorting to the query.

## Database model search {#database-engine}

Implement `Searchable` on an Eloquent model to search its own table. Declare indexed columns with `FullText`, prefix matches with `Prefix`, and substring matches with `Contains`. All search alternatives are grouped, so model scopes and extra filters apply to every match. Add the `slug` column to the indexed model in the previous example.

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

Within the application, use `Article::search(term)?` to resolve the model’s connection. Use `with_trashed` or `only_trashed` to change soft-delete filtering. A blank term keeps the model’s regular filters. The database maintains the index as part of the write transaction.

```rust
let search = Article::search(term)?.limit(10);
let matches = search.get().await?;
let first = search.first().await?;
let keys = search.keys().await?;
```

`get()` returns a `Vec` of models in search order. Use `get_collection()` for the model’s collection factory and custom collection keys. `first()` reads one match or returns `None`. `keys()` reads the ordered primary keys without loading models. The key type uses the same `QueryDecode` trait as typed SQL. `limit` caps `get()` and `keys()`, while numbered and simple pagination consider all matches. `raw()` returns an unsupported-operation error for database model search.

Both search pagination methods return [`Paginate<P>`](../database/pagination.md). Use `.page(2)` to override the request's page or `.page_name("search_page")` to read a different parameter. Links keep the request's search term and filters, including repeated filter keys. Use `simple_paginate` for previous and next links without a total count. Use `.into_future()` with `std::future::IntoFuture` when passing a pending page to an API that requires `Future` directly.

PostgreSQL model searches with full-text columns use `ts_rank` followed by descending primary key when no explicit sort is supplied. Both the rank and the tie-breaker apply before pagination. Override the default full-text settings on a model with `full_text_options()`.

### Typed filters and sorting {#typed-search-controls}

Declare searchable text and field permissions on a `#[model]` with `#[search]`. A bare mark performs substring matching. Use `prefix` or `full_text` to select the matching strategy. Use `filterable` and `sortable` to authorize typed filters and sorting. A field can have both marks. The model’s primary key can always be filtered or sorted.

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

Each `filter` takes one comparison with a value, null check, or membership test with a value list. Chain calls to require every condition. `when` applies the closure only when the condition is true. Use `latest` and `oldest` for descending and ascending order on an eligible column. Invalid fields, expressions, and combined conditions fail before SQL runs. For manually implemented models, `ModelMetadata::search_fields` declares the same field permissions. Pass a column name and direction to the database-specific `order_by_column` method.

### Search scope and relations {#search-scope-and-relations}

Override `Searchable::indexed` to set which rows participate in every database search for the model. Use regular model conditions inside this method. This example assumes `Post` declares the `published`, `author`, and `comments` fields and marks its searchable text with `#[search]`.

```rust
use openrust::database::eloquent::{Builder, Searchable};

impl Searchable for Post {
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query.filter(Self::published.eq(true)).with(Self::author)
    }
}

let posts = Post::search(term)?.with(Post::comments).paginate(10).await?;
```

`with` accepts a relation or a tuple of relations. Both the model’s default eager loads and the relations requested with `with` apply to `get`, `first`, and paginated results. `keys()` still issues only the primary-key query.

Pass a JSON object to `options`. `options(json!({}))` leaves the query unchanged. The database engine returns an unsupported-operation error before executing SQL if any call supplied a nonempty object. Use `filter` and `limit` for database query controls. Passing a JSON value other than an object causes an immediate panic.

### Declare a searchable index {#declared-index}

Use `#[model(searchable)]` to register a model for search. The model’s table name is the default index name. Set `index = "published_posts"` to give it a different name when several models share a table. `SEARCH_PREFIX` prefixes the name returned by `Index::of::<Post>()`. Database searches continue to use the model’s table. Application boot reports duplicate index names.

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

The generated `Post::search(term)` builds the query, and the result methods resolve the connection. `SEARCH_ENGINE` defaults to `database`. MySQL and PostgreSQL use native full-text matching for `full_text`; SQLite uses a case-insensitive substring match. Blank terms select all rows allowed by `indexed`, and an explicit sort takes precedence over relevance. The database keeps field weights as index metadata.

When a PostgreSQL model mixes `full_text` with plain or prefix fields, the database can use the GIN index for the full-text branch. Both branches apply the model scope and search filters. A record that matches both appears once in the results.

For a custom index document, use `#[model(searchable(document = PostDocument))]`, derive `openrust::search::Document` on `PostDocument`, and implement `From<&Post>` for it. Move the search marks to the document. The database matches only marked text fields whose names correspond to actual model columns. Filtering or sorting on a computed document field returns an error before SQL runs.

### Meilisearch {#meilisearch}

Set `SEARCH_ENGINE=meilisearch` to store a declared model's search documents in Meilisearch. `MEILISEARCH_HOST` defaults to `http://localhost:7700`. Set `MEILISEARCH_KEY` to the server's API key when authentication is enabled.

```dotenv
SEARCH_ENGINE=meilisearch
MEILISEARCH_HOST=http://127.0.0.1:7700
```

Run `search:index` to synchronize text, filter and sort fields, then use `search:import Post` for existing records. The index orders searchable attributes by descending `#[search(weight = …)]`. An explicit sort takes priority and breaks ties by descending primary key unless the query already sorts by that key. Index creation and settings changes are ready when `search:index` returns. Document writes and deletions become visible after Meilisearch processes their tasks.

For models without application-provided vectors, set `MEILISEARCH_EMBEDDER` to the name of an existing embedder on the index. To let `search:index` configure the embedder, set `MEILISEARCH_EMBEDDING_SOURCE` to `huggingFace` or `openAi` and set `MEILISEARCH_EMBEDDING_MODEL`. `openAi` also requires `MEILISEARCH_EMBEDDING_API_KEY`. Choose one configuration. The managed embedder uses the reserved name `application` and the model's searchable text fields. Run `search:index Post` after changing or removing the managed model. Use `semantic()` or `hybrid()` to search, and `min_similarity(...)` to set a ranking score threshold.

With `huggingFace`, Meilisearch loads the model and generates vectors for documents and queries. For example, Meilisearch 1.15.2 supports `sentence-transformers/all-MiniLM-L6-v2`. Give the Meilisearch instance network access to the model files or preload them in its model cache. Enable semantic queries after the index and import commands succeed.

Use `is_null()` and `is_not_null()` on a filterable field to search for null or non-null values. The Meilisearch engine sends `IS NULL` and `IS NOT NULL`. Chain separate `filter(...)` calls to combine conditions with AND.

### Typesense {#typesense}

Set `SEARCH_ENGINE=typesense` and provide the server's `TYPESENSE_API_KEY`. The defaults for `TYPESENSE_HOST`, `TYPESENSE_PORT`, and `TYPESENSE_PROTOCOL` are `localhost`, `8108`, and `http`.

The first write creates a missing collection from the model's field declarations. Run `search:index` to create a collection before importing or add newly declared fields to an existing one. New fields are optional in an existing collection. Typesense applies `#[search(weight = …)]` to text ranking and reads large result windows in requests of up to 250 hits. It stores model keys as text `id` values. Use equality or set filters on the key, and choose another sortable field for ordering.

Typesense accepts application vectors for models that declare embedding dimensions. For other models, set `TYPESENSE_EMBEDDING_MODEL` to a model supported by your Typesense server, such as `ts/all-MiniLM-L12-v2`. Run `search:index Post` to set up the vector field before importing existing rows. Typesense uses the model's searchable text fields as input when it generates embeddings. Use `semantic()` or `hybrid()` to query vectors and `min_similarity(...)` to set a similarity threshold.

### Turbopuffer {#turbopuffer}

Set `SEARCH_ENGINE=turbopuffer` and `TURBOPUFFER_API_KEY`. The default `TURBOPUFFER_REGION` is `gcp-us-central1`. Use `TURBOPUFFER_BASE_URL` to override the regional endpoint.

The first write creates a missing namespace. `search:index` sends the declared field schema and `search:flush` deletes the namespace. Text queries rank by weighted BM25 and match prefixes of the final term. A blank query can order by one field and defaults to ascending primary key. Pagination reports up to 10,000 matching rows.

For a model with declared embedding dimensions, Turbopuffer indexes application vectors using cosine distance. For other models, set `TURBOPUFFER_EMBEDDING_MODEL` to a model available in your region. Turbopuffer uses the declared searchable text fields as embedding input. `semantic()` uses nearest-neighbor search, and `hybrid().weights(...)` combines text and vector results using weighted reciprocal rank fusion. The driver rejects `min_similarity(...)` for Turbopuffer.

### Synchronize model writes {#synchronize-model-writes}

Implement `openrust::search::Engine` and register its factory with `services.search().extend(...)` in `with_services`. Select the registered name in `SEARCH_ENGINE`. The factory reads its application settings from `search.engines.<name>` through `EngineDefinition::json_settings` and initializes on the first sync or search.

### Semantic and hybrid search {#semantic-and-hybrid-search}

With Meilisearch or a custom engine that accepts application vectors, declare `#[model(searchable(embedding(dimensions = 2)))]` with the dimensions returned by your embedding provider. In `with_services`, register an async function with `services.search().embed_with(...)`. It takes a `Vec<String>` and returns one `Vector` per input in the same order. The default document input joins the searchable text fields. Implement `Searchable::embedding_input` to supply different text. Blank document text clears the vector in Meilisearch.

```rust
let matches = Post::search("green travel")
    .hybrid().weights(1.0, 2.0).min_similarity(0.5).get().await?;
```

Use `semantic()` for vector ranking alone. Run `search:index Post` before importing vector documents into Meilisearch. A custom engine receives the query vector in `Ranking` and the document vector in the `embedding` field during writes. A write with blank embedding input omits that field, so clear any stored vector when applying that write. When the model leaves embedding to the engine, `Ranking` carries no vector and the engine receives the query text.

With `SEARCH_ENGINE=database`, add a nullable `embedding` vector column with the declared dimensions. Use PostgreSQL with pgvector or MariaDB with vector support. Run `search:import Post` to populate existing rows. Model writes synchronize the vector after commit, and `SEARCH_QUEUE=true` delegates that work to a queue worker. Blank input clears the column. Semantic search defaults to a minimum cosine similarity of `0.4`. Hybrid search combines up to 1,000 candidates from each ranking and returns at most 1,000 results.

For database hybrid search, `keys()` reads the fused ranking directly. `paginate()` and `paginate_with()` use its length as the default total and load only the current page of models. `simple_paginate()` loads at most one extra model to detect the next page.

Model writes automatically sync after the database transaction commits. The driver receives the latest rows allowed by `Searchable::indexed` and removes keys that no longer match. `needs_reindex` controls whether an update triggers a sync. For models with an index scope or a custom document, the default checks all updates. For other models, the default checks the primary key and the marked fields. An automatic sync failure is reported after the database write, and an explicit sync returns its error to the caller.

Call `search::sync` with a model, a model list, or a query to index rows changed through bulk operations. Wrap model writes in `search::without_syncing` to suppress automatic sync within that async scope. The database engine reads the table directly and requires no document sync for text search.

Automatic synchronization listens to `Created<M>`, `Updated<M>` and `Deleted<M>` at dispatch time. A matching `event::fake()` intercepts the event before index synchronization. Use `search::without_syncing` to mute indexing alone. The index write waits for commit and is discarded on rollback.

```rust
use openrust::search;

search::sync(Post::query().filter(Post::published.eq(true))).await?;
```

Set `SEARCH_QUEUE=true` to send sync jobs to the application's default queue. The Worker reloads the current row through `indexed` when it processes the job, and retries if the driver fails. Repeated automatic writes for the same index, database connection, and key replace earlier waiting work. The application settings `search.debounce_for` and `search.max_wait` set the quiet period and maximum wait in seconds. They default to 5 and 60 respectively. Workers on different hosts need a shared cache for this coordination. Explicit `search::sync` queues chunks of up to 500 keys without the quiet period.

The debounce record lasts at least five minutes, ten times the quiet period, or the maximum wait plus the quiet period, whichever is longest. Starting the latest job clears the waiting timer without shortening that retention period.

Queued synchronization uses the resolved default queue connection. Synchronous connections skip the debounce cache. A queue fake records matching jobs after commit without replacing pending jobs in that cache. If a manual dispatch fails, the previous pending job keeps its debounce window.

For a shorter window, set `search.debounce_for = std::time::Duration::from_millis(250).into()` before calling `search.into_value()?`. Both `debounce_for` and `max_wait` retain fractional seconds through dispatch. Actual delivery depends on the queue driver and Worker polling interval.

Manual syncs and imports do not wait for the quiet period. On asynchronous queues, a newer job replaces a pending job only for the same prefixed index, database connection and ordered list of keys. Dispatch inside a transaction waits for commit.

### Search through a custom engine {#custom-engine-search}

The engine receives the terms, typed filters and sorting, pagination window, and JSON options. Later calls to `options` replace matching keys and keep the other settings. To express a SQL constraint, put it in `Searchable::indexed`. Use `filter` and `order_by` for conditions and ordering the engine can apply, including fields declared on a custom document.

`get`, `first`, and paginated reads load models in the order returned by the engine, including any relations requested with `with`. Rows that have been deleted or no longer match `indexed` are skipped. `keys()` reads the engine’s ordered primary keys, and `raw()` reads its original response. Both methods run without loading models. Numbered pagination uses the engine’s total. Simple pagination requests an extra match and skips counting.

### Index visibility after a transaction {#index-transactions}

PostgreSQL updates the table and GIN index in the same transaction. A search inside the write transaction sees its own update or delete. Other sessions see the previous committed rows until the transaction commits. A rollback preserves the previous search results. Use the connection's transaction attempts setting to retry serialization failures and deadlocks.

### Manage indexes with Artisan {#search-index-commands}

Run `search:index` during deployment to create or update every registered model index. Pass a model to sync one index. Use `search:import` to import records in primary-key batches. The model's `Searchable::indexed` scope selects the records, and the importer replaces any ordering from that scope with ascending primary-key order. With `SEARCH_QUEUE=true`, a worker imports each batch. `--fresh` clears the index before any batch is dispatched or written.

```shell
cargo run -- artisan search:index
cargo run -- artisan search:import Post --fresh
cargo run -- artisan search:flush posts
cargo run -- artisan search:delete-index old_posts
```

Pass the Rust model name, its index name, or the prefixed index name. `search:flush` removes documents. `search:delete-index` also accepts the name of a retired index and adds `SEARCH_PREFIX` if needed. Deleting an absent index succeeds. The `database` and `discard` drivers report that they have no separate index to manage.

## Search capabilities {#search-capabilities}

The built-in database search supports MySQL-compatible and PostgreSQL full-text predicates, Eloquent model search, and vector ranking on PostgreSQL with pgvector or MariaDB with vector support. Enable the optional Scout package to use its engine registry and model observers.
