# Redis

Enable `redis` before selecting Redis for cache, sessions or queues. Horizon requires Redis. For Redis event recording use `telescope,redis`. For cross-node broadcasting use `reverb,redis`. A single Reverb listener can run without Redis.

Use `openrust::redis::manager()` in an application scope or `RedisManager::new(&settings)` with `config::redis::Redis`. `default_connection()` and `connection("reports")` return typed handles. Invalid definitions fail on lookup. For repository configuration and low-level connections, migrate to `RedisManager::from_repository(repository)`, `raw_connection(Some("reports"))` and `purge_raw(None)`.

Typed connection URLs and cluster seeds must not be blank. A typed manager treats `client`, `options` and `clusters` as ordinary connection names. These names remain reserved when exporting to `database.redis` or registering through the Facade.

## Configuration

Define connections under `database.redis` in `config/database.rs`. The application provides a `default` connection and a `cache` connection. Configure the host, port and credentials through `REDIS_HOST`, `REDIS_PORT`, `REDIS_USERNAME` and `REDIS_PASSWORD`. Both connections use the logical database selected by `REDIS_DB`, which defaults to 0. Set `REDIS_CACHE_DB` to select a separate database for cache data. Clearing the Redis cache with `cache:clear redis` removes all keys in the cache database, including keys shared with other uses.

`REDIS_URL` can specify a Redis endpoint. A database in the URL takes precedence over the configured database. Use a URL without a database path to keep separate logical databases on the same server.

### Sentinel primary discovery {#sentinel}

The client queries the configured Sentinels concurrently and requires a strict majority of addresses to confirm the same primary. Use three independent Sentinels and avoid aliases for the same instance. Two addresses require both responses; three tolerate one unresponsive Sentinel. Discovery fails on timeout or lack of agreement. Majority discovery does not fence writes or interrupt commands already in flight.

Set both `REDIS_SENTINEL_SERVICE=orders` and `REDIS_SENTINEL_URLS=redis://s1:26379,redis://s2:26379,redis://s3:26379` for the default and cache connections. Supply Sentinel credentials in each Sentinel URL. Data nodes retain the connection's credentials, database and TLS mode. For a single typed connection use `ConnectionConfig::sentinel("redis://data/4", "orders", ["redis://s1:26379"])`. The application must be able to reach the addresses reported by Sentinel. Custom TLS certificate files are unsupported in this mode.

Shared connections cache discovery for up to one second and replace the transport on address changes. New blocking connections, subscriptions and resubscriptions also resolve the primary. Discovery failure never falls back to the static host. Asynchronous replication can still lose acknowledged writes. Subscriptions do not replay missed messages. Reconcile ambiguous writes by business key.

To build `database.redis` from typed settings, use `openrust::config::redis::Redis::from_env(env)?.into_value()?`. Unlike the skeleton, the typed defaults select database 0 for `default` and 1 for `cache`. A database in the URL applies to both. An explicit `.database(2)` overrides the URL. Connection and response timeouts default to 1 and 5 seconds respectively.

Register a named connection at runtime with `Redis::add_connection`. Replacing or removing a definition leaves existing handles usable. `purge` clears the cached handle but keeps the definition.

```rust
use openrust::{config::redis::ConnectionConfig, redis::Redis};
use std::time::Duration;

Redis::add_connection(
    "reports",
    ConnectionConfig::new("redis://127.0.0.1:6379")
        .database(2)
        .response_timeout(Duration::from_secs(10)),
)?;
let reports = Redis::connection(Some("reports"))?;
Redis::remove_connection("reports")?;
```

### Typed connections {#typed-connections}

Default-connection shortcuts such as `redis::set`, `redis::get`, `redis::hset`, `redis::lpush`, `redis::sadd` and `redis::zadd` apply the configured prefix to keys, just like the facade. Pass unprefixed keys to `redis::exists` and `redis::del`, including when supplying multiple keys.

`connection.eval()` takes raw keys. It uses `EVALSHA` and loads the script with `SCRIPT LOAD` only after `NOSCRIPT`. The Redis account needs permission for both commands.

`redis::connection("reports")` and `redis::default_connection()` share the connection manager with the facade. Raw commands, pipelines and transactions use keys exactly as supplied. Include any required prefix yourself.

```rust
use openrust::redis;

let connection = redis::default_connection()?;
let count: i64 = connection.command("INCR").arg("reports:views").await?;
let (views, ttl): (i64, i64) = connection.transaction(|batch| {
    batch.cmd("GET").arg("reports:views");
    batch.cmd("TTL").arg("reports:views");
}).await?;
```

Use `pipeline` for a batch or `transaction` for an atomic batch. On a standalone server, `subscribe` and `psubscribe` return a stream of messages. `publish` sends strings unchanged and serializes other values as JSON. Read messages with `text()` or `json::<T>()`.

### Clusters {#clusters}

Add a named seed list under `database.redis.clusters` in `config/database.rs`. For a name defined both directly and under `clusters`, OpenRust uses the direct connection. `options.cluster` selects native Redis Cluster with the value `redis`. Native Cluster uses database 0 and discovers the remaining nodes from the seeds.

```json
{
  "clusters": {
    "sharded": [
      { "host": "127.0.0.1", "port": 7000 },
      { "url": "redis://127.0.0.1:7001/0" }
    ]
  }
}
```

