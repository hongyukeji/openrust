# Eloquent: Getting Started

## Generating Model Classes

Run `./artisan make:model Flight` to generate `app/models/flight.rs`. Declare `mod flight;` in `app/models/mod.rs`, expose the `models` module from `app/mod.rs`, and rebuild. Use `--force` to replace the generated file. A Rust model declares a table in `ModelMetadata` and holds a `ModelState` for each instance.

```rust
use openrust::database::eloquent::{Model, ModelMetadata, ModelState};

pub struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("flights")
            .fillable(&["name", "active"])
            .soft_deletes("deleted_at");
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
```

`get_fillable()` and `get_guarded()` expose the declared mass-assignment lists. `Model::is_unguarded()` reports the current bypass scope; `Model::unguarded(future)` restores guards when the future completes, fails, or is cancelled, and does not affect other tasks. `get_deleted_at_column()` returns the configured soft-delete column as `Option<&str>`, or `None` when soft deletes are disabled.

## Eloquent Model Conventions

The defaults are the `id` primary key, an incrementing identifier, and `created_at` and `updated_at` timestamps. Use `primary_key`, `incrementing`, `timestamps`, or `connection` on `ModelMetadata` to configure the model. Declare the columns that may be mass assigned with `fillable`.

### UUID and ULID keys {#uuid-and-ulid-keys}

Choose `UniqueId::Uuid` for UUIDv7 or `UniqueId::Ulid` for lowercase ULIDs. By default the primary key is generated and treated as a non-incrementing string. Use `unique_ids` to choose the generated columns. On insertion, Eloquent fills empty values after `Saving` and before `Creating`, and preserves supplied non-empty values. Replication drops these columns so a new insert can generate fresh identifiers. Model binding returns 404 for malformed identifiers on these columns.

```rust
use openrust::database::eloquent::{ModelMetadata, UniqueId};

static TICKET: ModelMetadata = ModelMetadata::new("tickets")
    .unique_id(UniqueId::Uuid)
    .unique_ids(&["id", "reference"]);
```

### Refreshing attributes after writes {#refreshing-attributes-after-writes}

Declare database-managed columns with `ModelMetadata::refreshes`. After an insert or an update that writes changes, Eloquent reads those columns from the write connection before calling `Created` or `Updated` listeners. Explicit transactions read back on the same transaction. Replication omits these columns so the database can compute their values for the new row.

```rust
use openrust::database::eloquent::ModelMetadata;

static ARTICLE: ModelMetadata = ModelMetadata::new("articles")
    .fillable(&["title"])
    .refreshes(&["title_length"]);
```

## Declaring models with typed fields {#declared-model-fields}

Use `#[model]` to declare the Rust types of database columns and relationship fields. The macro uses the plural snake-case table name unless you set `table`. Rename a column with `#[column("...")]`, or mark a nonstandard primary key with `#[key]`. A query that returns declared models needs to select the declared columns. Missing columns and incompatible values surface as query errors.

By default, declared model queries select their named columns from the model table or its current alias. A migration that adds an undeclared column keeps the result shape of an existing PostgreSQL prepared model query stable. Select an extra column explicitly to include it in the model attributes.

```rust
use openrust::database::DatabaseResult;
use openrust::model::{HasMany, model};

#[model]
struct Author {
    id: i64,
    #[has_many]
    posts: HasMany<Post>,
}

#[model]
struct Post {
    id: i64,
    author_id: i64,
    score: Option<i64>,
}

async fn author_scores(id: i64) -> DatabaseResult<(u64, i64)> {
    let author = Author::query()
        .with_count(Author::posts)
        .with_sum(Author::posts, Post::score)
        .find_or_fail(id)
        .await?;
    Ok((author.posts.count(), author.posts.sum(Post::score)))
}
```

Use the relation method as the argument to `with` or `with_count`, and read the resulting relationship from the field of the same name. Use `is_loaded` or `try_loaded` before reading records that may have been omitted. An aggregate can be read without loading the relation. On a loaded model, edit a scalar field and call `save()` to persist the change.

## Retrieving Models

On a model declared with `#[model]`, call `query()` to start a query. Call `all().await?` to read all scoped models as a `Vec`, `find(id).await?` to look up one key, or `find_many(keys).await?` to read the matches for several keys. `find_or_fail` returns `DatabaseError::ModelNotFound` for an absent model. These methods are available on the model itself. For a manual `Model` implementation, use `Flight::query()?` or `Flight::query_on(connection)` with the `Model` trait in scope.

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "flights")]
pub struct ScheduledFlight {
    pub id: i64,
    pub active: bool,
}

pub async fn selected_flights(ids: &[i64]) -> DatabaseResult<Vec<ScheduledFlight>> {
    ScheduledFlight::find_many(ids).await
}

pub async fn first_active_flight() -> DatabaseResult<Option<ScheduledFlight>> {
    ScheduledFlight::first_where(ScheduledFlight::active.eq(true)).await
}
```

### Reusing a model query {#reusing-a-model-query}

The query methods `get`, `first`, `find`, `find_many`, and `sole` borrow the same builder. Each lookup applies its own filters and preserves configured eager loads. `get` and `find_many` return `Vec<M>` in query order. Use `get_collection` when you need [Eloquent collection operations](./collections.md) or custom collection keys. `sole` requires exactly one match.

`find` and `find_or_fail` accept values or expressions compatible with `Model::Key`. Use `find_many` with an iterator of model keys or a borrowed slice. `#[model]` generates the key type from the primary-key field. For a manual `Model` implementation, declare `type Key`. When a key arrives as a dynamic database `Value`, use `find_value` or `find_value_or_fail`. Use `find_many_values` for a slice of database values or `find_many_collection` for an iterator whose items convert to database values. Both bulk methods keep the model's collection keys.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn find_within_window<M: Model<Key = i64>>(
    key: i64,
) -> DatabaseResult<(Vec<M>, Option<M>)> {
    let mut query = M::query()?;
    query.where_key([1, 2, 3]);
    let found = query.find(key).await?;
    let selected = [1_i64, 3];
    let models = query.find_many(selected.as_slice()).await?;
    Ok((models, found))
}
```

### Choosing the model connection {#model-query-connection}

`get`, `first`, `find`, `find_many`, and `sole` resolve the connection when called. To make these reads use a temporary default, call the terminal method inside the future passed to `Db::using_connection`. A model with a configured connection name resolves that name in the current application. Writes use the connection that loaded the model. Related models without their own connection inherit it.

```rust
use openrust::database::{DatabaseResult, Db, eloquent::Model};

pub async fn reporting_count<M: Model>() -> DatabaseResult<u64> {
    let query = M::query()?;
    Db::using_connection("reporting", query.count("*")).await
}
```

### Comparing declared model columns {#comparing-declared-model-columns}

Use `eq`, `ne`, `lt`, `le`, `gt`, `ge`, or `between` with values, compatible columns, or scalar subqueries. Use `is_in` and `is_not_in` with a list or a single-column query. An empty list matches no rows with `is_in` and all rows with `is_not_in`.

For nullable columns, `eq(None)` matches NULL and `ne(None)` matches rows with a value. Use `is_distinct_from` when NULL should compare as a value of its own, or negate it for equality that matches two NULLs.

```rust
use openrust::{
    database::{DatabaseResult, Db},
    model::model,
};

#[model]
pub struct InventoryItem {
    pub id: i64,
    pub quantity: i64,
    pub capacity: i64,
    pub warehouse_id: Option<i64>,
}

pub async fn available_items() -> DatabaseResult<Vec<InventoryItem>> {
    let enabled_warehouses = Db::table("warehouses")?
        .select(["id"])
        .r#where("enabled", "=", true);

    InventoryItem::query()
        .filter(InventoryItem::quantity.between(1, InventoryItem::capacity))
        .filter(InventoryItem::warehouse_id.is_in(enabled_warehouses))
        .get()
        .await
}
```

### Comparing model identity {#comparing-model-identity}

Use `item.is(&other)` or `item.is_not(&other)` to compare two instances of the same declared model. The comparison uses the current primary key and the connection name. Other column values may differ. A deserialized instance uses the active default connection unless the model declares a connection. To compare across model types, call `Model::is(&item, &other)`.

### Selecting a model column or aggregate {#selecting-declared-model-columns}

Use `select_column` to turn a model query into a single-column query for comparisons or membership tests. The query retains its filters and applies its model scopes. Use a declared column directly or build a projection with `count`, `count_distinct`, `sum`, `avg`, `min`, or `max`. Use `expr` when you need the qualified column expression.

```rust
pub async fn above_average_stock() -> DatabaseResult<Vec<InventoryItem>> {
    let average = InventoryItem::query()
        .select_column(InventoryItem::quantity.avg())?;

    InventoryItem::query()
        .filter(InventoryItem::quantity.gt(average))
        .get()
        .await
}

