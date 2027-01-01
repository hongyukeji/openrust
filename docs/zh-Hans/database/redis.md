# Redis

将缓存、会话或队列切换到 Redis 前启用 `redis`。Horizon 依赖 Redis。记录 Redis 命令使用 `telescope,redis`，跨节点广播使用 `reverb,redis`。单节点 Reverb 可独立运行。

在应用作用域中调用 `openrust::redis::manager()`，或将 `config::redis::Redis` 传给 `RedisManager::new(&settings)`。`default_connection()` 和 `connection("reports")` 返回类型化连接，配置错误在解析对应名称时返回。配置仓库和底层连接调用请迁移到 `RedisManager::from_repository(repository)`、`raw_connection(Some("reports"))` 和 `purge_raw(None)`。

类型化连接和集群节点的 URL 不能为空。类型化管理器可使用 `client`、`options` 和 `clusters` 作为连接名。导出到 `database.redis` 或通过 Facade 注册时，这些名称仍为保留字段。

## 配置

在 `config/database.rs` 的 `database.redis` 下定义连接。应用提供 `default` 和 `cache` 连接。通过 `REDIS_HOST`、`REDIS_PORT`、`REDIS_USERNAME` 和 `REDIS_PASSWORD` 配置地址及凭据。两个连接默认共用 `REDIS_DB` 指定的逻辑库，未设置时使用库 0。可用 `REDIS_CACHE_DB` 为缓存数据指定独立的逻辑库。执行 `cache:clear redis` 会清空缓存逻辑库的所有键，包括同库的其他用途键。

可通过 `REDIS_URL` 配置端点。URL 内的库号优先于配置库号。要让两个连接使用同一 Redis 实例的不同逻辑库，请使用省略库号的 URL。

### Sentinel 主节点发现 {#sentinel}

客户端并发查询配置的哨兵，要求超过半数的地址确认同一个主节点。请配置三个独立哨兵，避免同一实例使用多个别名。配置两个时两者都必须响应；配置三个时允许一个无响应。发现超时或未达多数时拒绝建立新连接。多数确认不能替代业务写入的代次校验，也不会中断已经发出的命令。

同时设置 `REDIS_SENTINEL_SERVICE=orders` 和 `REDIS_SENTINEL_URLS=redis://s1:26379,redis://s2:26379,redis://s3:26379`，让默认和缓存连接自动发现主节点。哨兵凭据分别放入哨兵 URL，数据节点仍使用原连接的凭据、逻辑库和 TLS 模式。仅为指定连接启用时可用 `ConnectionConfig::sentinel("redis://data/4", "orders", ["redis://s1:26379"])`。哨兵返回的地址须能从应用访问。此模式不支持自定义 TLS 证书文件。

共享连接最多缓存发现结果一秒，地址变化后更换连接。建立阻塞连接、订阅或重新订阅时也会发现主节点。发现失败不会回退到静态主机。故障转移仍可能丢失已确认的异步复制写入，订阅断开期间的消息不会补发。结果不明的写入须按业务键核对。

可用 `openrust::config::redis::Redis::from_env(env)?.into_value()?` 构建 `database.redis`。与骨架不同，类型化配置默认让 `default` 使用库 0，`cache` 使用库 1。URL 中的库号对两者生效，显式调用 `.database(2)` 可覆盖 URL。连接与响应超时默认为 1 秒和 5 秒。

运行时可通过 `Redis::add_connection` 注册命名连接。替换或移除定义不会使已取得的连接失效。`purge` 只清除缓存的连接，保留定义。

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

### 类型化连接 {#typed-connections}

默认连接的快捷命令（如 `redis::set`、`redis::get`、`redis::hset`、`redis::lpush`、`redis::sadd` 和 `redis::zadd`）与 Facade 一样自动添加键前缀。使用 `redis::exists` 和 `redis::del` 时，即使传入多个键，也无需手动添加前缀。

