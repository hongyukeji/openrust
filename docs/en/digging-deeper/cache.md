# Cache

A cache factory can inspect the store name with `definition.name()` and borrow its typed configuration with `definition.config()`. For example, when replacing the built-in memory driver, match `StoreConfig::Memory`. For custom drivers, use `definition.settings::<Options>()?` to borrow the registered runtime options.

Use `cache::store("redis")?.memo()` for a named store. The handle uses the active scope at read time. Without a scope, reads go directly to the store. Cloning a typed lock preserves its owner token: a clone can renew or release the lock but cannot acquire it again while held. Debug output omits the token.

When a custom cache factory returns an application error, propagating it with `?` preserves the HTTP status and headers, such as `503` with `Retry-After: 30`. Ordinary backend errors remain internal errors.

`config::cache::Cache::default()` selects memory; the application skeleton selects database unless `CACHE_STORE` overrides it. Register a Redis store with `cache.add_store("reports", RedisStore::new().connection("reports"))`. Its lock connection defaults to `default`.

Register runtime settings with `registrar.cache().add_store("reports", StoreConfig::custom("archive").settings(options))`. The factory reads the original Rust value via `definition.settings::<Options>()?`. Runtime settings cannot be serialized. For configuration caching, use `json_settings(options)?` and `definition.json_settings::<Options>()?`.

Pass `config::cache::DatabaseStore::new().without_pruning().into()` to `CacheManager::build` to disable automatic pruning. The default interval is one hour. PostgreSQL, MySQL and MariaDB locks survive a business transaction rollback. SQLite locks participate in the transaction on the same connection.

Within a request or job, typed `cache::memo()?` reads remember hits and misses. Writes through any typed repository for the same store instance invalidate the affected keys, including writes through `cache::put`. A flush invalidates all remembered entries for that instance.

Use `cache::manager()?.store("memory")?` for a typed, process-local repository. Clones of `MemoryStore` share values and locks. Flushing values keeps active locks. The default store is unchanged. For the existing value API, use `manager.driver(Some(&name))` or `manager.store(Some(name.as_str()))` when `name` is a `String`.

Use `cache::manager()?.add_store("preview", cache::DiscardStore)` to register or replace a store at runtime. Existing repositories keep their original backend. `store_names()` lists configured and registered names in sorted order without initializing stores. Use `default_store_name()?` for the current name and `default_store()?` for its typed repository.

String stores registered through `extend` receive keys and lock names with the store's `prefix` or, if unset, `cache.prefix` already applied. Do not add the prefix again. Use distinct prefixes when sharing a backend. The driver controls the scope of `flush` and `prune`; neither receives a prefix.

`registrar.cache().extend` accepts an asynchronous factory returning a `cache::Store`. This interface exchanges JSON strings and uses `Duration` for expiry. Use `cache::ErasedStore` for dynamic dispatch. Existing drivers using `Value` or binary payloads should import `contracts::cache::Store` and register with `extend_value`. The synchronous `CacheManager::extend` API is unchanged.

Set `CACHE_STORE=discard` to discard writes. Reads always miss and locks provide no mutual exclusion. Custom stores can use `cache::add_to_integer("visits", "41", 1)` for checked integer arithmetic. Non-integer strings and overflow return errors.

Use `registrar.cache().extend("custom", async |app, definition| { ... })` to register a store factory. Read the store name with `definition.name()` and its runtime settings with `definition.settings::<Settings>()?`. The first asynchronous operation starts initialization. If that operation times out, the next read, write or lock operation waits for the same result. Once a failure is reported, a later operation can retry initialization.

For first access by tag, use `Cache::tags_async(&["orders"]).await?`. `cache:clear --tags` also waits for the driver. You can set a lock’s retry interval before its first blocking attempt.

After the `booted` callbacks run, the application checks the cache configuration, default store, configured drivers and failover chains. If supplied, the `cache` section must be an object. An invalid section, undefined default store, unknown driver, empty failover list, missing target or cycle returns `StartupError::Cache`. Custom driver names are matched without regard to ASCII case, and store names remain case-sensitive.

## Typed cache values {#typed-cache-values}

Use `cache::store("redis")?` for a named store or `cache::memo()?` for scoped reads. `get` and `pull` return an error if the stored value cannot be decoded. `pull` leaves that value in place. `remember` treats a decoding failure as a miss and writes a replacement only after the callback succeeds.

```rust
use openrust::{cache, time::ToSpan};

cache::put("reports:count", 42_u64, 5.minutes()).await?;
let count = cache::get::<u64>("reports:count").await?;
let counts = cache::many::<u64>(["reports:count", "reports:missing"]).await?;
let hits = cache::increment_or_add("reports:hits", 1, 5.minutes()).await?;
```