pub async fn items_with_room() -> DatabaseResult<Vec<InventoryItem>> {
    let ids = InventoryItem::query()
        .filter(InventoryItem::quantity.lt(InventoryItem::capacity))
        .select_column(InventoryItem::id)?;

    InventoryItem::query()
        .filter(InventoryItem::id.is_in(ids))
        .get()
        .await
}
```

### Counting groups from a model query {#counting-model-groups}

Use a declared column as the grouping key and an aggregate condition in `having`. On a declared model query, `count()` counts the returned rows or groups. Use `count_column` to count non-NULL values in a specific column.

```rust
pub async fn busy_warehouse_count() -> DatabaseResult<u64> {
    InventoryItem::query()
        .group_by([InventoryItem::warehouse_id])
        .having(InventoryItem::id.count().ge(2))
        .count()
        .await
}
```

### Combining model queries and reading a typed column {#combining-model-queries}

Use `Db::union` to combine queries for the same model and remove duplicate rows. Use `Db::union_all` to keep duplicates. Each branch keeps its filters, ordering and limits. Clauses added to the union operate on the combined rows.

Passing a declared column to `pluck` decodes every value as the column's Rust type. Passing the column to `value` reads the first matching row. For an optional column, `Some(None)` represents a row with SQL NULL, and `None` represents no matching row. Use `pluck_values` or `value_column` to read the model's database values with its accessors and casts.

```rust
pub async fn warehouse_ids_for_review() -> DatabaseResult<Vec<Option<i64>>> {
    let selected = Db::union([
        InventoryItem::query().filter(InventoryItem::quantity.lt(5)),
        InventoryItem::query().filter(InventoryItem::warehouse_id.is_null()),
    ])?
    .order_by(InventoryItem::id.asc())
    .limit(10);

    selected.pluck(InventoryItem::warehouse_id).await
}
```

### Querying JSON model fields {#querying-json-model-fields}

Declare a typed `Column` for a JSON model field. Use `path` for a nested key (`notifications->email`) or an array index (`languages[0]`). `json_contains` checks membership, and `json_length` produces an expression for filters, projections, or ordering. These methods qualify the column with the model table.

The `Account` example uses a preferences struct with `#[derive(serde::Serialize, serde::Deserialize, openrust::database::Json)]` and a nullable array of roles. Define `Account::PREFERENCES` as `Column<Account, Preferences>` and `Account::ROLES` as `Column<Account, Option<Vec<String>>>` with `Column::new`.

A named struct can also combine `#[openrust::input]` with `#[derive(serde::Serialize, openrust::database::Json)]`. The input macro supplies deserialization and applies the declared rules to each field, including nested fields. The database stores the struct using its Serde serialization.

In a typed `query!`, bind a `validation::InputNumber` with `database::Json(number)` or as a field of a struct that derives `database::Json`. This sends a JSON number using its original text. Reading into `database::Json<InputNumber>` or the derived struct uses the numeric text returned by the database. SQLite text columns preserve the original text, while native JSON columns follow the engine's numeric representation. MySQL JSON can round fractional values.

```rust
use openrust::database::{eloquent::Model, query::Conditions};

fn dark_email_subscribers() -> Conditions {
    Account::PREFERENCES.path("theme").eq("dark")
        & Account::PREFERENCES.path("notifications->email").eq(true)
        & Account::PREFERENCES.path("languages[0]").eq("en")
        & Account::ROLES.json_contains(["editor", "reviewer"])
        & Account::ROLES.json_length().gt(1)
}

let count = Account::query()?.filter(dark_email_subscribers()).count("*").await?;
```

SQLite supports scalar containment and an array of scalar candidates. PostgreSQL and MySQL also support partial JSON objects. `json_has_key` checks whether a key or array element exists, including a key with JSON null. Use the actual JSON value type in a path comparison.

### Inspecting a Model {#inspecting-a-model}

Run `./artisan model:show User` or `./artisan model:show Admin/User --json` to inspect a compiled model under `app/models`. The command lists declared columns, casts, named relationships, global and named scopes, and persistence settings. It reads the declarations registered by `#[model]` or the `model_fields!` model block. It does not load records or regenerate source files. Use `db:table` to inspect the current database schema.

### Model Field References (Extension) {#model-field-references}

For a declared model, `#[model]` generates typed column references. `fillable` and `casts` on the model attribute configure mass assignment and attribute conversion for callers that use raw attributes. Maintain the typed columns in the model declaration.

Generate model field references from an existing database table without declaring each field. Run your application migrations first, then create a model or refresh an existing one:

```sh
./artisan make:model User --fields
# Refresh fields while preserving existing model business code
./artisan model:fields User
# Custom table, connection, and nested model directory
./artisan model:fields Admin/User --table=accounts --database=pgsql
```

Generated fields use macro-internal metadata: `#[generated(command = "artisan model:fields User")]`. The existing `model_fields!` macro consumes this metadata; it is not a compiler attribute or a command to execute. The generator locates the complete macro through Rust syntax, validates the model identity, and refreshes that item while preserving surrounding business code. No begin/end comments or explanatory block are emitted. Previous marked or block-comment layouts are upgraded on refresh.

For a new model, declare its module in the parent `mod.rs` as instructed by `make:model`. After rebuilding, `model:fields` reads the table and connection through an empty model's `get_table()` and `resolve_connection_name()`. Single-model `--table` and `--database` options override schema reading. Refresh replaces a table string literal in the standard `metadata()` static initializer with `User::TABLE`, preserving other model configuration text. An explicit `--table` updates the generated table constant; after rebuilding, standard models use that table. Custom `get_table()` implementations, dynamic expressions, and nonstandard initializers are preserved. During creation, both options are saved in the new model metadata; `--database` requires `--fields`. Published custom model stubs use the `{{connection}}` placeholder to receive the connection setting.

Before a newly generated model has been rebuilt, refresh reuses the `TABLE` saved in its generated region. For an unregistered existing model, the first refresh reads a table literal from the standard `metadata()` initializer, falling back to the plural snake case model name. It uses the default connection; explicitly select custom connections or dynamic tables. Rebuild to make subsequent refreshes read model configuration. Rebuild after changing table configuration, connections, or module declarations. If a source table literal disagrees with the compiled model, implicit refresh fails; rebuild or explicitly pass `--table`. Custom dynamic configuration still comes from the compiled model.

Deleting only the generated explanation is recoverable: keep the complete field macro and run `./artisan model:fields User` again. Deleting the macro also removes constants referenced by the model. Since `./artisan` uses `cargo run`, compilation then fails before the command can execute. If a previously compiled application is available, run it directly (for a saved executable named `main`: `./main artisan model:fields User`), then rebuild. Set `APP_BASE_PATH` to the source project directory. Use an artifact from this project with matching model configuration; explicitly provide `--table` and `--database` if needed. Without a usable artifact, restore the declaration from version control first. The script does not silently fall back to an old executable after a compilation failure.

```sh
# Select multiple models explicitly
./artisan model:fields User Admin/User
# Synchronize compiled application models with automatic fields enabled
./artisan model:fields --all
# CI check: 0 for matching output, 1 for stale output; no model source writes
./artisan model:fields --all --check
```

`--all` includes compiled models with generated regions under the conventional `app/models/` modules. It does not scan every database table or discover arbitrary trait implementations or package models. On first adoption, upgrades of old generated regions, or adding models, refresh each model, declare its module, and rebuild. Batch synchronization uses each model's settings and rejects shared table or connection overrides. All models are preflighted before individual atomic replacements. Preflight failure leaves models unchanged; an I/O failure during writing can leave some files updated, so fix the error and rerun. `--check` creates no source locks or source temporary files. Missing tables, invalid connections, and damaged generated sections also return nonzero with a specific error. Application startup logging and caching retain their usual behavior.

Then use IDE completion directly:

```rust
let mut query = User::query()?;
query.r#where(User::NAME, "=", "Zhang San");
let users = query.order_by_column(User::ID, "asc").get().await?;
```