`connection.eval()` 按原样使用键。客户端先执行 `EVALSHA`，仅在返回 `NOSCRIPT` 时执行 `SCRIPT LOAD` 并重试。Redis 账号需要这两条命令的权限。

`redis::connection("reports")` 和 `redis::default_connection()` 与 Facade 共用连接管理器。原生命令、管道和事务按原样使用键，需要前缀时请显式添加。

```rust
use openrust::redis;

let connection = redis::default_connection()?;
let count: i64 = connection.command("INCR").arg("reports:views").await?;
let (views, ttl): (i64, i64) = connection.transaction(|batch| {
    batch.cmd("GET").arg("reports:views");
    batch.cmd("TTL").arg("reports:views");
}).await?;
```

用 `pipeline` 批量执行命令，用 `transaction` 原子执行一组命令。单机连接的 `subscribe` 和 `psubscribe` 返回消息流。`publish` 原样发送字符串，其他值序列化为 JSON。通过 `text()` 或 `json::<T>()` 读取消息。

### 集群 {#clusters}

在 `config/database.rs` 的 `database.redis.clusters` 中定义具名种子节点列表。同名直连和集群同时存在时，优先使用直连。`options.cluster` 使用 `redis` 选择原生 Redis Cluster。集群使用数据库 0，并通过种子节点发现其他节点。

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

通过 `Redis::connection(Some("sharded"))` 选择集群。原始命令接受 Redis 参数。需要多个键处于同一槽位时，使用共同的哈希标签，例如 `{reports}`。

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn cluster_report() -> RedisResult<Option<Vec<u8>>> {
    let connection = Redis::connection(Some("sharded"))?;
    connection.set("{reports}:latest", b"ready").await?;
    connection.get("{reports}:latest").await
}
```

Redis 返回 `MOVED` 或 `ASK` 时，Redis 客户端会为内置单键操作跟随重定向，包括缓存锁。重定向次数由首个种子节点的 `max_retries` 限制，设为零时直接返回重定向错误。连接中断时 Redis 可能已经执行命令，框架会返回错误并让后续请求重连。主节点切换后，后续请求可以发现新的主节点。其他带键的原始命令收到重定向时，框架用 Redis 的 `COMMAND GETKEYS` 核对全部键，确认都属于目标槽后才跟随。此机制需要授权 `COMMAND GETKEYS`。核对失败时返回原始重定向错误。跨槽命令的部分分片可能已执行，应用应按部分成功处理。队列 Worker 通过 `connect_timeout` 限制单机或集群专用连接的建立时间。每次阻塞等待由 Worker 单独限时，不受 `response_timeout` 限制。迁槽期间，同槽命令涉及的键分处两个节点时，Redis 可能返回 `TRYAGAIN`，标签缓存的原子操作也适用。

启用 TLS 时，所有种子都使用 `rediss://`，并将签发证书的 CA 加入进程信任库。客户端连接发现的节点和跟随重定向时都会校验证书。Redis 返回空主机名时，框架沿用实际响应节点的主机名或 IP，并使用重定向给出的端口。

使用私有 CA 或客户端证书时，在 `database.redis.options.tls` 中配置 PEM 文件路径。`ca` 可选，客户端认证需要同时配置 `cert` 和 `key`。文件适用于 `rediss://` 单节点连接，以及首个种子使用 `rediss://` 的集群。TLS 集群的每个种子都应使用 `rediss://`。

## 与 Redis 交互

在应用作用域内使用 `Redis` 门面。`Redis::get` 返回可选字节值，`Redis::set` 写入字节，两者都会应用 `REDIS_PREFIX`。用 `Redis::connection(Some("cache"))` 选择其他连接。

```rust
use openrust::{redis::RedisResult, support::facades::Redis};

pub async fn redis_report() -> RedisResult<Option<Vec<u8>>> {
    Redis::set("reports/latest", b"ready").await?;
    Redis::get("reports/latest").await
}
```