Array, database and Redis stores support millisecond lifetimes for typed `put`, `put_many`, `add`, `remember`, `touch`, new `increment_or_add` counters and both `flexible` windows.

Database cache writes and lock attempts trigger a background cleanup check. `DB_CACHE_PRUNE_EVERY` sets the interval in seconds (default `3600`). Processes sharing the same tables coordinate through a lease. Set it to `0` to disable automatic cleanup without disabling `cache:prune`.

Run `cache:prune database` in Artisan or call `cache::store("database")?.prune().await?` to remove expired entries and locks. The command uses the default store when no name is given. Array and database stores return `true` even if nothing expired. Redis handles expiry itself and returns `false`.

`cache::lock` returns a `TypedLock`. `get` skips the callback and returns `None` when busy. `block(...).get(...)` waits and releases the lock after the callback. A timeout returns `cache::LockTimeout` (HTTP 423). After `block(...).await?` without a callback, release the lock yourself. Use `restore_lock` with the owner token and `refresh_for` to extend a restored lease.

If a lock callback is cancelled while a root transaction is committing, the framework waits for the commit and its after-commit callbacks before releasing the lock. This does not extend the lease. Allow enough time for both the callback and the commit.

`lock.get_renewing(callback).await?` uses a fresh owner per invocation and renews every third of the lease while polling the callback. It returns `None` on contention and drops the callback future on renewal failure. This cannot stop detached work or undo writes. Use a driver with owner-checked refresh and keep the callback asynchronous.

For protected writes register the `openrust::cache::fence::FenceTable` migration. Call `openrust::cache::fence::Fence::acquire(&db, "orders:33", ttl).await?` before opening the business transaction. Only proceed on `Some(fence)`. Call `fence.guard(&mut tx).await?` before writing on the same connection and roll back on `false` or error. The guard locks the generation row until transaction end. Keep transactions short. Renew with `fence.refresh(ttl)` between transactions and call `fence.release().await?` after commit. Generations increase per resource; never delete or rewind rows. All writers must use the same authoritative database even during Redis failover. External services must enforce `fence.generation()` themselves.

```rust
let lock = cache::lock("reports:refresh", 30.seconds())?;
lock.block(2.seconds()).get(|| async {
    cache::forget("reports:total").await?;
    Ok(())
}).await?;
```

`cache::flexible` returns fresh values immediately. Between the fresh and stale limits it returns the cached value and schedules a background refresh. Both limits start at the last write. Once the value expires, the caller waits for the callback. The existing `Cache::flexible` facade defers refresh until application termination.

The background refresh checks the stored value and revision before and after the callback. If either is missing or changed, the refresh skips the write. The `memory`, `array`, `database` and standalone Redis drivers perform the final comparison and write atomically. Other drivers, including Redis Cluster, may allow a concurrent write between the check and the update.

Custom string stores may implement `Store::replace_pair`. Return `Ok(None)` only when unsupported. A mismatch returns `Ok(Some(false))` and stops the refresh without a fallback write.

```rust
let total = cache::flexible("reports:total", 5.seconds(), 30.seconds(), || async {
    Ok(cache::get::<u64>("reports:count").await?.unwrap_or_default())
}).await?;
```

`increment` and `decrement` return `None` for missing keys. `increment_or_add` sets the lifetime only on creation. With a zero lifetime, a missing key stays absent and the call returns the supplied amount.

## Configuration

The default store is selected by `CACHE_STORE` in `config/cache.rs`. Use `array` for application-local memory, `file` for a directory shared by local processes, or `database` for a shared PostgreSQL, MySQL or SQLite store.