The current database columns are the source for the generated collection. `fillable` and `casts` continue to control mass assignment and attribute conversion independently. Commands place an automatically generated field section after the imports and before the model definition, with macro-internal generation metadata, and a compact `openrust::model_fields! { User { TABLE = "users"; NAME = "name"; } }` declaration. Refreshing migrates older marked regions to this layout while preserving model business code. Legacy regions containing ordinary business items, additional macro attributes, or declarations for another model are rejected without changing the file. Keep the generated source in version control: ordinary builds, requests, and deployment do not need a database connection. Do not edit the generated region manually. After migrations add, remove, or rename columns, synchronize again, fix affected references, and rebuild. Without synchronization, the compiler cannot detect external database changes. Dynamic models and string queries remain available. Plain `make:model` neither accesses the database nor generates table or field constants.

Generation always places the table constant `TABLE` first, followed by columns in database order. Columns are not sorted by name, and primary keys are not moved to the front. Pass `User::TABLE` to existing query interfaces; model metadata reuses it through `ModelMetadata::new(User::TABLE)`. Table aliases keep their existing query mechanisms. `TABLE` stores the configured logical table reference, optionally including a schema. Existing connection mechanisms apply table prefixes; prefixes are not duplicated in the constant.

Column names become uppercase snake case constants while retaining their actual database names: `display-name` becomes `DISPLAY_NAME`, and `1st` becomes `COLUMN_1ST`. `TABLE` is reserved for the table name, so a database column named `table` becomes `COLUMN_TABLE`. If a real `column_table` column conflicts with this mapping, preflight fails. Collisions, non-ASCII column names, or names that cannot form an identifier cause generation to fail without changing the original file. Missing tables, invalid connections, and damaged generated sections also leave the model intact. Special columns can use strings or explicit mappings through the advanced `model_fields!` macro. Remove duplicate handwritten declarations when migrating to generation; the command does not delete handwritten constants. A handwritten `TABLE` outside the generated region also causes a safe failure; resolve the duplicate before refreshing.

Constants have type `&'static str`. References to missing constants, including those removed by synchronization, fail to compile. **This does not enforce query model ownership, query value types, or database structure at build time.** NULL, numbers, dates, JSON, custom casts, and expressions retain their existing behavior without additional value type guarantees.

Column names are unqualified. Use `select([User::NAME])`, attribute maps such as `[(User::NAME.into(), value)].into()` for updates, and constants directly for relationship keys. For joins or aliases, pass `format!("u.{}", User::NAME)` through the existing query interface. The grammar still handles identifiers and values remain bound parameters. Do not concatenate constants into raw SQL such as `where_raw`. Dynamic columns and raw expressions keep their existing entry points. Database access and generation logic belong to framework modules. Models hold mapping declarations and their own behavior; application services organize business workflows across models.

Database column comments are generated as Rust documentation comments (`///`; descriptions requiring control character escaping use `#[doc = "…"]`), so IDE hover shows the field description. MySQL and PostgreSQL provide these comments through the existing schema interface; SQLite does not store native column comments. Missing or blank comments produce no description. Refresh after changing column comments; `--check` also detects these changes. Descriptions are read from the database, without guessing from field names or translating them during generation.

The `TABLE` documentation contains the database table comment directly, without a prefix. If that comment is missing or blank, it uses the localized default label (`Table` in English). Table comment changes require a refresh and are detected by `--check`.


The method is written `r#where` because `where` is a Rust keyword. The raw identifier preserves the existing method name; `query.where(...)` is rejected by the Rust parser.

Duplicate declarations, invalid generation metadata, wrong model identities and ambiguous old regions are rejected without changing the source. Keep business methods outside the generated macro.

`DB_PREFIX` is applied by the configured connection. For example, with `DB_PREFIX=tenant_`, `User::TABLE` remains `"users"`, while schema inspection and queries use `tenant_users`; do not add the prefix to the constant yourself.

Artisan messages and the default `TABLE` documentation label use the shared translator and `lang/<locale>/console.json`; `model_fields.table` controls the fallback table label. The generation metadata key and command syntax do not depend on the locale. Database descriptions remain unchanged.

### Refreshing models {#refreshing-models}

On a model declared with `#[model]`, `fresh()` reads a separate instance from the write connection using the current primary key and ordinary query scopes. It returns `None` when no row matches. `refresh()` returns `()` and replaces the instance after reading the row and its loaded declared relationships from the writer. A missing row returns `ModelNotFound`. On a regular query, call `use_write_connection()` to read both the models and their eager-loaded relationships from the writer.

```rust
use openrust::{database::DatabaseResult, model::model};

#[model(table = "release_notes")]
pub struct ReloadableNote {
    pub id: i64,
    pub title: String,
}

pub async fn read_latest_note(note: ReloadableNote) -> DatabaseResult<Option<ReloadableNote>> {
    let read = note.fresh();
    drop(note);
    read.await
}

pub async fn refresh_declared_note(note: &mut ReloadableNote) -> DatabaseResult<()> {
    note.refresh().await
}
```

The `Model` trait exposes reloads by the original key on the write connection, including rows hidden by global scopes. Use `Model::fresh` for a separate instance or `Model::refresh` to return the updated mutable reference. `fresh_with_paths(&["posts.comments"])` preloads registered paths. These trait operations support registered relationships and intermediate Pivot projections. For unsaved models, the trait methods return `None` and the original mutable reference, respectively. If a relationship reload fails, the current attributes contain the values just read and the original snapshot retains the previous values.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

pub async fn reload<M: Model>(model: &mut M) -> DatabaseResult<Option<M>> {
    let copy = model.fresh().await?;
    model.refresh().await?;
    Ok(copy)
}
```

Use `refresh_for_update(&mut transaction)` to refresh a model while holding a MySQL row lock until the caller commits or rolls back. Start the transaction on the model’s connection. Loaded relationships on that connection and their retrieval events can see uncommitted changes in the transaction. Relationships on other connections use their own connection. Custom relation implementations can provide `match_results_in_transaction` to participate. SQLite reads through the transaction and follows SQLite’s transaction locking rules.

```rust
use openrust::database::{DatabaseResult, Transaction, eloquent::Model};

pub async fn reload_locked<M: Model>(
    model: &mut M,
    transaction: &mut Transaction,
) -> DatabaseResult<()> {
    model.refresh_for_update(transaction).await?;
    Ok(())
}
```

#### Loading relationships on a declared model {#declared-instance-relations}

Call `load` to read relationships into an instance, or `load_missing` to fill relationships and nested paths that are still unloaded. `load_count`, `load_exists`, `load_sum`, `load_avg`, `load_min`, and `load_max` populate aggregate results. Use `without_relations()` to copy the model’s fields and connection with empty relationships and aggregate results.

```rust
use openrust::{database::DatabaseResult, model::{HasMany, model}};

#[model]
pub struct LibraryAuthor {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub books: HasMany<LibraryBook>,
}

#[model]
pub struct LibraryBook {
    pub id: i64,
    pub author_id: i64,
    pub pages: i64,
}

pub async fn author_summary(author: &mut LibraryAuthor) -> DatabaseResult<(LibraryAuthor, i64)> {
    author.load_missing(LibraryAuthor::books).await?;
    author.load_sum(LibraryAuthor::books, LibraryBook::pages).await?;
    Ok((author.without_relations(), author.books.sum(LibraryBook::pages)))
}
```

### Reading models inside an explicit transaction {#explicit-transactions}

Use `get_in_transaction(&mut transaction)` when hydrated models must participate in an existing write transaction. It preserves scopes, casts, retrieved events and eager loading. A connection mismatch fails before running the query; it never silently reads through a different pooled connection. `lock_for_update()` applies the database row lock. SQLite callers must obtain a write lock before a read-modify-write operation; a plain `SELECT FOR UPDATE` provides no SQLite lock.

```rust
let connection = Db::connection(None)?;
let mut transaction = connection.begin_transaction().await?;
let users = User::query_on(&connection)
    .lock_for_update()
    .get_in_transaction(&mut transaction)
    .await?;
transaction.commit().await?;
```

### Cursors {#cursors}

Call `cursor()` to hydrate one model per row as the stream is polled. Model scopes, casts and the `Retrieved` event still apply. The model cursor captures its connection and scopes when created. Explicit eager loads produce a stream error. Use a batched query to eager-load relations. The cursor holds a database connection while it is being read. If a retrieved listener makes a query, it needs a separate available connection.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};
use openrust::stream::TryStreamExt as _;

pub async fn first_model<M: Model>() -> DatabaseResult<Option<M>> {
    let mut models = M::query()?.cursor();
    models.try_next().await
}
```

