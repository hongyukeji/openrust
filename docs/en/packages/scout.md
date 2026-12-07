# Scout

Scout connects Eloquent models to search engines, model lifecycle synchronization and queue workers. The bundled `collection` engine searches model data in memory; `null` disables search. Applications can register additional engines.

## Installation {#installation}

Enable `"scout"` in the application's `Cargo.toml` `[features].default`, keeping existing features when using `./artisan`. Package discovery loads `ScoutServiceProvider`. The package owns its configuration and creates no search tables.

```sh
./artisan vendor:publish --tag=scout-config
```

Published Rust configuration must be connected to the compiled application loader and rebuilt. Publishing preserves existing files; cached configuration bypasses package environment reads. No additional application Provider or configuration is installed in the default skeleton.

## Configuration {#configuration}

`SCOUT_DRIVER` defaults to `collection`; `SCOUT_PREFIX` defaults to an empty string. `SCOUT_QUEUE`, `SCOUT_AFTER_COMMIT`, `SCOUT_SOFT_DELETE` and `SCOUT_IDENTIFY` default to `false`. Import chunks default to 500. Configure a queue connection and name with `scout.queue = {"connection":"database","queue":"search"}` in compiled configuration, or set it to `true` to use the native default queue.

Collection searches use the model's PostgreSQL, MySQL or SQLite connection. They fetch all matching database candidates and filter `to_searchable_array` using case-insensitive substring matching. Empty queries retain eligible models, whitespace is literal, and `"0"` is a search term. This engine is intended for modest datasets.

Set `SCOUT_DRIVER=database` to run text matching, filters, sorting and pagination through the model’s SQL connection. Implement `database_search_columns()` with `openrust::database::eloquent::SearchColumn` to declare `Contains`, `Prefix` or `FullText` columns. When the declaration is empty, the engine uses the keys of `to_searchable_array()` on a fresh model as literal substring columns. Use persisted columns and declare full-text indexes for MySQL or PostgreSQL. SQLite matches full-text columns by substring. Use `database_full_text_options()` to supply the framework’s full-text options. Text indexing and flush leave the model table intact.

On PostgreSQL, `options(...)` accepts `language`, `mode` (`plain`, `phrase`, `websearch`, or `raw`), `vector` for stored `tsvector` columns, and `rank` (`ts_rank` or `ts_rank_cd`). To match misspellings, install `pg_trgm` on the connection's search path and set `trigram` to a column name or an array of column names. The default `trigram_mode` is `fallback`, which checks for exact text matches across the filtered result set before retrying. Use `blend` to include similar matches and combine their scores with the full-text score. MySQL and MariaDB accept `mode: "boolean"` and `expanded: true` through `options(...)`.

On PostgreSQL with pgvector or MariaDB with vector support, add a nullable vector column and return its dimension from `database_embedding_dimensions()`. Override `searchable_embedding_column()` if the column has a different name from `embedding`. `to_searchable_embedding()` can return `SearchEmbedding::Text` or `SearchEmbedding::Vector`. Its default joins searchable strings, and `None` clears a stored vector. Register query embeddings with `services.search().embed_with(...)`. Use `semantic(Some(0.75))` or `hybrid(1.0, 2.0, Some(0.75))` to rank matches. The default cosine threshold is `0.4`. Scout writes vectors on model index updates, including Artisan imports and queued updates.

## Algolia {#algolia}

Set `SCOUT_DRIVER=algolia`, `ALGOLIA_APP_ID`, and `ALGOLIA_SECRET`. Use `ALGOLIA_BASE_URL` for a custom endpoint. `ALGOLIA_BATCH_SIZE` controls how many records are sent with each indexing request. Algolia stores the Scout key as a string in `objectID` and creates the index on the first write. `scout:flush` clears its records and `scout:delete-index` deletes the index.

Scout uses Algolia’s read and write hosts and tries backup hosts after connection failures, timeouts, and server errors. For a custom endpoint, set `ALGOLIA_FALLBACK_URLS` to a comma-separated list of backup URLs. `ALGOLIA_CONNECT_TIMEOUT`, `ALGOLIA_READ_TIMEOUT`, and `ALGOLIA_WRITE_TIMEOUT` default to 2, 5, and 30 seconds. `ALGOLIA_MAX_RATE_LIMIT_RETRIES` defaults to 3 and controls retries on the same host after HTTP 429.