Session data can use the [session cache](../the-basics/session.md#session-cache). The `session` store requires an active HTTP session and provides neither tags nor cache locks.

## Database cache tables {#database-cache-tables}

Run `./artisan migrate` against the configured database to apply the bundled migration for `cache` and `cache_locks`. If the migration is missing, generate it with `make:cache-table` or its `cache:table` alias. Rebuild the application before running the generated Rust migration.

```sh
./artisan make:cache-table
cargo build
./artisan migrate
```

The `expiration` columns in `cache` and `cache_locks` store Unix milliseconds in `BIGINT`. Permanent entries use a ten-year lifetime. Before upgrading, stop old workers, let active leases finish and clear disposable second-based entries. Widen custom integer columns to `BIGINT`. Do not share these tables with processes that use seconds.

## Memcached {#memcached}

Set `CACHE_STORE=memcached` to use Memcached. The default endpoint is `127.0.0.1:11211`. Set `MEMCACHED_HOST` and `MEMCACHED_PORT` to change it. Set both `MEMCACHED_USERNAME` and `MEMCACHED_PASSWORD` for a server configured for SASL PLAIN. On Unix, set `MEMCACHED_HOST` to the absolute socket path and `MEMCACHED_PORT=0` to use a Unix socket.

```dotenv
CACHE_STORE=memcached
MEMCACHED_HOST=127.0.0.1
MEMCACHED_PORT=11211
```

Set `cache.stores.memcached.servers` in `config/cache.rs` to use multiple servers. Each server takes `host`, `port`, and an optional positive `weight` (default 100). All application processes sharing the cache must use the same server list and weights. The `options` map accepts `connect_timeout_ms`, `timeout_ms`, `max_connections`, and `max_item_bytes`. Matching stores with the same `MEMCACHED_PERSISTENT_ID` share the connection pool within an application.

Values use OpenRust encoding. A missing counter returns `CacheError::MissingCounter`, and decrement stops at zero. Tag invalidation and owner-checked locks are supported. Memcached may evict entries, including lock owners, under memory pressure. `./artisan cache:clear memcached` flushes every configured server across all cache prefixes. Use dedicated servers if this scope is too broad.

## DynamoDB {#dynamodb}

Set `CACHE_STORE=dynamodb` and create a DynamoDB table with a string partition key named `key`. The default table is `cache`. Enable DynamoDB TTL on the numeric `expires_at` attribute so the service can reclaim expired rows. Cache reads check expiry even while a row awaits DynamoDB cleanup.

Set `DYNAMODB_CACHE_TABLE` to select the table and `AWS_DEFAULT_REGION` to select the region. Supply `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and optional `AWS_SESSION_TOKEN`, or use the AWS SDK credential chain. Use `DYNAMODB_ENDPOINT` for a custom endpoint such as DynamoDB Local.

The `attributes` configuration in `config/cache.rs` accepts `key`, `value`, and `expiration` names. Match the partition key and TTL configuration on the table. OpenRust stores JSON, bytes, and native DynamoDB numbers. The five-year expiry for `forever` also applies to an atomic `add` without a TTL.

The driver supports owner-checked locks. Locks without a positive lease use 24 hours. Cache tags and whole-table flush are unavailable. Use `./artisan cache:forget <key> dynamodb` to remove a single entry.

## Storage Cache {#storage-cache}

Set `CACHE_STORE=storage` to store cache records on a configured filesystem disk. `CACHE_STORAGE_DISK` selects the disk and uses the application's default disk when omitted. `CACHE_STORAGE_PATH` selects the cache directory relative to that disk.

```dotenv
CACHE_STORE=storage
CACHE_STORAGE_DISK=local
CACHE_STORAGE_PATH=framework/cache/items
```

Local and S3 disks use the same cache API. Expired or unreadable records are cache misses. Expired files can be overwritten by a later write or removed by a clear. Read-modify-write operations do not provide cross-process atomicity. This driver has no cache locks or tags.

`./artisan cache:clear storage` clears all cache-directory files across cache prefixes. An empty cache path clears files across the selected disk. Use a dedicated cache directory on a disk shared with ordinary files.

## Null Store {#null-store}

Set `CACHE_STORE=null` to select the `null` store, or use `Cache::store(Some("null"))` for a single operation. The cache manager also uses `null` when the application has no configured default store. Reads always miss. Writes and TTL changes return `false`, and counter operations return `CacheError::MissingCounter`. Forgetting keys, clearing values and clearing locks succeed without keeping state. Both handles for the same lock name can acquire it, so the `null` store provides no mutual exclusion.

```sh
./artisan cache:forget reports/latest null
./artisan cache:clear null --tags=reports
./artisan cache:clear null --locks
```

## Cache Usage

Use `Cache::store(Some("file"))` for a named store or call the facade directly for the default store. Entries hold JSON values or bytes. A positive `Ttl::Seconds` sets a lifetime, and `None` stores the value indefinitely. A zero or negative TTL deletes an entry when passed to `put`. `add` atomically inserts a missing entry. `touch` updates its lifetime. `pull` atomically retrieves and removes it.

The facade accepts native time spans such as `10.minutes()` in `put`, `put_many`, `add`, `touch`, `remember`, and `flexible`. Positive fractions of a second round up to the cache store's second precision. A named repository accepts the same duration via `Some(Ttl::from(10.minutes()))`.

The array, file, and database stores use the application's test clock for value expiration and lock leases. In application tests, `app.travel(...)` advances that clock without waiting for real time. Redis and Memcached expire entries on their server clocks. Blocking lock waits use elapsed real time.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache, time::ToSpan};

pub async fn cache_report() -> CacheResult<bool> {
    Cache::put("reports:latest", &Value::from("ready"), 10.minutes()).await
}
```

`cache:forget` removes one entry. `cache:clear` clears the selected data store, including every prefix sharing its database table. The lock store has a separate namespace. Cache files and database entries use OpenRust encoding.

```sh
./artisan cache:forget reports/latest file
./artisan cache:clear file
```

### Retrieving items from the cache {#retrieving-items-from-the-cache}

Use `get_or(key, default)` for a value or `get_or_else(key, resolve)` for an asynchronous fallback. Missing entries and cached JSON `null` use the default. A hit leaves the fallback untouched. Backend errors still propagate, and fallback results are only returned to the caller.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_title() -> CacheResult<Value> {
    Cache::get_or_else("reports:title", || async { Ok(Value::from("Untitled")) }).await
}
```

### Typed cache reads {#typed-cache-reads}

Use `string`, `integer`, `float`, `boolean`, or `array` without a default argument. Use `_or` for a default, such as `integer_or("reports:limit", 10)`, or `_or_else` for an asynchronous fallback. Missing entries and cached JSON `null` use the fallback; hits do not evaluate it. Incompatible cached values return `CacheError::InvalidType` even when a default exists. Numeric reads retain cache-specific validated numeric-string conversion; `array` accepts JSON arrays and objects.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_limit() -> CacheResult<i64> {
    Cache::integer_or("reports:limit", 10).await
}
```

Redis preserves the spelling and type of newly written numeric strings. Existing integer entries remain readable as integers. Incrementing or decrementing a numeric string converts it to an integer and preserves its lifetime. This conversion uses a Redis script.

### Batch operations {#cache-batch-operations}

`get_multiple(keys)` returns an ordered map of optional values. `get_multiple_or(keys, default)` fills missing and null entries with a shared default. `many_or` accepts per-key defaults and `many_or_else` resolves them lazily. Each batch reads the backend once. Use `set` and `set_multiple` to write, `delete` and `delete_multiple` to remove entries, and `clear` to flush the selected store. Batch deletion attempts remaining keys after a miss and returns `false` if any key was absent.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_state() -> CacheResult<Value> {
    let entries = Cache::many_or(&[
        ("reports:title", Value::from("Untitled")),
        ("reports:limit", Value::from(10)),
    ]).await?;
    Ok(entries["reports:title"].clone())
}
```

### Retrieve and store {#retrieve-store}

`remember` returns a cached value or resolves and stores it on a miss. `remember_with_warmth` returns `(value, warm)`. `warm` is `true` for a non-null cache hit. `remember_with_warmth_for` computes the TTL from the resolved value on a miss. `remember_forever` and its alias `sear` store the result without an expiry.

```rust
use openrust::{cache::{CacheResult, Ttl, Value}, support::facades::Cache};

pub async fn load_report() -> CacheResult<(Value, bool)> {
    Cache::remember_with_warmth("reports:latest", Some(Ttl::Seconds(60)), async {
        Ok(Value::from("ready"))
    }).await
}
```

### Stale while revalidate {#swr}

`flexible(key, [fresh, expires], resolve)` takes two durations in seconds from the same write. Before `fresh`, it reads the cached value. Between `fresh` and `expires`, it returns the stale value and defers refresh until after a successful response, command, or job. A cold or expired value is resolved before returning.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn refresh_report() -> CacheResult<Value> {
    Cache::flexible("reports:summary", [5, 10], || async {
        Ok(Value::from("ready"))
    }).await
}
```

Deferred refresh uses an atomic cache lock. A queued refresh skips its resolver if another caller has refreshed the same generation. A failed refresh leaves the old value available until its original expiry. `flexible_with` accepts two `Ttl` values and `FlexibleOptions` for a custom lock lease, owner token, or `always_defer` after failure. A repository call outside an application lifecycle can read stale data until expiry. Deferred resolvers capture owned values so they can outlive the request handler.

### Retrieve and delete {#retrieve-delete}

Use `pull_or(key, default)` or `pull_or_else(key, resolve)` with a default. Both use the store's atomic `pull` before resolving a missing or null value. If two callers pull the same non-null entry, only one receives it.

## Cache Memoization {#cache-memoization}

Use `Cache::memo(None)` for the default store or `Cache::memo(Some("redis"))` for a named store. The first lookup reads the backend. Repeated lookups reuse hits and misses in the current HTTP request or queue job. Changes made through the memoized repository invalidate the affected keys before forwarding to the backend. Writes made through the plain repository become visible after invalidation or in the next request or job. Outside a managed lifecycle, each call creates a separate memoized repository. A repository retained from a completed lifecycle reads the backend directly.

```rust
use openrust::{
    cache::{CacheResult, Value},
    contracts::cache::Repository as _,
    support::facades::Cache,
};

pub async fn report() -> CacheResult<Option<Value>> {
    let cache = Cache::memo(Some("redis"))?;
    let _ = cache.get("reports/latest").await?;
    Cache::memo(Some("redis"))?.get("reports/latest").await
}
```

On a store that supports tags, use `Cache::memo(Some("redis"))?.tags(&["reports", "daily"])?`. The same ordered list shares memoized hits and misses within the lifecycle. Reordering or repeating tags selects a different group. A tagged memoized write invalidates the affected key. Calling `flush()` on the tagged view clears the selected tags in the backend and invalidates all memoized tag groups for the store. Calling `clear()` clears the entire store, including untagged values. Call `flush_memoized()` to discard only the selected group’s memoized results.

On Redis, `flush_stale().await?` forwards to the selected tags and removes stale index references. It preserves live values and memoized results. A tag flush through a separate Redis repository leaves this lifecycle's memoized results available until the memoized view invalidates them.

## The cache helper {#the-cache-helper}

`cache!()` or `openrust::support::cache()` resolves the current application's manager. Use `.store(None)?` on it to get the default repository. `cache!(key).await?` reads a value as `Option<Value>`, and `cache!(key, default).await?` supplies a default.

The write form accepts a nonempty set of key/value pairs and an `Option<Ttl>`. Only the first entry is written. Use `Cache::put_many` to write all entries.

```rust
use openrust::{cache, cache::{CacheResult, Ttl, Value}};

pub async fn report() -> CacheResult<Value> {
    cache!({ "reports:latest" => Value::from("ready") }, Some(Ttl::Seconds(60))).await?;
    cache!("reports:latest", Value::from("pending")).await
}
```

## Repository settings {#cache-repository-settings}

`get_name`, `get_store`, and `get_event_dispatcher` expose the configured store name, backend, and dispatcher. A named repository keeps its name when cache events are disabled. A tagged repository inherits the name, dispatcher, and default lifetime of its parent at creation.

`put_with_default` uses `get_default_cache_time`, initially 3600 seconds; `None` means forever. An explicit `put(key, value, None)` also stores indefinitely. `Cache::set_default_cache_time`, `set_store`, and `set_event_dispatcher` update the actual shared default repository, including existing handles. The same setters on a named repository update that repository. Cloning copies settings while sharing the backend. `get_store` returns an owned `Arc`, so a previously acquired backend remains valid after replacement. Store implementations return `Cow<str>` from `get_prefix`; adapters can follow backend changes safely.

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn cache_report() -> CacheResult<bool> {
    let repository = Cache::store(Some("redis"))?;
    repository.set_default_cache_time(Some(60));
    let reports = repository.tags(&["reports"])?;
    reports.put_with_default("latest", &Value::from("ready")).await
}
```

## Manager and extensions {#cache-manager-extensions}

`get_default_driver` and `set_default_driver` read and change the current application's default selection. `store(Some("name"))` reuses a resolved repository; `resolve("name")` resolves a fresh one. `build(config)` constructs an on-demand store, and `repository(store, config)` wraps a custom backend. `forget_driver(None)` forgets the current default, `forget_drivers(&["first", "second"])` forgets a list, and `purge` removes a selected resolved instance. Existing handles remain valid.

`extend` registers a custom driver creator. Macros use the actual selected repository and share a registry within one application's manager, including named, tagged, and memoized repositories. Other applications have separate registries. `mixin` accepts named `CacheMacro` callbacks and a replacement flag; `has_macro`, `flush_macros`, and `macro_call` inspect, clear, and invoke them. Unknown names return `CacheError::UnknownMacro`.

```rust
use openrust::{cache::CacheResult, support::facades::Cache};

pub async fn register_report_macro() -> CacheResult<()> {
    Cache::r#macro("report", |repository, _| Box::pin(async move {
        repository.get_or("reports:title", "Untitled".into()).await
    }))?;
    let _title = Cache::macro_call("report", vec![]).await?;
    Ok(())
}
```

New repositories capture the event dispatcher at construction. `refresh_event_dispatcher` updates resolved repositories after changing the application's dispatcher binding; `set_event_dispatcher` explicitly changes the default repository. `set_application` changes the manager's application for future resolution without discarding resolved stores or creators. An in-progress resolution retains its original application. Use this lifecycle operation deliberately when embedding multiple applications.

`lock_with_owner` accepts an explicit owner token; `restore_lock` uses that token to restore ownership. A memoized wrapper starts with its own 3600-second default lifetime and no store name or outer dispatcher; its underlying repository performs real I/O and events.

## Cache Tags {#cache-tags}

Use `Cache::tags` for the default store or `Cache::store(Some("array"))?.tags(...)` for a named store. The `array`, `redis`, `failover`, and `null` stores accept tags. Other directly selected stores currently return a tagging error.

```rust
use openrust::{
    cache::{CacheError, Ttl, Value},
    contracts::cache::Repository as _,
    support::facades::Cache,
};