### Chunking Results {#chunking-results}

On an Eloquent query, `chunk_with(count, callback)` supplies a model collection for each page. If you provided no ordering, Eloquent orders by the primary key. Each batch runs model retrieval events, eager loads and the model collection factory before the callback. See the [query builder’s chunking rules](../database/queries.md#chunking-results).

Eloquent also supports `chunk_by_id_with` and `chunk_by_id_desc`. Passing `None` selects the model’s primary key. The seek value comes from the SQL projection, so include the key or its selected alias. Each batch still runs the Eloquent retrieval and eager-loading lifecycle.

With Eloquent `each`, the callback receives the model and its `ArrayKey` from the current batch, including custom collection keys. `each_by_id` adds the batch offset to the integer collection key and reports an error for keys that cannot be represented as signed integers.

Eloquent’s lazy methods hydrate each batch and run eager loading before yielding models. Each batch releases its database connection before consumption proceeds. `chunk_map` limits how many input models are read at a time, and its result collection contains every mapped value.

## Inserting and Updating Models

`create` applies mass-assignment rules and saves a new model. `set_attribute` updates an individual attribute and `save` writes dirty attributes using the original primary key. A successful write updates the model snapshot. Builder `update` and `delete` return affected-row counts.

### Creating and updating declared models {#declared-model-writes}

A model declared with `#[model]` has field setters on its `create()` and instance `update()` builders. Await the builder to run the write. The create returns the stored model, including its generated key and database defaults.

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ReleaseNote {
    pub id: i64,
    pub title: String,
    pub summary: Option<String>,
    #[default]
    pub status: String,
}

pub async fn revise() -> DatabaseResult<ReleaseNote> {
    let mut note = ReleaseNote::create().title("Initial draft").await?;
    note.update().title("Revised draft").await?;
    Ok(note)
}
```

Give each required field a value. Mark a column with `#[default]` to let the database supply its default, and use `Option<T>` for nullable columns. You can also use `fill(input)` with a typed `Fill` input or use `create!` for struct-style assignments. A field setter overrides the value from an earlier `fill` call. Use `quietly()` to suppress model events for the write.

An update uses the model's connection. If the updating hook or the database rejects the update, the instance keeps its previous values. After a constraint violation, resolve the conflict and retry on the same instance. After a connection loss, check the row on the write connection before retrying. A non-transactional update keeps the written values if an `Updated` listener fails after the write.

To pass an attribute map to a declared model, call `<ReleaseNote as Model>::create(attributes)` or `Model::update(&mut note, attributes)`.

#### Creation hooks {#model-creation-hooks}

Use `#[model(hooks)]` and implement `Hooks::creating` to inspect or change pending columns before the insert. `Draft::get` borrows a typed value and `Draft::set` can supply a required field. The draft sees explicit inputs, foreign keys resolved by relationship creation, and defaults from typed equality conditions. Plain SQL conditions can supply insert defaults without exposing them through `Draft::get`. Generated keys and automatic timestamps are assigned after the hook.

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult, eloquent::{Attributes, factories::Factory}},
    model::{Draft, Hooks, create, model},
};

#[model(hooks)]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub slug: String,
}

impl Hooks for Article {
    async fn creating(draft: &mut Draft<Self>) -> DatabaseResult<()> {
        let title = draft.get(Self::title)
            .ok_or(DatabaseError::InvalidQuery("文章标题不能为空"))?;
        let slug = title.trim().to_lowercase().replace(' ', "-");
        draft.set(Self::slug, slug);
        Ok(())
    }
}

pub async fn publish_article(title: &str) -> DatabaseResult<Article> {
    create!(Article { title }).quietly().await
}

pub async fn publish_article_from_factory() -> DatabaseResult<Article> {
    Factory::<Article>::new(|| Attributes::from([("title".into(), "Factory article".into())]))
        .create()
        .await
}
```

Both `Factory::create()` and `Factory::count(n).create()` run the hook for each article. A counted create uses one transaction. An error from a hook or an `after_creating` callback rolls back the batch. `Factory::make()` and `Factory::insert()` skip the model’s creation hook.

Returning an error stops the insert. Quiet creation suppresses model events while running the hook. `insert` and `upsert` write rows directly and skip instance hooks.

#### Finding, updating, or creating a model {#declared-find-or-create}

Call `first_or_create(condition, values)` to return the first match or create a model. `update_or_create` applies the supplied values to an existing match. On creation, equality and null comparisons on the model's columns joined with `&` supply initial values. Explicit values take precedence. Both operations require a lookup condition. On a model query builder, existing filters can supply it when the lookup attributes are empty.

```rust
use openrust::model::FoundOrCreated;

pub async fn locate_note(title: &str) -> DatabaseResult<ReleaseNote> {
    ReleaseNote::first_or_create(ReleaseNote::title.eq(title), ReleaseNote::create()).await
}

pub async fn write_note(
    title: &str,
    summary: &str,
) -> DatabaseResult<FoundOrCreated<ReleaseNote>> {
    ReleaseNote::update_or_create(
        ReleaseNote::title.eq(title),
        ReleaseNote::create().summary(summary),
    )
    .found_or_created()
    .await
}
```

Use `.found_or_created()` before awaiting to distinguish `Created(model)` from `Found(model)`. Add a unique index for keys that identify one record. If a concurrent insert wins, the operation looks up the same condition on the write connection. A conflict involving a different record returns the original database error. When `update_or_create` creates related records along with the model, a uniqueness conflict also returns the database error. For an existing model, pass existing owners or their keys and write new related records separately.

#### Updating matching rows with field setters {#declared-model-mass-update}

Call `update()` on a declared model's query to build a bulk update. Use the field setters and await the builder to get the affected-row count. The query can be reused. Ordering, limits, offsets, and joins determine which model keys are updated.

```rust
use openrust::{database::DatabaseResult, model::model};

#[model]
pub struct ScoredNote {
    pub id: i64,
    pub status: String,
    pub score: i64,
}

pub async fn publish(note_id: i64) -> DatabaseResult<u64> {
    ScoredNote::query()
        .filter(ScoredNote::id.eq(note_id))
        .update()
        .status("published")
        .increment(ScoredNote::score, 2)
        .await
}
```

Calculations run in the database. When a setter and arithmetic target the same field, the calculation starts from the assigned value. Consecutive adjustments run in their declared order. An empty update returns `0` without issuing SQL. Bulk updates skip model hydration and model events.

`Model::query()` on a handwritten model retains its attribute-map update. When an existing integration expects `Builder<'static, ScoredNote>`, call `ScoredNote::query().into_builder()` to pass the current query and its constraints.

#### Writing updates with `update!` {#declared-model-update-macro}

`update!` accepts a declared model instance, a query for a declared model, or a relation obtained from a model instance. Use `field: value` for assignment, a field name alone for a local variable with the same name, and `None` to clear a nullable field. Place `..input` last to apply a `Fill` input before the explicit fields. The input and field expressions are evaluated before the macro borrows the instance.

```rust
use openrust::{database::DatabaseResult, model::{model, update}};

#[model]
pub struct Vote {
    pub id: i64,
    pub score: i64,
    pub note: Option<String>,
}

pub async fn revise(vote: &mut Vote) -> DatabaseResult<()> {
    update!(vote { score += 2, note: None }).await
}

pub async fn clear(vote_id: i64) -> DatabaseResult<u64> {
    update!(Vote::query().filter(Vote::id.eq(vote_id)) { note: None }).await
}
```

`+=` and `-=` adjust each matched row in the database. An instance also adjusts its in-memory field and runs the model's save and update events. If the field already had a different value in the database, call `refresh()` to read the stored result. If the arithmetic update transaction rolls back, the instance keeps its previous values. Query and relation updates return the affected-row count and skip model events. A many-to-many relation updates the related model rows. Use the [join row API](./relationships.md#typed-join-rows) to write intermediate rows.

#### Update hooks {#model-update-hooks}

Use `#[model(hooks)]` and `Hooks::updating` to inspect a declared instance update before it writes. `Changes::old` and `Changes::new` borrow the field's typed values. Use `has` to test a column and `columns` or `iter` to read changes in declaration order.