Configure index settings by index name or registered model alias in `scout.algolia.index-settings`. Apply them with `scout:sync-index-settings --driver=algolia`. For soft-deleting models with `SCOUT_SOFT_DELETE=true`, this command adds `filterOnly(__soft_deleted)` to the faceting attributes. Add application filters to the index settings before searching.

Use `within(...)` to select an index or a replica configured for a different sort order. Use `paginate_raw` to read Algolia's `hits` and `nbHits`. Ranking details requested with `getRankingInfo` are available in the model's `scout_metadata()`.

## Meilisearch {#meilisearch}

Set `SCOUT_DRIVER=meilisearch` and configure `MEILISEARCH_HOST` and `MEILISEARCH_KEY`. The host defaults to `http://localhost:7700`. Scout uses its own driver selection and index prefix. In compiled configuration, set `scout.meilisearch.index-settings` by the resolved index name or registered model alias. Use Meilisearch settings such as `searchableAttributes`, `filterableAttributes`, and `sortableAttributes`.

Run `./artisan scout:index Article --key=id` to create the index and apply its settings. If the model uses soft deletes and `SCOUT_SOFT_DELETE=true`, the command adds `__soft_deleted` to the filterable attributes. Run `./artisan scout:import Article` to publish existing models. The service processes document writes asynchronously. Scout reads from `searchable_as()` or an explicit `within(...)` and writes to `indexable_as()`.

Text queries support filters, ordering and raw or model pagination. Use `query(callback)` to customize model loading and `with_raw_results` to transform the provider response. When `options(...)` specifies `attributesToRetrieve`, Scout also requests the model key for mapping.

Run `./artisan scout:sync-index-settings --driver=meilisearch` to apply all configured index settings. When the option is omitted, Artisan uses the default Scout driver. The command resolves registered aliases and applies the index prefix to literal names.

For semantic search, set `scout.meilisearch.model-settings` using the model’s full Rust type name as the key. Under `embedding`, set `embedder` to the matching Meilisearch embedder name. Use `driver: "meilisearch"` for embeddings generated by the service. For an application-generated embedder (the default), set a positive `dimensions` value, configure the index embedder as `userProvided`, and register the embedding function with `services.search().embed_with(...)`. The Scout model’s `to_searchable_embedding()` can supply text or a precomputed vector.

Use `semantic(Some(0.8))` or `hybrid(1.0, 3.0, Some(0.8))`. Pass `options(...)` with a `vector` array to supply a query embedding directly. Request `showRankingScore` and read `_rankingScore` from the raw hit.

Meilisearch adds underscore-prefixed hit fields such as `_rankingScore` to the models returned by `get()`, `first()`, model pagination, and `cursor()`. Read them with `model.scout_metadata()`. Set custom metadata with `model.with_scout_metadata(key, value)` to include it in a Meilisearch document. Scout metadata stays with the model instance and is separate from Eloquent attributes and their JSON representation.

## Typesense {#typesense}

Set `SCOUT_DRIVER=typesense` and configure `TYPESENSE_API_KEY`, `TYPESENSE_HOST`, `TYPESENSE_PORT`, and `TYPESENSE_PROTOCOL`. Scout uses `localhost:8108` over HTTP by default. In `scout.typesense.client-settings`, supply an API key, ordered `nodes`, and an optional preferred `nearest_node`. Configure a reverse-proxy prefix with `TYPESENSE_PATH` or the node `path`. Scout retries a failed node after `healthcheck_interval_seconds`. Use `num_retries`, `connection_timeout_seconds`, and `retry_interval_seconds` to tune failover.

Under `scout.typesense.model-settings`, use the model’s full Rust type name as the key. Define `collection-schema.fields` and set `search-parameters.query_by` to a comma-separated list of text fields. Models can override the schema through `typesense_collection_schema()` and add options through `typesense_search_parameters()`.

`scout:import` and model synchronization create the collection on the first write. Typesense stores the Scout key as a string `id`. Use another sortable field to order results. `scout:flush` drops the model’s collection, and `scout:delete-index` accepts a registered alias or index name. Use `within(...)` to query a named collection and `paginate_raw` to inspect the provider response.