async fn store_report() -> Result<bool, CacheError> {
    Cache::tags(&["reports", "daily"])?
        .put("latest", &Value::from("ready"), Some(Ttl::Seconds(60)))
        .await
}
```

Read the item with the same ordered list, including any repeated names. To invalidate any item tagged `daily`, call `Cache::tags(&["daily"])?.flush().await?`. The flush preserves plain entries and entries carrying only unrelated tags. Tagged flushes change generations. With `array` and `failover`, previous entries become unreachable and expire according to their original TTL. A directly selected Redis store also deletes the retired keys in batches. Tagged writes and index updates use a single Redis script, and the active generation can accept new writes while retired keys are removed.

To remove stale references from selected Redis tags, call `Cache::tags(&["daily"])?.flush_stale().await?`. It preserves live values and other tag indexes. An empty list leaves the store untouched.

Run `./artisan cache:prune-stale-tags redis` to prune the entire store. Both forms use the Redis server clock and the expiry recorded in each sorted set, and remove references whose value keys are already missing. Pruning changes only the indexes. It preserves the cache values and the references to existing entries without an expiry. Pass a store name, or omit it to use the default store.

With a built-in non-Redis store such as `array`, the command succeeds without pruning. For example, `./artisan cache:prune-stale-tags array` leaves Redis tag indexes untouched even when Redis is the default cache store.

On Redis Cluster, store-wide pruning also discovers tag indexes on the primary that owns the store's tag slot. If Redis evicts the index registry, pruning rediscovers surviving indexes, removes stale references, and keeps live values. If a pending generation’s index and registry entry are both missing, pruning removes the pending record. Pruning also discards malformed pending generation identifiers. The command checks up to 128 pending generations at a time in a same-slot Redis operation. It keeps any pending generation that still has indexed values so a later tag flush can finish.

On Redis Cluster, `flush_stale()` finds surviving indexes across generations of the selected tags. It also removes empty and malformed pending generation records for those tags, including records whose index was evicted. It unregisters missing indexes for those tags even when they have no pending retirement record. It also removes malformed registrations attributable to the selected tags while leaving the referenced Redis keys intact. Store-wide pruning can remove registrations whose tag cannot be determined. Pending generations with live references are left for a later tag flush.

A tag index with an unexpected Redis key type causes pruning to fail even if its registry entry is missing. A pending generation set with an unexpected key type also fails pruning when its tag is in scope. The command exits with status 1. Restore the expected key type and run the cleanup again.

During Redis Cluster slot migration, Redis may return `TRYAGAIN` when a cleanup batch references missing keys or its keys are split between nodes. When it does, `flush_stale()` returns an error and `cache:prune-stale-tags` exits with status 1. After slot migration completes, run the same cleanup again. Batches that already completed stay applied, and retrying skips references that were already removed.

If a Redis Cluster tag flush is interrupted, run `./artisan cache:clear redis --tags=artists` again to finish removing the retired values. A retry processes retired generations in batches and discards malformed generation identifiers. If a Redis key has an unexpected type, the command exits with status 1. Restore the expected key type before retrying.

On Redis Cluster, a tagged cache namespace uses one hash slot derived from the connection and store prefixes. This keeps each value and its tag indexes in the same slot for atomic Lua updates. When `forget` or `pull` removes the last member of a tag index, the same update removes its registry entry. Tag flushes and pruning process indexes in batches. Both remove malformed references and references outside the store’s tagged namespace without modifying the keys they name. Pruning also unregisters malformed index entries. If an interrupted tag flush leaves an old generation pending, pruning clears that record once the generation's index is empty. Untagged keys continue to use normal cluster routing. Distribute tagged workloads across stores or prefixes when one slot becomes a bottleneck.

## Atomic Locks

Use `Cache::lock` to create a lock handle. `get` tries once and `block` waits for a bounded interval. An owner can release or refresh a live lock. To release it from another process, pass the owner token to `Cache::restore_lock`. Use a finite lease to recover if the process ends before release.

### File locks across processes {#managing-locks-across-processes}

The file store coordinates processes that use the same cache directory on the host’s local filesystem. On Windows, pass the token from the acquiring process to `Cache::restore_lock` in the releasing process. Keep the lock directory and cache prefix the same in both applications.

### Lock status and retry interval {#lock-status}

`is_locked().await?` checks whether the backend holds the lock. `is_owned_by(token).await?` compares an owner token, while `is_owned_by_current_process().await?` compares the token of this handle. `is_owned_by(None).await?` checks for no owner. Status checks do not acquire or renew a lock. The `null` store always reports unlocked and uses the handle token for ownership checks.

`between_blocked_attempts_sleep_for(milliseconds)` sets the interval for `block` and `block_with` on the returned handle. The default is 250 ms. A zero interval yields to other Tokio tasks between attempts.

Use native time spans for lock leases, retry intervals, and waits. `block_for` waits for acquisition, and `block_with` accepts the same time parameters for a scoped callback. A restored handle can renew an active lease using `refresh_for(10.seconds())`. Direct lease durations must be positive. The existing optional `Duration` API remains available for driver-specific default leases.

```rust
use openrust::{cache::CacheResult, support::facades::Cache, time::ToSpan};