```rust
use openrust::{
    database::{DatabaseError, DatabaseResult},
    model::{Changes, Hooks, model, update},
};

#[model(hooks)]
pub struct CappedVote {
    pub id: i64,
    pub score: i64,
}

impl Hooks for CappedVote {
    async fn updating(&mut self, changes: &Changes<Self>) -> DatabaseResult<()> {
        if changes.has(Self::score) {
            let score = *changes.new(Self::score);
            if score < 0 {
                return Err(DatabaseError::InvalidQuery("Score must be nonnegative"));
            }
            self.score = score.min(100);
        }
        Ok(())
    }
}

pub async fn add_vote(vote: &mut CappedVote, amount: i64) -> DatabaseResult<()> {
    update!(vote { score += amount }).quietly().await
}
```

The hook can change the value written by the update. If it restores every changed field, the update issues no `UPDATE` statement. Returning an error prevents persistence and preserves the instance’s previous values. `quietly()` still runs the hook while suppressing model events. Query updates and `update_values` skip the hook.

#### Typed update events {#model-updated-event}

An instance update that writes changes dispatches `Updated<M>`. A synchronous listener receives the saved model and a `Changes` snapshot, which includes the update timestamp when it changed. Register the listener with `Updated::<M>::event_name()`.

```rust
use std::sync::Arc;

use openrust::{
    contracts::events::{Event, Listener},
    events::{Delivery, EventResult, ListenerRegistry, QueuedListenerOptions},
    model::{Updated, model},
};

#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
}

pub fn register_updates(
    registry: &mut ListenerRegistry,
    audit: Arc<dyn Listener>,
    worker: Arc<dyn Listener>,
) -> EventResult<()> {
    let name = Updated::<Article>::event_name();
    registry.listen(name, audit, Delivery::Sync)?;
    registry.listen_queued::<Updated<Article>>(
        name,
        worker,
        QueuedListenerOptions {
            listener_id: "articles.refresh_index".into(),
            connection: None,
            queue: Some("search".into()),
            delay: None,
            after_commit: None,
            fail_when_missing_models: false,
        },
    )
}

pub fn titles(event: &dyn Event) -> Option<(&str, &str)> {
    let event = event.downcast_ref::<Updated<Article>>()?;
    event.changes.has(Article::title).then(|| {
        (
            event.changes.old(Article::title).as_str(),
            event.changes.new(Article::title).as_str(),
        )
    })
}
```

A queued listener receives the model as it exists when the worker runs. The payload stores the model identifier and the changed column names. Load any relationships the worker needs in its listener. The worker can call `has`, `columns`, and `is_empty` on `changes`. Read old and new values in the synchronous listener. Queued update listeners default to dispatch after commit. Quiet updates and direct writes skip this event.

#### Which fields an instance update saves {#model-update-write-scope}

A declared instance update compares the model immediately before and after applying its inputs and update hook. It writes the fields that changed during that call. Earlier edits to other fields remain dirty in memory. Use `Model::save` to write the outstanding edits.

```rust
use openrust::{database::DatabaseResult, model::{Model, model}};

#[model]
pub struct ArticleDraft {
    pub id: i64,
    pub title: String,
    pub note: String,
}

pub async fn publish_title(article: &mut ArticleDraft, note: &str) -> DatabaseResult<()> {
    article.note = note.into();
    article.update().title("Published title").await
}

pub async fn save_remaining_edits(article: &mut ArticleDraft) -> DatabaseResult<bool> {
    Model::save(article).await
}
```

The instance update locates the row by the model’s key before applying the update. `Updated<M>::changes` covers the fields changed by that update, including any generated timestamp.

#### Creating several models in one transaction {#declared-model-create-many}

Pass a nonempty array of declared model literals to `create!` to create several models in input order. Each creation applies that model's field setters and save events. The result contains the saved models, including their generated keys and database defaults. If any create fails, the transaction rolls back the batch.

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn create_readings() -> DatabaseResult<Vec<Reading>> {
    let value = 12;
    create!([
        Reading { device: "east", value },
        Reading { device: "west", value: 9 },
    ]).await
}
```

The array accepts one model type. Both single-record and array forms support `quietly()` before `.await` to suppress model events. The single-record form also supports the generated field setters. If a combinator requires a `Future`, call `IntoFuture::into_future` on the builder.

#### Creating models through a query or a relation {#declared-model-create-through}

Use a query or a model's `HasMany` or `HasOne` method as the target of `create!`. Wrap a query or relation variable in parentheses, as in `create!((query) { ... })`. A relation supplies the foreign key from its parent. That key takes precedence over values supplied by fields or `Fill` inputs. A query supplies its connection. Use `with_attributes` to supply explicit defaults, which the input can override.

```rust
use openrust::{database::DatabaseResult, model::{HasMany, create, model}};

#[model]
pub struct Author {
    pub id: i64,
    #[has_many(foreign_key = "author_id")]
    pub articles: HasMany<Article>,
}

#[model]
pub struct Article {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
}

pub async fn draft(author: &Author) -> DatabaseResult<Article> {
    create!(author.articles() { title: "First draft" }).await
}

pub async fn publish(author_id: i64) -> DatabaseResult<Vec<Article>> {
    Article::query().create_many([create!(Article { author_id, title: "Release notes" })]).await
}
```

`create_many` on a declared model's query accepts `Fill` inputs or create builders. Array-form `create!` can also target different parents for the same related model. The whole batch uses one transaction. If its targets use different connections, the batch fails and rolls back.

#### Creating a model with its owner {#declared-model-create-owner}

Assign a nested model literal to a `BelongsTo` field in `create!` to create the owner first. The returned child holds the owner and its foreign key. The owner chain and the child share a transaction, so a failure rolls back all new rows. Pass an existing owner by reference to reuse its key.

Pass a `Factory<Writer>` in the same field to generate the owner with factory states and callbacks.

```rust
use openrust::{
    database::{DatabaseResult, eloquent::factories::Factory},
    model::{BelongsTo, create, model},
};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub title: String,
    pub writer_id: i64,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn publish() -> DatabaseResult<Draft> {
    create!(Draft {
        title: "First draft",
        writer: Writer { name: "Morgan" },
    }).await
}

pub async fn draft_for(writer: &Writer) -> DatabaseResult<Draft> {
    Draft::create().title("Second draft").writer(writer).await
}

pub async fn draft_with_factory(writer: Factory<Writer>) -> DatabaseResult<Draft> {
    create!(Draft { title: "Factory draft", writer }).await
}
```

A later foreign-key setter overrides the owner assignment and skips any pending create for that owner. Parenthesize a struct literal when passing it as an ordinary scalar field value.

#### Creating a model and its children {#declared-model-create-child}

Pass one nested model literal to a `HasOne` field and a list of literals to a `HasMany` field. The parent is inserted first and its key supplies each child’s foreign key. The returned parent holds the new children in input order, and each child’s matching `BelongsTo` field holds the parent. All writes share one transaction, including when `create!` creates a batch of parents.

```rust
use openrust::{database::DatabaseResult, model::{BelongsTo, HasMany, HasOne, create, model}};

#[model]
pub struct Writer {
    pub id: i64,
    pub name: String,
    #[has_one]
    pub profile: HasOne<Profile>,
    #[has_many]
    pub drafts: HasMany<Draft>,
}

#[model]
pub struct Profile {
    pub id: i64,
    pub writer_id: i64,
    pub bio: String,
}

#[model]
pub struct Draft {
    pub id: i64,
    pub writer_id: i64,
    pub title: String,
    #[belongs_to]
    pub writer: BelongsTo<Writer>,
}

pub async fn register_writer() -> DatabaseResult<Writer> {
    create!(Writer {
        name: "Morgan",
        profile: Profile { bio: "Editor" },
        drafts: [Draft { title: "First draft" }, Draft { title: "Second draft" }],
    }).await
}

pub async fn register_with_builder() -> DatabaseResult<Writer> {
    Writer::create()
        .name("Morgan")
        .profile(Profile::create().bio("Editor"))
        .drafts([Draft::create().title("First draft")])
        .await
}
```

#### Creating and attaching many-to-many models {#declared-model-create-pivot}

Use a `BelongsToMany` relation as the target of `create!` to create a related model and attach it to the parent in one transaction. A [typed join row](./relationships.md#typed-join-rows) lets you pass `joined!` values as relation defaults or as values for a single creation.

You can also pass a list of nested literals directly to a many-to-many field. The parent, related models, and join rows are created in one transaction. A plain relation holds its created models in input order. Load a typed relation after creation to read the join rows and their database defaults. An explicitly empty list is available immediately as an empty collection. Use a database default for any required join column omitted by the nested create, and mark that field `#[default]` in the join row.

