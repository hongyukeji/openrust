# Redis

## 配置

在 `config/database.rs` 的 `database.redis` 下定义连接。应用提供 `default` 和 `cache` 连接。通过 `REDIS_HOST`、`REDIS_PORT`、`REDIS_USERNAME` 和 `REDIS_PASSWORD` 配置地址及凭据。两个连接默认共用 `REDIS_DB` 指定的逻辑库，未设置时使用库 0。可用 `REDIS_CACHE_DB` 为缓存数据指定独立的逻辑库。执行 `cache:clear redis` 会清空缓存逻辑库的所有键，包括同库的其他用途键。

可通过 `REDIS_URL` 配置端点。URL 内的库号优先于配置库号。要让两个连接使用同一 Redis 实例的不同逻辑库，请使用省略库号的 URL。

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

Redis 返回 `MOVED` 或 `ASK` 时，OpenRust 会为内置单键操作跟随重定向，包括缓存锁。重定向次数由首个种子节点的 `max_retries` 限制，设为零时直接返回重定向错误。连接中断时 Redis 可能已经执行命令，框架会返回错误并让后续请求重连。主节点切换后，后续请求可以发现新的主节点。其他带键的原始命令收到重定向时，框架用 Redis 的 `COMMAND GETKEYS` 核对全部键，确认都属于目标槽后才跟随。此机制需要授权 `COMMAND GETKEYS`。核对失败时返回原始重定向错误。跨槽命令的部分分片可能已执行，应用应按部分成功处理。队列 Worker 的专用阻塞连接使用直连。迁槽期间，同槽命令涉及的键分处两个节点时，Redis 可能返回 `TRYAGAIN`，标签缓存的原子操作也适用。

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

使用 `Redis::set_ex` 或 `Redis::expire` 传入原生时间区间，设置服务端有效期。正的亚秒时长向上取整。`ttl` 返回剩余秒数，永久键返回 `-1`，不存在的键返回 `-2`。

```rust
use openrust::{redis, time::ToSpan};

redis::set_ex("reports/latest", b"ready", 5.minutes()).await?;
redis::expire("reports/latest", 30.seconds()).await?;
let remaining = redis::ttl("reports/latest").await?;
```

使用 `command` 执行原始 Redis 命令。需要给原始命令的键加前缀时，用 `connection.key("name")` 构造参数。Pub/Sub 使用独立连接。通过 Redis 连接契约调用 `subscribe` 或 `psubscribe`，再用 `next` 读取消息。

命令连接中断后，连接管理器会为后续请求重连。结果未确认的命令可能返回错误，应用应只重试可安全重复的操作。连接重试次数与延时上下限通过 `REDIS_MAX_RETRIES`、`REDIS_BACKOFF_BASE` 和 `REDIS_BACKOFF_CAP` 配置。

## Redis 缓存

设置 `CACHE_STORE=redis` 可选择 Redis 作为默认缓存。`REDIS_CACHE_CONNECTION` 指定数据连接，`REDIS_CACHE_LOCK_CONNECTION` 指定锁连接，默认分别为 `cache` 和 `default`。过期及锁操作见[缓存](../digging-deeper/cache.md)。

将 `REDIS_CACHE_CONNECTION` 或 `REDIS_CACHE_LOCK_CONNECTION` 设置为集群名称，可将缓存值或单个锁放在集群上。跨槽批量读保持输入顺序，批量写逐项路由。`cache:clear` 清空全部主节点。集群也支持缓存标签。清除与修剪用法见[缓存标签](../digging-deeper/cache.md#cache-tags)。收到明确的槽重定向时，缓存批量读取会逐键查询。

仅清锁支持独立 Redis 逻辑库或独立 Redis Cluster。Redis 会清空整个锁后端。缓存连接与锁连接须指向不同的逻辑库或集群。涉及集群时，需要允许 `CLUSTER INFO`、`CLUSTER NODES`，直连的一侧还需允许 `INFO CLUSTER`，以便框架在清理前识别指向同一集群的别名。

## 连接重建与扩展

`RedisManager::purge(name)` 移除具名连接缓存；下次解析会创建新连接，已持有的 `Arc<Connection>` 仍可使用。`extend(client, creator)` 注册实际连接工厂，接收 Manager、连接名和配置；返回现有 Connection 类型，支持原有连接事件。未知 client 不会自动冒充默认驱动。