pub async fn ready_for_report() -> CacheResult<bool> {
    let mut lock = Cache::lock("report", 10.seconds())?
        .between_attempts(25.milliseconds())?;
    lock.block_for(2.seconds()).await?;
    let owned = lock.is_owned_by_current_process().await;
    lock.release().await?;
    owned
}
```

### Run a callback while holding a lock {#lock-callbacks}

Use `get_with` to try once or `block_with` to wait. Both take ownership of the handle and release its lock after the callback returns, including an error result. `get_with` returns `None` on contention. `block_with` returns `CacheError::LockTimeout` on timeout. Neither invokes the callback when acquisition fails.

```rust
use std::time::Duration;

use openrust::{
    cache::{CacheResult, Ttl, Value},
    support::facades::Cache,
};

pub async fn cache_report() -> CacheResult<Option<bool>> {
    Cache::lock("report", Some(Duration::from_secs(10)))?
        .get_with(|| async {
            Cache::put("reports/latest", &Value::from("ready"), Some(Ttl::Seconds(60))).await
        })
        .await
}
```

Tokio schedules cleanup if the future is cancelled or the callback panics. A finite lease still lets the lock expire when runtime shutdown prevents cleanup.

### Concurrency limiting {#concurrency-limiting}

`Cache::without_overlapping(key, callback).await?` runs one callback at a time for that key and waits up to 10 seconds. `without_overlapping_with(key, callback, lock_for, wait_for, owner)` takes the lease and wait in seconds and an optional owner token. A zero lease uses the store's default. An unavailable lock returns `CacheError::LockTimeout`.

Use `Cache::funnel` to allow several concurrent callbacks. All application instances must use the same shared lock store, cache prefix, limiter name, and limit. Set the lease long enough for a callback to finish. Once it expires, another caller can take the slot. A `null` store allows every caller through.

```rust
use openrust::{cache::CacheResult, support::facades::Cache};