```rust
use openrust::{database::DatabaseResult, model::{BelongsToMany, create, join_row, joined, model}};

#[model]
pub struct Article {
    pub id: i64,
    #[belongs_to_many(table = "article_labels", foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub labels: BelongsToMany<Tag>,
    #[belongs_to_many(foreign_join_key = "article_id", related_join_key = "tag_id")]
    pub tags: BelongsToMany<Tag, ArticleTag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "article_tag")]
pub struct ArticleTag {
    pub tag_id: i64,
    #[default]
    pub weight: i64,
}

pub async fn article_with_tags() -> DatabaseResult<Article> {
    create!(Article {
        labels: [Tag { name: "News" }, Tag { name: "Releases" }],
        tags: [Tag { name: "Rust" }],
    }).await
}

pub async fn tag(article: &Article) -> DatabaseResult<Tag> {
    let tags = article.tags().with_create_values(joined!(ArticleTag { weight: 1 }))?;
    create!((tags) { name: "Rust" }).await
}

pub async fn featured_tag(article: &Article) -> DatabaseResult<Tag> {
    article.tags().create_with(joined!(ArticleTag { weight: 10 })).name("Featured").await
}
```

The typed relation also accepts `create_many` with `Fill` inputs or create builders. Each new model and its join row are written in the same batch transaction. If an insert or attachment fails, the transaction rolls back both tables.

#### Inserting and upserting typed rows {#declared-model-rows}

Use `row!` to prepare one record or an array of records for a declared model. The macro accepts field shorthands, `None` for nullable fields, and a final `..input` from a `Fill` struct. You can also pass `Fill` inputs directly to `insert` or `upsert`.

```rust
use openrust::{database::DatabaseResult, model::{model, row}};

#[model]
pub struct Reading {
    pub id: i64,
    pub device: String,
    pub value: i64,
}

pub async fn save_readings() -> DatabaseResult<(u64, u64)> {
    let inserted = Reading::insert(row!([
        Reading { device: "east", value: 12 },
        Reading { device: "west", value: 9 },
    ])).await?;

    let affected = Reading::upsert(
        [row!(Reading { device: "east", value: 15 })],
        [Reading::device],
        (Reading::value,),
    ).await?;

    Ok((inserted, affected))
}
```

Declare a unique index for the conflict columns. MySQL matches conflicts on any unique index and counts a changed conflict row twice. The update list can be an array of columns of the same type or a tuple of up to six columns of different types. If the model has an `updated_at` column, an upsert also updates it on conflict.

Both methods return affected rows and skip individual model saves and events. An empty batch issues no query. Consecutive records that set the same columns share a statement. If the batch needs several statements, they share a transaction so that a later failure rolls back the earlier writes. Omitted insert columns use their database defaults.

### Updating values and JSON paths {#updating-model-values}

For concurrent edits, add a non-null integer column such as `lock_version` starting at `0`. On a declared model, call `post.update_if_version("lock_version", expected, values! { title: "New title" }).await?`. If the current primary key and expected version match, a single statement updates the row and increments the version, then the model reloads. A `false` result leaves the instance unchanged. Reload and resolve the conflict. All writers must follow the same version rule. Like `update_values`, this bypasses model hooks. Assign only simple column names, excluding the primary key and version. A reload error does not imply rollback.

Use `update_values` with `values!` when the database should calculate a value or update a JSON path. A query’s `scalar_subquery()` supplies an expression for a single result value. Arrow-separated keys address nested JSON objects, and `[n]` addresses an array element. SQLite, MySQL, and PostgreSQL support these JSON path assignments.

```rust
use openrust::{database::{DatabaseResult, Value, query::col, values}, model::model};

#[model]
pub struct Document {
    pub id: i64,
    pub preferences: openrust::config::Value,
    pub score: i64,
}

pub async fn update_document(document: &mut Document) -> DatabaseResult<()> {
    document.update_values(values! {
        "preferences->theme": "dark",
        "preferences->settings->alerts": true,
        "preferences->settings->note": Value::Null,
        "preferences->languages[1]": "de",
        score: (col("score") * 2) + 3,
    }).await
}
```

On a declared model, `update_values` writes the row matching the current primary key, then calls `refresh()`. The direct write skips update lifecycle hooks and events. If the reload fails, the method returns the read error and preserves the instance in memory. Outside a caller-managed transaction, the completed write remains committed. Use `Model::update_values(&mut document, values)` to write by the original key and roll back the write if refreshing fails. Pass encrypted plaintext through the model’s typed field assignment flow.

#### Updating the rows selected by a query {#updating-selected-model-rows}

A query update returns the affected row count. Joins, conditions, sorting, and pagination determine which model keys are updated. The model’s `updated_at` is set automatically unless you supply it. An empty set of values issues no update.

```rust
use openrust::database::{query::col, values};
use openrust::model::Model;

let affected = Document::query()?
    .join("write_tags", "write_documents.id", "=", "write_tags.document_id")
    .filter(col("write_tags.label").eq("selected"))
    .order_by_column("write_documents.id", "asc")
    .offset(1)
    .limit(1)
    .update_values(values! { score: col("score") + 7 })
    .await?;
```

### Updating counters {#updating-counters}

Use `increment`, `decrement`, `increment_each`, or `decrement_each` to update numeric attributes atomically. The multi-column methods take a map of columns to amounts. They return the affected-row count. On a persisted model, the operation fires `Updating` and `Updated`, and refreshes written attributes from the database. An unpersisted instance applies the update to its scoped query.

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn record_visit<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_each(
        Attributes::from([("visits".into(), 1.into()), ("views".into(), 2.into())]),
        Attributes::new(),
    ).await
}
```

Use the `Quietly` variants to suppress model events for an instance update. Eloquent Builder exposes the same four arithmetic methods for scoped bulk updates. Bulk updates write the model’s update timestamp unless you supply one, and run without per-model events.

```rust
use openrust::database::{DatabaseResult, eloquent::{Attributes, Model}};

pub async fn count_visit_quietly<M: Model>(model: &mut M) -> DatabaseResult<u64> {
    model.increment_quietly("visits", 1_i64, Attributes::new()).await
}
```

Use `fill_and_insert(rows)` on an Eloquent query to apply model defaults, pending query attributes, setters and casts before a bulk insert. The builder generates missing unique IDs and timestamps, preserves explicit timestamps, and bypasses mass-assignment guards and model persistence events. Use `fill_and_insert_or_ignore(rows)` for the driver’s insert-ignore behavior and `fill_and_insert_get_id(row)` for a single generated database ID. `fill_for_insert(rows)` returns the prepared attributes without inserting them.

On a model query, `upsert_values(rows, keys, updates)` accepts `db::IntoRows` and either column names or `db::Values` for updates. Missing timestamps are filled once per batch. On conflict, the incoming update timestamp is copied unless the update explicitly sets it. For `Vec<Attributes>` and an optional list of columns, use `upsert`.

## Deleting Models

Pass primary keys to a declared model's `destroy` method. It loads matching instances, deletes them one at a time, and returns the number of rows affected by those deletes. Missing rows and observer cancellations contribute zero. A hook or database error stops the batch. Earlier deletes remain unless the caller rolls back an enclosing transaction. For dynamic keys or a manual model, use `<Flight as Model>::destroy(keys)`.

```rust
pub async fn remove_selected_flights(ids: &[i64]) -> DatabaseResult<u64> {
    ScheduledFlight::destroy(ids).await
}
```

### Deletion hooks {#model-deletion-hooks}

`delete().await?` consumes the declared instance and deletes the row matching its current primary key. An opted-in `Hooks::deleting` runs before the SQL and can stop the operation by returning an error. `delete_quietly()` still runs the hook and suppresses model events. Use `Model::delete(&mut instance)` for the mutable-borrow operation that uses the persisted key.

```rust
use openrust::{database::{DatabaseError, DatabaseResult}, model::{Hooks, model}};

#[model(hooks)]
pub struct Reservation {
    pub id: i64,
    pub confirmed: bool,
}

impl Hooks for Reservation {
    async fn deleting(&self) -> DatabaseResult<()> {
        if self.confirmed {
            return Err(DatabaseError::InvalidQuery("已确认的预订无法删除"));
        }
        Ok(())
    }
}

pub async fn quietly_remove_reservation(reservation: Reservation) -> DatabaseResult<()> {
    reservation.delete_quietly().await
}
```

Enable soft deletes with `soft_deletes("deleted_at")`. Model queries exclude soft-deleted rows by default. Use `with_trashed` or `only_trashed` to include them, `restore` to clear the deletion timestamp, and `force_delete` to remove a row permanently.

For a declarative model, use `#[model(soft_deletes = "deleted_at")]` and declare `deleted_at: Option<openrust::time::Timestamp>`. The option names a nullable column other than the primary key. The migration must create that column. For searchable models, deleting a row removes it from the index and restoring it rechecks the indexing criteria.