使用 `redis::set_ex` 或 `redis::expire` 传入原生时间区间。正的亚秒时长向上取整。模块函数 `redis::ttl` 返回 `redis::client::IntegerReplyOrNoOp`：有过期时间的键返回 `IntegerReply(seconds)`，永久键返回 `ExistsButNotRelevant`，不存在的键返回 `NotExists`。需要整数结果时使用 Facade 的 `Redis::ttl`，分别返回剩余秒数、`-1` 或 `-2`。

```rust
use openrust::{redis, time::ToSpan};

redis::set_ex("reports/latest", b"ready", 5.minutes()).await?;
redis::expire("reports/latest", 30.seconds()).await?;
let remaining = redis::ttl("reports/latest").await?;
```

使用 `command` 执行原始 Redis 命令。需要应用配置的键前缀时，通过门面 `Redis::default_connection()?.key("name")` 构造键，再作为命令参数传入。Pub/Sub 使用独立连接。对 `redis::default_connection()` 或 `redis::connection(name)` 返回的类型化连接调用 `subscribe` 或 `psubscribe`，再用 `next` 读取消息。

单机订阅断线后最多用 30 秒恢复原频道或模式订阅。重试间隔从 100 毫秒开始倍增，最长为 5 秒。Redis 不会补发断线期间的消息。恢复失败时，消息流结束。

单机共享连接超过 5 秒未收到回复，再次使用前会先发 `PING`。连接断开时，`GET` 等指定读命令可重试一次。单条命令被 `READONLY` 明确拒绝后，可换新连接重试一次。超时或写入后丢失回复不会触发重放。管道和事务不会自动重放。

命令连接中断后，连接管理器会为后续请求重连。结果未确认的命令可能返回错误，应用应只重试可安全重复的操作。连接重试次数与延时上下限通过 `REDIS_MAX_RETRIES`、`REDIS_BACKOFF_BASE` 和 `REDIS_BACKOFF_CAP` 配置。

开启 `redis` 目标的调试日志后，每条命令或每个管道记录一次，耗时包含内部重试。日志包含连接名、命令、命令数量、耗时毫秒数，失败时附规范化错误码，不记录命令参数和服务端错误原文。

## Redis 缓存

设置 `CACHE_STORE=redis` 可选择 Redis 作为默认缓存。`REDIS_CACHE_CONNECTION` 指定数据连接，`REDIS_CACHE_LOCK_CONNECTION` 指定锁连接，默认分别为 `cache` 和 `default`。过期及锁操作见[缓存](../digging-deeper/cache.md)。

将 `REDIS_CACHE_CONNECTION` 或 `REDIS_CACHE_LOCK_CONNECTION` 设置为集群名称，可将缓存值或单个锁放在集群上。跨槽批量读保持输入顺序，批量写逐项路由。`cache:clear` 清空全部主节点。集群也支持缓存标签。清除与修剪用法见[缓存标签](../digging-deeper/cache.md#cache-tags)。收到明确的槽重定向时，缓存批量读取会逐键查询。

仅清锁支持独立 Redis 逻辑库或独立 Redis Cluster。Redis 会清空整个锁后端。缓存连接与锁连接须指向不同的逻辑库或集群。涉及集群时，需要允许 `CLUSTER INFO`、`CLUSTER NODES`，直连的一侧还需允许 `INFO CLUSTER`，以便框架在清理前识别指向同一集群的别名。

## 连接重建与扩展

`RedisManager::purge(name)` 清除连接缓存，已有句柄仍可使用。`extend(client, creator)` 注册的工厂接收连接配置和键前缀，可解析其他具名连接。同一管理器内出现循环依赖时返回 `RedisError::InvalidConfiguration`。初始化期间替换配置，旧结果不会写入新缓存。未知客户端不会回退到默认驱动。