pub async fn generate_report() -> CacheResult<&'static str> {
    Cache::funnel("reports:generate:")?
        .limit(3)
        .release_after(60)
        .block(10)
        .then_with(|| async { Ok("generated") }, |_| async { Ok("busy") })
        .await
}
```

Set the slot count with `limit`. The default lease and wait are 60 and 3 seconds. `sleep(milliseconds)` defaults to 250 ms. Set `block(0)` to scan the slots once. Use `then(callback)` to receive `CacheError::LimiterTimeout`, or `then_with(callback, fallback)` to handle that error in a callback. Use `Cache::store(Some("redis"))?.funnel(name)?` to select a named store. Stores without atomic locks return `CacheError::LocksUnsupported`.

### Clearing cache locks {#clearing-cache-locks}

Use `Cache::flush_locks().await?` for the default store, or `Cache::store(Some("database"))?.flush_locks().await?` for a named store. Artisan accepts the same optional store name.

```sh
./artisan cache:clear database --locks
./artisan cache:clear redis --tags=reports,daily
```

The lock command clears all locks in the selected lock store, including locks from other prefixes that share that backend. Array and file stores keep lock records separate from value records. Database stores require a separate lock table. Redis clears the entire dedicated lock database. Use a different database number on a shared Redis server. For different addresses with the same database number, the cache store checks the Redis server IDs before clearing. The connection must permit `INFO SERVER` in that case.

Lock-only clearing supports a dedicated standalone database or a dedicated cluster. Redis flushes the entire lock backend. The cache and lock connections must point to different databases or clusters. When a cluster is involved, allow `CLUSTER INFO`, `CLUSTER NODES`, and `INFO CLUSTER` on a standalone peer so the cache store can detect aliases before clearing. [Redis cluster setup](../database/redis.md)

`--tags` clears matching tagged values. Combining nonempty `--tags` with `--locks` fails.

## Redis Store

Set `CACHE_STORE=redis` to use the [Redis connections](../database/redis.md) for caching. Cache pull uses the Redis `GETDEL` command. Redis 6.2 or later is required for that operation.

`cache:clear redis` clears the entire logical database selected by the Redis cache store, including keys from other prefixes in that database. A lock connection using a separate database retains its locks.

## Cache Failover {#cache-failover}

Malformed JSON returned by a string store does not trigger failover. The typed repository reports the key as present through `has`. Calls to `get`, `many` and `pull` return a decoding error without deleting the value. `remember` can replace it after its callback succeeds.

A failover repository keeps the member instances it resolved when created. Replacing a member with `add_store` does not redirect existing reads, writes or locks. To use the replacement, call `manager.forget_driver(Some("failover"))?` and resolve the chain again. Finish work holding locks on the old backend before switching.

Set `CACHE_STORE=failover` to make `failover` the default cache store. In `config/cache.rs`, the `stores` list for that driver defines the order. The application defaults to `database` followed by `array`. Use `["redis", "database", "array"]` to try Redis first.

After a failure, the store is skipped for 10 seconds. The first request after cooldown retries it. The last store is never skipped. A miss, `false`, or a value type error does not trigger failover. If every store fails, the last error is returned. Writes to a backup may no longer be visible once the primary recovers.

Listen to `openrust::cache::events::CacheFailedOver` in the application dispatcher for newly failed stores. The event carries `store_name` and an `exception` message. Repeated failures of the same store only emit again after an operation in which it did not fail. Locks are created, restored, renewed, released and cleared only on the first store, even during cooldown.

```rust
use openrust::{
    cache::{CacheManager, CacheResult, Value},
    contracts::cache::Repository as _,
};