## Pruning Models {#pruning-models}

Implement `openrust::database::eloquent::ModelPruner` in the service that owns the records. Register the strategy in a provider with `app.make::<ModelPruners>().await?.register("app::models::Archive", "app/models/archive.rs", &ArchivePruner)?`. Its `count` method previews the eligible records. Its `prune_batch` method deletes up to the given batch size and returns the number deleted.

Run `./artisan model:prune --pretend` to preview models registered under `app/models`. Use `--model=<name>` to select a registered model explicitly, or `--path=<directory>` and `--except=<name>` to filter by source directory and name. Actual pruning emits `ModelPruningStarting`, cumulative `ModelsPruned` counts, and `ModelPruningFinished`.

For per-record cleanup, implement `Prunable` on the model and register it with `ModelPruners::register_prunable::<Archive>(name, source_file)`. Supply the eligible query in `prunable()`. The optional `pruning()` hook runs before each model deletion. Soft-deletable models include trashed rows and are permanently deleted. A hook error stops deletion of that row. After the application reports a per-record error, the scan continues by primary key. Use `Archive::prune_all(app, chunk)` to run that scan directly or call `prune()` on a single loaded model. Per-record progress counts calls that finish without an error, including deletions canceled by a model observer.

For SQL-only batch deletes, implement `MassPrunable` and register it with `ModelPruners::register_mass_prunable::<Archive>(name, source_file)`. A positive query limit takes precedence over `--chunk`. Progress records the rows actually removed. The operation skips model hydration and per-record callbacks. For soft-deletable models it uses the permanent delete path, which applies the explicit query conditions. Put any required scope checks directly in `prunable()`. Preview still applies global scopes. Use `<Archive as MassPrunable>::prune_all(app, chunk)` for a direct call.

## Replicating Models {#replicating-models}

On a declared model, pass `source.replicate()` to `create!` or `ModelName::create().fill(...)`. The input copies the current column values and omits the primary key, timestamps, and loaded relationships. Explicit fields in `create!`, or setters after `fill`, override copied values. Use `except` with an array or tuple of model columns to apply database defaults or NULL. The create operation determines the database connection. Supply a new value for any required string key. Integer keys and typed UUID or ULID keys use their normal generation rules.

```rust
use openrust::{database::DatabaseResult, model::{create, model}};

#[model]
pub struct ProjectNote {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
}

pub async fn copy_project_note(source: &ProjectNote) -> DatabaseResult<ProjectNote> {
    create!(ProjectNote { title: "Copy", ..source.replicate().except([ProjectNote::subtitle]) }).await
}
```

Use `Model::replicate` when you need an unsaved copy with the source connection and loaded relations. It emits the `Replicating` lifecycle event. Use `Model::replicate_quietly` to suppress that event and `save` to insert the copy.

```rust
use openrust::database::{DatabaseResult, eloquent::Model};

async fn copy_without_secret<M: Model>(source: &M) -> DatabaseResult<M> {
    source.replicate(&["secret"]).await
}
```

### Strict Attribute Policies

Configure a model's policies for an application at startup with `Flight::should_be_strict(&app, true)?`. Use `prevent_lazy_loading(&app, enabled)`, `prevent_silently_discarding_attributes(&app, enabled)`, and `prevent_accessing_missing_attributes(&app, enabled)` to configure them individually. Defaults are disabled. Policies belong to an application and model type; a detached model requires an application connection from `new_instance_on` or an active application context to use them.

Strict mass assignment returns `DatabaseError::MassAssignment` when an attribute is discarded. Fields already assigned remain on the instance. `force_fill`, `force_fill_async`, and `unguarded` retain their bypass behavior. Override `handle_discarded_attribute_violation_using` to handle the discarded names; returning success permits discarding them.

Use `get_attribute_value` for checked attribute reads. A missing attribute on a retrieved model returns `DatabaseError::MissingAttribute` when enabled; an explicitly loaded SQL NULL, an accessor, an unsaved model, or a recently created model follows its normal behavior. Override `handle_missing_attribute_violation_using` to supply a value for an unknown attribute. For a primitive or enum cast, a successful handler permits the normal null cast. `get_attribute` and `get_raw_original` remain raw `Option` reads. The lazy loading policy is captured when hydrating a result containing multiple models and is checked by implicit relationship access. Changing the default affects subsequent hydration; explicit model overrides of `prevents_lazy_loading` still apply.

### Temporarily Disabling Relationship Touches

`Owner::without_touching(work).await` suppresses updates to owners of that model type during the future. To select multiple types, use `Owner::without_touching_on(&[TypeId::of::<Owner>(), TypeId::of::<Team>()], work).await` after importing `std::any::TypeId`. `is_ignoring_touch()` reports whether the model's relationship timestamp updates are disabled, including models without an update timestamp. Saving the child still writes its own attributes and dispatches model events; related Saved events and further owner traversal keep their normal behavior. Nested scopes restore the previous setting after success, errors, panics, or cancellation and are isolated from other tasks.

## Query Scopes

Implement `Scope<Model>` to reuse a query constraint. Apply it with `with_scope`, or register it in the model’s `global_scopes`. Remove a named global scope with `without_global_scope`. This example uses the `Flight` model above and a table with the declared columns and timestamps.

`with_global_scope(name, scope)` registers or replaces a scope on one query. It accepts a `Scope<M>` implementation or a `Send + Sync + 'static` closure returning `DatabaseResult<()>`. The scope's `extend` hook runs at registration; `apply` runs when scopes are applied. `without_global_scopes()` removes the currently registered scopes; scopes registered afterwards still run. `without_global_scopes_except(&["tenant"])` retains only those names. `removed_scopes()` preserves the order and repeated names of removal calls. Registrations belong to a query and do not change another query or model type.

Soft deletion uses the same registry. To retain its filter when removing other scopes, include `std::any::type_name::<SoftDeletingScope>()` in the retained names after importing `eloquent::SoftDeletingScope`. Conditions explicitly added by `only_trashed()` or `without_trashed()` remain even if all registered scopes are removed.

`apply_scopes()` consumes the model builder and returns the builder with its scopes applied. Repeating it applies the registered scopes again. `get_query()` consumes the model builder and returns its current base query without applying pending scopes; call `apply_scopes()?.get_query()` when those constraints are required. `set_query(query)?` replaces the base query and its previous conditions while retaining the model scopes and eager loads. `get_eager_loads()` borrows the typed `EagerLoads<M>` configuration, whose `names()` method lists registered names; `set_eager_loads(loads)` replaces that configuration, including an empty configuration. Override `Model::new_eloquent_builder(query)` to customize the typed builder supplied by the framework. `Builder::from_query(base)?` creates a model builder from an existing base query and resolves its connection for model hydration. The factory returns the framework's typed builder; additional application methods use Rust traits or wrappers rather than runtime class names.

```rust
use openrust::database::{
    Connection, DatabaseResult,
    eloquent::{Attributes, Builder, Scope},
};

struct Active;

impl Scope<Flight> for Active {
    fn apply(&self, query: &mut Builder<'_, Flight>) -> DatabaseResult<()> {
        query.r#where("active", "=", true);
        Ok(())
    }
}

pub async fn save_flight(connection: &Connection) -> DatabaseResult<()> {
    let mut flight = Flight::query_on(connection)
        .create(Attributes::from([
            ("name".into(), "Flight 42".into()),
            ("active".into(), true.into()),
        ]))
        .await?;
    flight.set_attribute("name", "Flight 42A");
    flight.save().await?;

    let mut flights = Flight::query_on(connection);
    flights.with_scope(&Active)?;
    assert_eq!(flights.get().await?.len(), 1);

    flight.delete().await?;
    assert!(flight.trashed());
    flight.restore().await?;
    Ok(())
}
```

## Writing models in a transaction {#model-transactions}

Pass the same mutable transaction to `save_in_transaction`, `update_in_transaction`, `delete_in_transaction`, `force_delete_in_transaction` or `restore_in_transaction`. The caller controls commit and rollback. A model already bound to a connection must use a transaction from that connection. To make listener SQL participate in the transaction, override `ModelEventListener::handle_in_transaction` and issue SQL through the supplied transaction. Existing connection-based callbacks continue to receive the pooled connection. A rollback reverts database writes. Discard or reload model instances that reflected rolled-back writes.