Configure the vector field under the model’s `embedding` settings. Set `attribute` to the vector field name. The default `application` driver requires a positive `dimensions` value and uses the function registered with `services.search().embed_with(...)`. The model’s `to_searchable_embedding()` can return text or a precomputed vector. For `driver: "typesense"`, define a `float[]` field and its `embed` settings in the collection schema so Typesense generates embeddings.

Use `semantic(Some(0.8))` or `hybrid(1.0, 3.0, Some(0.8))`. Supply a precomputed query with `options(...)` and a `vector` array. Hybrid search requires at least one text field in `query_by`. The raw hit includes `vector_distance` when Typesense reports it.

## Turbopuffer {#turbopuffer}

Set `SCOUT_DRIVER=turbopuffer`, `TURBOPUFFER_API_KEY`, and `TURBOPUFFER_REGION`. The default region is `gcp-us-central1`. `TURBOPUFFER_BASE_URL` can point to a custom endpoint.

In `scout.turbopuffer.model-settings`, key each entry by the model’s full Rust type name. Set `searchable-attributes` to a list of BM25 fields or an object mapping fields to weights. Use `schema` to define other namespace attributes. Scout creates the namespace on the first write. `scout:flush` drops the namespace and `scout:delete-index` accepts an alias or an index name.

Use `paginate_raw` to inspect rows and the matching count. Native `filters` in `options(...)` are combined with Scout filters. Empty queries accept one sort field. Full-text queries use BM25 ranking.

For vector search, configure `embedding.attribute` in the model settings. The default `application` driver uses `dimensions` and the function registered with `services.search().embed_with(...)`. Use `driver: "turbopuffer"` with a string attribute whose schema includes `embed` to generate embeddings in the service. Use `semantic(None)` for vector search or `hybrid(1.0, 2.0, None)` to combine BM25 and vector rankings with weighted RRF. The model exposes the provider score as `_turbopuffer_dist` in `scout_metadata()`. `TURBOPUFFER_TIMEOUT`, `TURBOPUFFER_CONNECT_TIMEOUT`, and `TURBOPUFFER_RETRIES` control transport retries. The timeout values are in seconds.

## Searchable Models {#searchable-models}

Implement `openrust_scout::Searchable` on an existing `Model + Clone`. Its default `to_searchable_array` uses `to_array`; override it to choose fields. `should_be_searchable` controls eligibility; `search_index_should_be_updated` controls automatic updates.

```rust
use openrust_scout::{EngineManager, Searchable};

impl Searchable for Article {}

// Inside the application's Provider boot method:
app.make::<EngineManager>().await?
    .register::<Article>(app, "Article").await?;
```

Explicit registration replaces dynamic PHP trait boot and supplies the model alias used by commands. Keep business models in the application. `boot_searchable(app)` can register a model under its full Rust type name. `searchable_as` applies the prefix to the table name; `indexable_as`, `get_scout_key` and `get_scout_key_name` can be overridden. Custom string keys should also return `ModelKeyType::String` from `get_scout_key_type`.

The native observer handles saves, deletes, force deletes and restores. With `after_commit=true`, synchronization waits for the outer transaction; rolled-back callbacks are discarded. With it disabled, an external engine may observe changes before rollback. `soft_delete=true` retains soft-deleted models for indexing and excludes them from ordinary searches.

## Searching {#searching}

Call the model API inside a bootstrapped HTTP, Artisan or Worker lifecycle.

```rust
let page = Article::search("rust")?
    .where_in("category", vec![1_i64.into(), 2_i64.into()])
    .order_by("id", "asc")
    .paginate(15, 1).await?;
```

Use `where(field, operator, value)`, `where_in`, `where_not_in`, `order_by`, `order_by_desc`, `latest`, `oldest` and `take`. Rust's explicit operator argument replaces PHP's overloaded two-argument `where`. Without explicit ordering, collection results use descending Scout key order. `with_trashed` and `only_trashed` control soft-deleted results. Pagination requires positive page sizes and uses native paginator types; collection pagination counts all matching models even when `take` is present.