Use `Redis::connection(Some("sharded"))` to select the cluster. Raw commands take Redis arguments. When a Redis command needs multiple keys in one slot, use a common hash tag such as `{reports}`.

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn cluster_report() -> RedisResult<Option<Vec<u8>>> {
    let connection = Redis::connection(Some("sharded"))?;
    connection.set("{reports}:latest", b"ready").await?;
    connection.get("{reports}:latest").await
}
```

When Redis returns `MOVED` or `ASK`, the Redis client follows the redirection for built-in single-key operations, including cache locks. The first seed’s `max_retries` limits these redirections. Set it to zero to return redirection errors directly. If the connection drops before Redis replies, the Redis client returns an error. The application decides whether to retry because Redis may already have applied the command. Later requests reconnect and discover the new primary after failover. For other raw keyed commands, OpenRust uses Redis `COMMAND GETKEYS` on redirection and follows the redirect if all reported keys match its slot. Grant `COMMAND GETKEYS` to use this fallback. When slot verification fails, the original redirect is returned. A command sent to multiple slots can have succeeded on some shards before another rejects it, so handle such failures as partial results. The queue worker opens a dedicated standalone or cluster connection using `connect_timeout`. The worker bounds each blocking wait independently of `response_timeout`. During slot migration, Redis can return `TRYAGAIN` for same-slot commands when their keys are split between nodes, including atomic tagged cache operations.

For TLS, use `rediss://` on every seed and make the issuing CA available to the process trust store. The client verifies certificates on discovered nodes and when following redirects. If Redis sends an empty endpoint, the Redis client reuses the hostname or IP of the node that replied and connects to the port in the redirect.

For a private CA or client certificate, set `database.redis.options.tls`. Its optional `ca` points to a PEM CA file. Set both `cert` and `key` to PEM file paths for client authentication. These files apply to `rediss://` connections and clusters whose first seed uses `rediss://`. Use `rediss://` on every seed in a TLS cluster.

## Interacting With Redis

Use the `Redis` facade inside the application scope. `Redis::get` returns optional bytes, and `Redis::set` writes bytes. These methods apply `REDIS_PREFIX`. Select another connection with `Redis::connection(Some("cache"))`.

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn redis_report() -> RedisResult<Option<Vec<u8>>> {
    Redis::set("reports/latest", b"ready").await?;
    Redis::get("reports/latest").await
}
```

Use `redis::set_ex` or `redis::expire` with native time spans. Positive fractions of a second round up. The module function `redis::ttl` returns `redis::client::IntegerReplyOrNoOp`: `IntegerReply(seconds)` for an expiring key, `ExistsButNotRelevant` for a persistent key and `NotExists` for a missing key. For integer replies, use the facade `Redis::ttl` (seconds, `-1`, or `-2`, respectively).

```rust
use openrust::{redis, time::ToSpan};

redis::set_ex("reports/latest", b"ready", 5.minutes()).await?;
redis::expire("reports/latest", 30.seconds()).await?;
let remaining = redis::ttl("reports/latest").await?;
```

Use `command` for raw Redis commands. To apply the configured prefix, build the key with `Redis::default_connection()?.key("name")` from the facade and pass it as the command argument. Pub/Sub uses a dedicated connection. Call `subscribe` or `psubscribe` on a typed connection from `redis::default_connection()` or `redis::connection(name)`, then read messages with `next`.

A standalone subscription retries for up to 30 seconds after a disconnect, restoring its channels or patterns. Retry delays start at 100 ms and double up to 5 seconds. Redis does not replay missed messages. If recovery fails, the stream ends.

Standalone shared connections send `PING` before use after more than five seconds without a reply. A dropped connection allows one retry for selected reads such as `GET`. A `READONLY` rejection allows one retry of the single command on a new connection. Timeouts and lost write replies do not trigger replay. Pipelines and transactions are never replayed.

A lost command connection reconnects for subsequent requests. A command with an uncertain outcome can return an error. Only retry operations that your application can safely repeat. The reconnect budget and delay bounds come from `REDIS_MAX_RETRIES`, `REDIS_BACKOFF_BASE` and `REDIS_BACKOFF_CAP`.

Enable the `redis` debug target to log each command or pipeline once, including any internal retries in its duration. Records contain the connection name, command, command count, elapsed milliseconds and a normalized error code on failure. Command arguments and server error messages are omitted.

## Redis Cache

Set `CACHE_STORE=redis` to select Redis as the default cache. The cache uses `REDIS_CACHE_CONNECTION` for data and `REDIS_CACHE_LOCK_CONNECTION` for locks, with defaults of `cache` and `default`. See [Cache](../digging-deeper/cache.md) for expiry and lock operations.

Set `REDIS_CACHE_CONNECTION` or `REDIS_CACHE_LOCK_CONNECTION` to a cluster name for cache values or individual locks. Cluster batch reads preserve input order across slots. Batch writes route each entry separately. `cache:clear` clears all primary nodes. Tagged cache also supports clusters. See [cache tags](../digging-deeper/cache.md#cache-tags) for flushing and pruning. During an explicit slot redirection, cache batch reads fall back to individual key reads.

Lock-only clearing supports a dedicated standalone database or a dedicated cluster. Redis flushes the entire lock backend. The cache and lock connections must point to different databases or clusters. When a cluster is involved, allow `CLUSTER INFO`, `CLUSTER NODES`, and `INFO CLUSTER` on a standalone peer so the Redis client can detect aliases before clearing.

## Rebuilding and extending connections

`RedisManager::purge(name)` evicts the cached connection without invalidating existing handles. `extend(client, creator)` registers a factory taking the connection settings and key prefix. The factory can resolve another named connection. Circular dependencies within the manager return `RedisError::InvalidConfiguration`. Replacing a definition during initialization prevents the old result from entering the new cache. Unknown clients do not fall back to the default driver.