pub async fn cache_status(manager: &CacheManager) -> CacheResult<Option<Value>> {
    manager.store(Some("failover"))?.get("status").await
}
```

## Adding Custom Cache Drivers {#adding-custom-cache-drivers}

Implement `openrust::contracts::cache::Store` for your backend. Register the driver during a service provider's `boot` method, before resolving any store that uses it. This example registers a driver backed by an isolated in-memory store.

```rust
use std::sync::Arc;

use openrust::{cache::ArrayStore, support::facades::Cache};

Cache::extend("project", |manager, config| {
    manager.repository(Arc::new(ArrayStore::new()), config)
})?;
```

Set the named store's `driver` to `project` in `config/cache.rs`. The callback receives the manager and the full store configuration. Use `manager.get_container()` for application services, and `manager.repository(..., config)` to retain the store name and event settings. Store resolution is synchronous. Construct the backend in the callback and perform asynchronous I/O in its cache operations.

The manager creates a named repository on first use and reuses it. Replacing a creator takes effect for the next resolution after `Cache::forget_driver(Some("reports"))?` or `Cache::purge(Some("reports"))?`. Use `Cache::build(config)?` for a repository with its own configuration and lifetime.

## Cache Events {#cache-events}

Register listeners for cache events such as `CacheHit::NAME`, `KeyWritten::NAME` and `CacheLocksFlushed::NAME` through the application event dispatcher. Events in `openrust::cache::events` carry the selected store name. Read and write events expose the developer's key and ordered tags where applicable. Bulk reads dispatch `RetrievingManyKeys`, followed by a hit or miss for each requested key.

Set `events: false` on an individual store in `config/cache.rs` to disable its repository events. Failover repositories default to disabled and still use the event settings of each backing store. Memoized repositories forward events when they access the backing store. Repeated reads served from the memoized snapshot don't produce another event.

If a synchronous listener fails, the operation returns its error. An error from a listener before a write prevents the write. An error after the write leaves the stored value in place. For atomic `pull`, the retrieval and removal pre-events both run before the store operation.

To assert a cache hit in a test, seed `reports/latest` and call the repository from a booted `TestApp`:

```rust
use openrust::{cache::events::CacheHit, contracts::cache::Repository as _};

let events = app.fake_events(&[CacheHit::NAME]).await?;
let _ = cache.get("reports/latest").await?;
events.assert_dispatched(CacheHit::NAME);
```


## Inspecting and restoring locks

The `Lock` contract exposes `current_owner()` to inspect the backend owner without acquiring a lock and `force_release()` to release it regardless of the current handle’s owner. `LockProvider::restore_lock(name, owner)` reconstructs a handle from its saved owner token. These methods are also available through trait objects; restoration does not acquire or renew the lock.