`raw` returns ordered IDs, total and provider-specific JSON. `keys`, `first`, `get`, `paginate` and `simple_paginate` return IDs, models or pages. `cursor` is a stream: collection matching first determines IDs, then native SQL streams the mapped models in result order. `query(callback)` modifies the model-loading query; `callback` replaces collection's initial database constraints; `with_raw_results` modifies results before model mapping. Callbacks return `Result` and preserve errors. `within` and `options` are available to custom engines; collection does not maintain named indexes.

`with_raw_results` can change which models a page contains. Numbered and simple model pagination use the engine’s original total. When `paginate` has a `query(callback)`, it counts the model rows matched by the callback and uses `take` to cap any additional engine key lookup.

Use `paginate_raw(per_page, page)` or `simple_paginate_raw(per_page, page)` for the provider’s paginated response. `results()` exposes its IDs, total, and original provider structure. `pagination()` exposes page metadata and links. When serialized as JSON, `data` contains the provider payload, including any changes made by `with_raw_results`. Raw pagination uses the adjusted total. With `query(callback)`, numbered raw pagination counts matching model rows while keeping the provider’s page data. To resolve the page from a named request parameter, use `paginate_raw_with` or `simple_paginate_raw_with` with `None` and `PaginatorOptions { page_name: Some("hits"), ..Default::default() }`.

## Synchronization and Queues {#synchronization}

`searchable`, `unsearchable`, `searchable_sync` and `unsearchable_sync` operate on a model. Import `SearchableCollection` to use the same methods on native Eloquent collections. Sync variants bypass the queue. Queue updates reload current model data; queued deletions carry keys so deletion still works after the row disappears.

Run the normal [queue worker](../digging-deeper/queues.md) for the configured connection and queue. Register searchable models during each application boot so fresh Worker processes know their job handlers. Queue failures use native retry and failure handling. The collection engine needs no worker for search itself.

Use `disable_search_syncing` and `enable_search_syncing` for application-level control of a model type. `without_syncing_to_search(future)` temporarily suppresses automatic synchronization in the current async call chain and restores it after nested calls or cancellation. Manual `searchable` calls remain explicit requests.

## Commands {#commands}

```sh
./artisan scout:import Article
./artisan scout:import Article --fresh --chunk=500
./artisan scout:flush Article
./artisan scout:index Article --key=external_id
./artisan scout:delete-index old_articles
```

`scout:index` and `scout:delete-index` use the configured default Scout driver. A registered model alias resolves through `Searchable::indexable_as()`. A literal index name receives `SCOUT_PREFIX` unless it already starts with that prefix. Use `--key` or `-k` to pass the primary key to the engine when creating an index. The built-in collection, database and null drivers have no separate index to create or delete. Engine errors cause a nonzero exit status.

`scout:import` respects model eligibility and the configured queue; `--fresh` flushes the engine before importing, and `-c` is the short form of `--chunk`. `scout:flush` clears only engine state. Unknown model aliases and zero chunk sizes fail explicitly. Use `./main artisan` after deployment.

Use `Searchable::make_all_searchable(Some(chunk))` for model-driven bulk imports. It shares the command import pipeline: `make_all_searchable_using` constrains the query, `should_be_searchable` filters models, and the configured soft-delete and queue rules apply. Omit the chunk with `None` to use configuration; an explicit zero fails. Keep these model hooks instead of implementing a second pagination loop.

## Custom Engines {#custom-engines}

For commands using literal index names, also register the driver with `manager.manage_indexes_using::<Article>("custom")`. This supplies the typed engine used for index management when there is no model alias. The engine receives the resolved name and creation options, including `primaryKey` when supplied.

Implement `engines::Engine<Article>` and register an instance with `manager.extend::<Article>("custom", engine)`. Select it through `scout.driver` or the model's `scout_driver`. Engines receive typed models and `Builder` settings, return `SearchResults`, and preserve errors through `ScoutFuture`. Search result IDs map back to native models in engine order. Each application owns its engine registrations; custom engines provide their own network clients, credentials, index settings and consistency guarantees.

Override `Searchable::searchable_using` when a model must select its engine directly. Implementations can resolve a registered engine through `Self::scout_manager()`. Scout calls the hook for queries, indexing, removal and Artisan flush. Workers resolve the hook after restoring models or deletion keys. For queued removal, base engine selection on model type, connection or key so it also works after the row disappears.