```rust
use openrust::database::{Connection, DatabaseResult, eloquent::Model};

async fn save_in_transaction<M: Model>(
    connection: &Connection,
    model: &mut M,
) -> DatabaseResult<bool> {
    let mut transaction = connection.begin_transaction().await?;
    match model.save_in_transaction(&mut transaction).await {
        Ok(true) => {
            transaction.commit().await?;
            Ok(true)
        }
        Ok(false) => {
            transaction.roll_back(None).await?;
            Ok(false)
        }
        Err(error) => {
            transaction.roll_back(None).await?;
            Err(error)
        }
    }
}
```

## Model events {#model-events}

Register a typed listener with `Model::register_model_event` during application boot. Listeners can change the model before the write or return `ModelEventResponse::Cancel` to cancel it. A successful save emits `Saved` even when the attributes are unchanged. Bulk builder updates and deletes do not emit instance events. Use `save_quietly`, `delete_quietly`, `force_delete_quietly`, `restore_quietly`, or `Model::without_events` to suppress model events in the current async call chain. An error from a post-write listener is returned to the caller. The database write has already run.

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{
            Model,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    foundation::Application,
};

struct RequireTitle;

impl<M: Model> ModelEventListener<M> for RequireTitle {
    fn handle<'a>(
        &'a self,
        _: ModelEvent,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            Ok(match model.get_attribute("title") {
                Some(openrust::database::Value::Text(title)) if !title.trim().is_empty() => {
                    ModelEventResponse::Continue
                }
                _ => ModelEventResponse::Cancel,
            })
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::register_model_event(app, ModelEvent::Saving, RequireTitle)
}
```

### Mapping model events {#mapping-model-events}

Override `dispatches_events` to build an event from the model at the current lifecycle point. Register listeners for the returned event through the [application dispatcher](../digging-deeper/events.md). A pre-write listener can return `ListenerResponse::Value(Box::new(false))` to cancel the write. An absent response falls through to regular model listeners and observers. A handled response takes precedence. For a transaction-aware save, the dispatcher receives that transaction. After-commit listeners receive the owned event payload captured when the lifecycle event fired.

```rust
use std::sync::Arc;
use openrust::{
    contracts::events::Event,
    database::{Value, eloquent::{Model, ModelMetadata, ModelState, concerns::ModelEvent}},
    events::NamedEvent,
};

struct Flight(ModelState);

impl Model for Flight {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("flights").fillable(&["name"]);
        &META
    }

    fn from_state(state: ModelState) -> Self { Self(state) }
    fn state(&self) -> &ModelState { &self.0 }
    fn state_mut(&mut self) -> &mut ModelState { &mut self.0 }
    fn dispatches_events(&self, event: ModelEvent) -> Option<Arc<dyn Event>> {
        let (ModelEvent::Saved, Some(Value::Text(name))) = (event, self.get_attribute("name")) else {
            return None;
        };
        Some(Arc::new(NamedEvent::new("flight.saved", name.clone())))
    }
}
```

### Observers {#observers}

Run `./artisan make:observer FlightObserver --model=Flight` to generate `app/observers/flight_observer.rs` with the five post-write lifecycle methods. Declare the module and register the observer during provider boot. Omit `--model` to generate a plain observer struct, or use `--force` to replace an existing file. Use `./artisan stub:publish` to customize `observer.rs.stub` and `observer.plain.rs.stub`.

Group lifecycle methods in an `Observer<M>` and register it with `M::observe` during provider boot. List the lifecycle events in `EVENTS`; the framework registers only those methods. Observer handlers receive the model and the operation’s database connection. A pre-write handler can return `ModelEventResponse::Cancel`. The registry belongs to the application.

```rust
use openrust::{
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct NormalizeTitle;

impl<M: Model> Observer<M> for NormalizeTitle {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Saving];

    fn saving<'a>(
        &'a self,
        model: &'a mut M,
        _: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            if let Some(openrust::database::Value::Text(title)) = model.get_attribute("title") {
                let title = title.trim().to_owned();
                model.set_attribute("title", title);
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model>(app: &Application) -> DatabaseResult<()> {
    M::observe(app, NormalizeTitle)
}
```

#### Observers and database transactions {#observers-and-database-transactions}

Implement `ShouldHandleEventsAfterCommit` and register the observer with `Model::observe_after_commit`. With explicit model transactions, the six pre-write callbacks still run immediately and can cancel the write. Other callbacks run after the outermost successful commit. A rollback discards the callbacks from its transaction or savepoint. Without a transaction the observer runs immediately. Rust requires a cloneable model and captures its state when the event fires. If a deferred callback fails, commit returns `DatabaseError::AfterCommit`; the database write is already committed.

```rust
use openrust::{
    contracts::events::ShouldHandleEventsAfterCommit,
    database::{
        Connection, DatabaseFuture, DatabaseResult,
        eloquent::{Model, Observer, concerns::{ModelEvent, ModelEventResponse}},
    },
    foundation::Application,
};

struct ArticleCommitted;

impl ShouldHandleEventsAfterCommit for ArticleCommitted {}

impl<M: Model> Observer<M> for ArticleCommitted {
    const EVENTS: &'static [ModelEvent] = &[ModelEvent::Created];

    fn created<'a>(
        &'a self,
        _model: &'a mut M,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            connection.insert("INSERT INTO article_audit (action) VALUES (?)", &["created".into()]).await?;
            Ok(ModelEventResponse::Continue)
        })
    }
}

fn register<M: Model + Clone>(app: &Application) -> DatabaseResult<()> {
    M::observe_after_commit(app, ArticleCommitted)
}
```

## Primary Keys and Single Values {#keys-and-single-values}

`where_key`, `where_key_not`, `or_where_key` and `or_where_key_not` accept a scalar, a `Vec` or an array. Integer-key lists use integer conditions; string-key lists use bound values. Empty positive lists match nothing and empty negative lists match everything. Key columns are qualified with the model table, and OR conditions remain grouped under global scopes. Models with string keys override `get_key_type()` to return `ModelKeyType::String`; scalar keys then use string conversion. To filter by a model instance, explicitly pass its `get_key()` value. `eloquent::Key` represents the scalar/list alternative when building dynamic conditions.

```rust
let mut query = User::query()?;
query.where_key([1, 2, 3]).or_where_key_not(4);
let users = query.get().await?;
```

`value(column)` returns the first model's attribute or `Value::Null` for no row. `value_or_fail(column)` returns a model-not-found error for no row. `sole()` and `sole_value(column)` require exactly one row; zero rows return a model-not-found error and multiple rows return `DatabaseError::MultipleModelsFound`. These methods hydrate models and retain accessors, casts, retrieved events and global scopes. Existing selected columns are preserved; selecting only `id` does not implicitly fetch another requested attribute. A present row containing SQL NULL still returns `Value::Null` from `value_or_fail`.

## Saving and Deleting Variants {#write-variants}

`save_or_fail()` starts a transaction on the model's connection. `update_or_fail(attributes)` fills an existing model and saves it in a transaction; `delete_or_fail()` deletes an existing model in a transaction. A canceled event returns `false`; SQL or listener errors roll back writes and propagate. A canceled async task also releases the transaction through the existing rollback mechanism. Database rollback does not restore the model's in-memory attributes or existence flag; discard or reload affected instances. When sharing an outer transaction, use `save_in_transaction`, `update_in_transaction` or `delete_in_transaction` with that mutable transaction. Custom transaction behavior belongs in those typed hooks.

`update_quietly(attributes)` fills an existing model, then saves with instance events suppressed. A model that does not exist returns `false` before filling for both update variants and before starting a transaction for `delete_or_fail`.

`save_or_ignore(None)` inserts a new model and ignores unique conflicts; `Some(&["email"])` targets the named conflict columns. A conflict returns `false` without marking the model as existing or dispatching `Created` / `Saved`. Successful inserts receive their generated key and emit normal creation events. Calling it on an existing model returns an error. This method uses the driver's insert-ignore-returning support: PostgreSQL and SQLite support it; MySQL and SQL Server return an unsupported-operation error for nonempty inserts. It does not start a transaction or suppress listener errors. An empty model with timestamps disabled can return `true` without inserting a row.

`original` is synchronized only after successful post-save events and owner touches, using the final model attributes. A post-save listener failure leaves pending changes visible; a successful listener's attribute changes are included in that synchronization.
