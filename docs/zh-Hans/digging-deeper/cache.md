# 缓存

缓存工厂通过 `definition.name()` 读取存储名称，通过 `definition.config()` 借用类型化配置。例如，替换内置内存驱动时可匹配 `StoreConfig::Memory`。自定义驱动可用 `definition.settings::<Options>()?` 借用注册时传入的运行期参数。

具名仓储使用 `cache::store("redis")?.memo()`。句柄在读取时使用当前作用域，没有活动作用域时直接读取底层存储。克隆类型化锁会保留所有者令牌，副本可以续租或释放锁，但不能重复获取仍持有的锁。调试输出不包含令牌。

自定义缓存工厂返回应用错误时，用 `?` 传播错误会保留 HTTP 状态码和响应头，例如 `503` 和 `Retry-After: 30`。普通后端错误仍按内部错误处理。

`config::cache::Cache::default()` 默认使用内存，应用骨架未指定 `CACHE_STORE` 时使用数据库。用 `cache.add_store("reports", RedisStore::new().connection("reports"))` 注册 Redis 存储，锁连接默认为 `default`。

用 `registrar.cache().add_store("reports", StoreConfig::custom("archive").settings(options))` 注册进程内参数。工厂通过 `definition.settings::<Options>()?` 读取原始 Rust 对象。这类参数不能序列化。需要配置缓存时，改用 `json_settings(options)?` 和 `definition.json_settings::<Options>()?`。

向 `CacheManager::build` 传入 `config::cache::DatabaseStore::new().without_pruning().into()` 可关闭自动清理，默认间隔为一小时。PostgreSQL、MySQL 和 MariaDB 的缓存锁不随业务事务回滚；SQLite 的锁加入同一连接上的事务。

同一请求或任务中，类型化 `cache::memo()?` 会记住命中和未命中。通过同一存储实例的任意类型化仓储写入（包括 `cache::put`）会使对应键的记忆结果失效。清空存储会使该实例的所有记忆结果失效。

使用 `cache::manager()?.store("memory")?` 获取进程内类型化仓储。`MemoryStore` 的克隆共享值和锁，清空缓存值不会释放有效锁。默认存储不变。沿用旧值接口时，若 `name` 是 `String`，请使用 `manager.driver(Some(&name))` 或 `manager.store(Some(name.as_str()))`。

使用 `cache::manager()?.add_store("preview", cache::DiscardStore)` 在运行期注册或替换存储。已取得的仓储仍使用原后端。`store_names()` 按名称排序列出配置和注册的存储，不触发初始化。`default_store_name()?` 返回当前默认名称，`default_store()?` 返回对应的类型化仓储。

通过 `extend` 注册的字符串驱动收到的键和锁名已带存储的 `prefix`，未设置时使用 `cache.prefix`，无需重复添加。共用后端时应使用不同前缀。`flush` 和 `prune` 不接收前缀，清理范围由驱动决定。

`registrar.cache().extend` 接收返回 `cache::Store` 的异步工厂。该接口使用 JSON 字符串交换数据，用 `Duration` 表示有效期。动态分发可使用 `cache::ErasedStore`。已有的 `Value` 驱动或需要二进制值的驱动应导入 `contracts::cache::Store` 并改用 `extend_value` 注册。同步的 `CacheManager::extend` 接口不变。

设置 `CACHE_STORE=discard` 可丢弃写入。读取始终未命中，锁不提供互斥保证。自定义驱动可用 `cache::add_to_integer("visits", "41", 1)` 执行带溢出检查的整数加法。非整数字符串和溢出均返回错误。

通过 `registrar.cache().extend("custom", async |app, definition| { ... })` 注册存储工厂。用 `definition.name()` 读取存储名，用 `definition.settings::<Settings>()?` 读取运行期参数。首次异步操作启动初始化。即使该操作超时，后续读写或加锁仍会等待同一次初始化的结果。初始化错误返回后，下一次操作可重试。

首次访问就需要标签时，使用 `Cache::tags_async(&["orders"]).await?`。`cache:clear --tags` 也会等待驱动就绪。锁的重试间隔可在首次阻塞等待前设置。

应用在 `booted` 回调执行后检查缓存配置、默认存储、已配置的驱动和故障转移链。提供 `cache` 配置段时，其值必须为对象。配置段无效、默认存储未定义、驱动未注册、故障转移列表为空、目标未定义或出现循环引用时，启动返回 `StartupError::Cache`。自定义驱动名忽略 ASCII 大小写，存储名仍区分大小写。

## 类型化缓存值 {#typed-cache-values}

用 `cache::store("redis")?` 选择具名存储，用 `cache::memo()?` 在当前作用域内复用读取结果。缓存值无法解码时，`get` 和 `pull` 返回错误，`pull` 保留原值。`remember` 将解码失败视为未命中，只在回调成功后写入新值。

```rust
use openrust::{cache, time::ToSpan};

cache::put("reports:count", 42_u64, 5.minutes()).await?;
let count = cache::get::<u64>("reports:count").await?;
let counts = cache::many::<u64>(["reports:count", "reports:missing"]).await?;
let hits = cache::increment_or_add("reports:hits", 1, 5.minutes()).await?;
```

内存、数据库和 Redis 存储支持毫秒级有效期，适用于类型化的 `put`、`put_many`、`add`、`remember`、`touch`、`increment_or_add` 新建的计数器以及 `flexible` 的两个时限。

写入数据库缓存或尝试获取锁时，框架会检查是否需要后台清理。`DB_CACHE_PRUNE_EVERY` 以秒为单位，默认 `3600`。共享缓存表和锁表的进程通过租约协调清理。设为 `0` 可关闭自动清理，仍可手动运行 `cache:prune`。

使用 Artisan 的 `cache:prune database` 或调用 `cache::store("database")?.prune().await?` 清理过期缓存和锁。命令省略存储名时使用默认存储。内存和数据库存储即使没有过期记录也返回 `true`。Redis 自行处理过期，返回 `false`。

`cache::lock` 返回 `TypedLock`。锁被占用时，`get` 跳过回调并返回 `None`。`block(...).get(...)` 等待获取锁，在回调结束后释放。等待超时返回 `cache::LockTimeout`（HTTP 423）。直接调用 `block(...).await?` 后须自行释放。用持有者令牌调用 `restore_lock` 恢复锁后，可用 `refresh_for` 指定续租时长。

锁回调在根事务提交期间被取消时，框架会等提交和提交后回调结束再释放锁。等待不会自动续租，设置租期时要计入回调和提交耗时。

`lock.get_renewing(callback).await?` 每次使用新持有者，在轮询回调时每隔三分之一租期续租。竞争失败返回 `None`，续租失败丢弃回调 Future。它不能停止独立任务或撤销写入。驱动须支持按持有者续租，回调应避免阻塞。

保护业务写入时，注册 `openrust::cache::fence::FenceTable` 迁移。开启业务事务前调用 `openrust::cache::fence::Fence::acquire(&db, "orders:33", ttl).await?`，只在取得 `Some(fence)` 后继续。在同一连接的事务中先调用 `fence.guard(&mut tx).await?`，返回 `false` 或出错时回滚。校验会锁住代次行直到事务结束，请保持短事务。事务之间可用 `fence.refresh(ttl)` 续租，提交后调用 `fence.release().await?`。同一资源的代次递增，不可删除或回退记录。即使 Redis 切换，所有写入方仍须使用同一权威写库。外部服务须自行校验 `fence.generation()`。

```rust
let lock = cache::lock("reports:refresh", 30.seconds())?;
lock.block(2.seconds()).get(|| async {
    cache::forget("reports:total").await?;
    Ok(())
}).await?;
```

`cache::flexible` 在新鲜期内直接返回缓存。超过新鲜期但尚未过期时，先返回缓存并安排后台刷新。两个时限都从上次写入算起。缓存过期后，调用方等待回调计算结果。原有 `Cache::flexible` 门面仍在应用终止阶段刷新。

后台刷新会在回调前后检查底层存储中的值和版本。任一项缺失或发生变化时，刷新任务会放弃写回。`memory`、`array`、`database` 和单机 Redis 驱动将最后一次比较与写入作为原子操作执行。其他驱动（包括 Redis Cluster）在检查与写入之间仍可能发生并发改写。

自定义字符串存储可实现 `Store::replace_pair`。仅在不支持该操作时返回 `Ok(None)`。比较不匹配时返回 `Ok(Some(false))`，刷新任务会停止，不再尝试普通写入。

```rust
let total = cache::flexible("reports:total", 5.seconds(), 30.seconds(), || async {
    Ok(cache::get::<u64>("reports:count").await?.unwrap_or_default())
}).await?;
```

键不存在时，`increment` 和 `decrement` 返回 `None`。`increment_or_add` 只在创建时设置有效期。有效期为零且键不存在时，返回传入的增量，不创建键。

## 配置

在 `config/cache.rs` 通过 `CACHE_STORE` 选择默认存储。 `array` 使用应用内存，`file` 使用本机进程可共享的目录，`database` 使用共享的 PostgreSQL、MySQL 或 SQLite 数据库。

会话数据可以使用[会话缓存](../the-basics/session.md#session-cache)。`session` 仓库需要活跃的 HTTP 会话，不支持标签和缓存锁。

## 数据库缓存表 {#database-cache-tables}

对配置的数据库运行 `./artisan migrate`，应用自带的 `cache` 和 `cache_locks` 迁移。如果缺少该迁移，用 `make:cache-table` 或别名 `cache:table` 生成。执行生成的 Rust 迁移前需要重新构建应用。

```sh
./artisan make:cache-table
cargo build
./artisan migrate
```

`cache` 和 `cache_locks` 的 `expiration` 列使用 `BIGINT` 保存 Unix 毫秒，永久记录保留十年。升级前停止旧进程，等待在用租约结束，清理可弃置的旧秒级记录。自定义表的整数列须扩为 `BIGINT`。不要让仍使用秒的进程共用这些表。

## Memcached {#memcached}

设置 `CACHE_STORE=memcached` 启用 Memcached。默认地址为 `127.0.0.1:11211`，可用 `MEMCACHED_HOST` 和 `MEMCACHED_PORT` 修改。服务端启用 SASL PLAIN 时，同时设置 `MEMCACHED_USERNAME` 和 `MEMCACHED_PASSWORD`。 在 Unix 上，可将 `MEMCACHED_HOST` 设为套接字的绝对路径，并设置 `MEMCACHED_PORT=0`。

```dotenv
CACHE_STORE=memcached
MEMCACHED_HOST=127.0.0.1
MEMCACHED_PORT=11211
```

在 `config/cache.rs` 的 `cache.stores.memcached.servers` 配置多个节点。每个节点填写 `host`、`port` 和可选的正数 `weight`（默认 100）。共享缓存的应用进程应使用相同的节点及权重。`options` 支持 `connect_timeout_ms`、`timeout_ms`、`max_connections` 和 `max_item_bytes`。配置相同且使用同一 `MEMCACHED_PERSISTENT_ID` 的仓库在应用内复用连接池。

缓存值使用 OpenRust 编码。计数器不存在时返回 `CacheError::MissingCounter`，递减最低到零。支持按标签失效和校验所有者的锁。Memcached 内存紧张时可能淘汰条目，包括锁的所有者记录。`./artisan cache:clear memcached` 会清空所有已配置节点上的数据，覆盖所有缓存前缀。需要限制清理范围时可使用专用节点。

## DynamoDB {#dynamodb}

设置 `CACHE_STORE=dynamodb`，并创建以字符串字段 `key` 为分区键的 DynamoDB 表。默认表名是 `cache`。为数字字段 `expires_at` 启用 DynamoDB TTL，服务端即可回收过期行。缓存读取会检查过期时间，即使 DynamoDB 尚未删除该行。

用 `DYNAMODB_CACHE_TABLE` 指定表名，用 `AWS_DEFAULT_REGION` 指定区域。可以设置 `AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY` 和可选的 `AWS_SESSION_TOKEN`，也可以使用 AWS SDK 凭据链。DynamoDB Local 等自定义端点使用 `DYNAMODB_ENDPOINT`。

`config/cache.rs` 中的 `attributes` 支持自定义 `key`、`value` 和 `expiration` 字段名。分区键和 TTL 配置需要与表一致。缓存存储使用 JSON、字节和 DynamoDB 原生数字存储缓存值。`forever` 和省略 TTL 的原子 `add` 将过期时间设为五年后。

该驱动支持校验所有者的锁。省略锁租期或设为零时使用 24 小时。缓存标签和整表清空不可用。可通过 `./artisan cache:forget <key> dynamodb` 删除单个条目。

## 磁盘缓存 {#storage-cache}

通过 `CACHE_STORE=storage` 将缓存记录写入已配置的文件系统磁盘。`CACHE_STORAGE_DISK` 指定磁盘，省略时使用应用默认磁盘。`CACHE_STORAGE_PATH` 是相对于该磁盘的缓存目录。

```dotenv
CACHE_STORE=storage
CACHE_STORAGE_DISK=local
CACHE_STORAGE_PATH=framework/cache/items
```

本地磁盘与 S3 共享同一缓存接口。过期或无法读取的记录视为未命中，后续写入可覆盖过期文件，清理也可删除它们。读改写操作没有跨进程原子性。该驱动不提供锁和标签。

`./artisan cache:clear storage` 会清理该缓存目录中所有前缀的文件。缓存路径为空时会清理所选磁盘中的文件。磁盘还保存普通文件时，请指定专用缓存目录。

## 空缓存存储 {#null-store}

设置 `CACHE_STORE=null` 可选择 `null` 存储，单次操作可用 `Cache::store(Some("null"))` 指定。应用没有配置默认存储时，缓存管理器也会使用 `null`。读取总是未命中，写入与修改 TTL 返回 `false`，计数返回 `CacheError::MissingCounter`。删除、清理条目和清锁仍返回成功。两个同名锁句柄都能获取锁，`null` 存储没有互斥能力。

```sh
./artisan cache:forget reports/latest null
./artisan cache:clear null --tags=reports
./artisan cache:clear null --locks
```

## 缓存用法

用 `Cache::store(Some("file"))` 选择具名存储，也可以直接调用门面使用默认存储。缓存值支持 JSON 和字节。正数 `Ttl::Seconds` 设置有效期，`None` 表示永久保存。传给 `put` 的 TTL 为零或负数时会删除该项。`add` 原子插入缺失项，`touch` 延长或调整有效期，`pull` 原子读取并移除。

门面的 `put`、`put_many`、`add`、`touch`、`remember` 和 `flexible` 支持 `10.minutes()` 等原生时间区间。正的不足一秒的时长向上取整至缓存存储的秒级精度。具名仓储通过 `Some(Ttl::from(10.minutes()))` 接收相同的时长。

数组、文件和数据库存储使用应用测试时钟计算缓存值的过期时间和锁租期。应用测试可用 `app.travel(...)` 推进时钟，无需等待真实时间。Redis 和 Memcached 由各自的服务器时钟控制过期，阻塞等待锁使用实际经过的时间。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache, time::ToSpan};

pub async fn cache_report() -> CacheResult<bool> {
    Cache::put("reports:latest", &Value::from("ready"), 10.minutes()).await
}
```

`cache:forget` 移除一个缓存项。`cache:clear` 清空所选数据存储，包括共用同一数据库表的所有前缀。锁使用独立命名空间。文件及数据库缓存使用 OpenRust 编码。

```sh
./artisan cache:forget reports/latest file
./artisan cache:clear file
```

### 读取缓存条目 {#retrieving-items-from-the-cache}

`get_or(key, default)` 接受默认值，`get_or_else(key, resolve)` 接受异步回退闭包。键缺失或缓存值为 JSON `null` 时使用默认值，命中时跳过回退。后端错误继续返回给调用方，回退计算的结果只返回给调用方。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_title() -> CacheResult<Value> {
    Cache::get_or_else("reports:title", || async { Ok(Value::from("Untitled")) }).await
}
```

### 类型化读取 {#typed-cache-reads}

用 `string`、`integer`、`float`、`boolean` 和 `array` 直接读取，不必传默认值参数。需要默认值时用 `_or`，例如 `integer_or("reports:limit", 10)`；异步惰性默认值用 `_or_else`。缺失键和缓存中的 JSON `null` 使用默认值，命中时不执行默认回调。缓存值类型不符时仍返回 `CacheError::InvalidType`，不会由默认值掩盖。数字读取保留缓存自身的有效数字字符串转换，`array` 接受 JSON 数组和对象。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn report_limit() -> CacheResult<i64> {
    Cache::integer_or("reports:limit", 10).await
}
```

Redis 保留新写入的数字字符串及其原始写法。已有整数条目可继续按整数读取。增减数字字符串时会使用 Redis 脚本把条目转成整数，并保留到期时间。

### 批量操作 {#cache-batch-operations}

`get_multiple(keys)` 按输入顺序返回可选值映射；`get_multiple_or(keys, default)` 用统一默认值填补缺失和 null。`many_or` 接收逐键默认值，`many_or_else` 按键惰性计算。每批只读取一次后端。`set` 和 `set_multiple` 写入，`delete` 和 `delete_multiple` 移除，`clear` 清空所选仓储。批量删除遇到缺失键会继续，并在任一键缺失时返回 `false`。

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

### 读取并回填 {#retrieve-store}

`remember` 返回缓存值，未命中时执行计算并写入缓存。`remember_with_warmth` 返回 `(value, warm)`，命中非空值时 `warm` 为 `true`。`remember_with_warmth_for` 在未命中时根据计算结果设置 TTL。`remember_forever` 和别名 `sear` 将计算结果写入缓存且不设到期时间。

```rust
use openrust::{cache::{CacheResult, Ttl, Value}, support::facades::Cache};

pub async fn load_report() -> CacheResult<(Value, bool)> {
    Cache::remember_with_warmth("reports:latest", Some(Ttl::Seconds(60)), async {
        Ok(Value::from("ready"))
    }).await
}
```

### 过期后后台刷新 {#swr}

`flexible(key, [fresh, expires], resolve)` 接收从同一次写入开始计时的两个秒数。在 `fresh` 之前直接读取缓存。在 `fresh` 和 `expires` 之间先返回旧值，再于成功的响应、命令或任务结束后刷新。缓存未命中或已到期时，先计算再返回。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn refresh_report() -> CacheResult<Value> {
    Cache::flexible("reports:summary", [5, 10], || async {
        Ok(Value::from("ready"))
    }).await
}
```

后台刷新使用缓存原子锁。如果其他调用者已经刷新同一代缓存，等待执行的刷新会跳过计算。刷新失败时，旧值可以继续使用到原定到期时间。`flexible_with` 接受两个 `Ttl` 和 `FlexibleOptions`，可设置锁租期、所有者令牌或失败后仍刷新的 `always_defer`。在应用生命周期之外直接调用仓库时，可读取旧值直到到期。后台计算需要捕获自有值，以便在请求处理函数返回后执行。

### 取回并删除 {#retrieve-delete}

`pull_or(key, default)` 和 `pull_or_else(key, resolve)` 支持默认值。两者先执行仓库的原子 `pull`，条目缺失或值为 `null` 时再使用默认值。两个调用同时取回同一非空条目时，只有一个能获得该值。

## 缓存记忆化 {#cache-memoization}

用 `Cache::memo(None)` 选择默认仓储，或用 `Cache::memo(Some("redis"))` 选择命名仓储。首次查询访问后端，同一 HTTP 请求或队列任务内的重复查询复用命中及未命中结果。通过记忆化仓储修改条目会先清除对应的内存结果，再写入后端。普通仓储的写入在内存结果失效后或下一个请求、任务中可见。 在框架管理的生命周期之外，每次调用都会创建独立的记忆化仓储。从已结束的生命周期保留的仓储会直接读取后端。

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

在支持标签的存储上，可用 `Cache::memo(Some("redis"))?.tags(&["reports", "daily"])?`。同一生命周期内，完全相同的有序标签列表共享命中和未命中，改变顺序或重复项会选择其他标签组。通过记忆化标签仓储写入会使对应键失效。调用标签仓储的 `flush()` 会清空后端所选标签，并使该存储的全部标签组快照失效。调用 `clear()` 会清空整个存储，包括普通缓存值。调用 `flush_memoized()` 只清除所选标签组的记忆化结果。

在 Redis 上，`flush_stale().await?` 会转发给所选标签，清理过期索引引用，并保留有效值及记忆化结果。通过独立的普通 Redis 仓储清空标签后，本生命周期仍可读取已记忆化的旧结果，直到记忆化视图将它们失效。

## cache 助手 {#the-cache-helper}

`cache!()` 或 `openrust::support::cache()` 获取当前应用的缓存管理器。调用 `.store(None)?` 取得默认仓库。`cache!(key).await?` 返回 `Option<Value>`，`cache!(key, default).await?` 支持默认值。

写入形式接受至少一组键值和 `Option<Ttl>`。该函数只写入第一项。需要写入全部条目时使用 `Cache::put_many`。

```rust
use openrust::{cache, cache::{CacheResult, Ttl, Value}};

pub async fn report() -> CacheResult<Value> {
    cache!({ "reports:latest" => Value::from("ready") }, Some(Ttl::Seconds(60))).await?;
    cache!("reports:latest", Value::from("pending")).await
}
```

## 仓库设置 {#cache-repository-settings}

`get_name`、`get_store` 和 `get_event_dispatcher` 分别读取已配置的仓库名称、底层存储和事件分发器。具名仓库关闭缓存事件后仍可读取名称。创建标签仓库时，它会继承来源仓库的名称、事件分发器和默认时长。

`put_with_default` 使用 `get_default_cache_time`，初始为 3600 秒，`None` 表示永久。显式 `put(key, value, None)` 也永久保存。`Cache::set_default_cache_time`、`set_store` 和 `set_event_dispatcher` 修改实际共享的默认仓储，已取得的句柄也能观察到变化；具名仓储上的同名方法修改该仓储。克隆复制设置并共享后端。`get_store` 返回持有所有权的 `Arc`，替换后端后，先前取得的后端仍有效。实现 `Store` 时，`get_prefix` 返回 `Cow<str>`，便于适配器安全跟随后端变化。

```rust
use openrust::{cache::{CacheResult, Value}, support::facades::Cache};

pub async fn cache_report() -> CacheResult<bool> {
    let repository = Cache::store(Some("redis"))?;
    repository.set_default_cache_time(Some(60));
    let reports = repository.tags(&["reports"])?;
    reports.put_with_default("latest", &Value::from("ready")).await
}
```

## 管理器与扩展 {#cache-manager-extensions}

`get_default_driver` 和 `set_default_driver` 读取或修改当前应用的默认选择。`store(Some("name"))` 复用已解析仓储，`resolve("name")` 创建新实例。`build(config)` 按需构建存储，`repository(store, config)` 包装自定义后端。`forget_driver(None)` 忘记当前默认实例，`forget_drivers(&["first", "second"])` 接收列表，`purge` 移除所选实例；已有句柄仍有效。

`extend` 注册自定义驱动创建器。宏绑定实际选中的仓储，同一应用管理器下的具名、标签和记忆化仓储共享宏注册表，应用之间隔离。`mixin` 接收具名 `CacheMacro` 回调和替换开关；`has_macro`、`flush_macros` 和 `macro_call` 分别检查、清空和调用。未知宏返回 `CacheError::UnknownMacro`。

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

新仓储在创建时取得事件分派器。修改应用的分派器绑定后，用 `refresh_event_dispatcher` 更新已解析仓储；`set_event_dispatcher` 显式修改默认仓储。`set_application` 只改变后续解析使用的应用，不丢弃已有仓储和创建器；正在解析的操作保留原应用。嵌入多个应用时应明确控制这一生命周期操作。

`lock_with_owner` 接收显式所有者令牌，`restore_lock` 用该令牌恢复所有权。记忆化包装器使用独立的 3600 秒默认时长，不带仓储名和外层分派器；实际后端访问与事件仍由被包装仓储处理。

## 缓存标签 {#cache-tags}

使用 `Cache::tags` 操作默认存储，或通过 `Cache::store(Some("array"))?.tags(...)` 指定存储。`array`、`redis`、`failover` 和 `null` 接受标签。当前直接选择其他存储会返回标签不受支持的错误。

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

读取时传入完全相同的标签顺序，包括重复项。调用 `Cache::tags(&["daily"])?.flush().await?` 可使所有带 `daily` 标签的条目失效。普通键和只含无关标签的条目会保留。标签通过切换代际失效。`array` 和 `failover` 的旧条目无法再按标签读到，按原 TTL 到期。直接选择 Redis 存储时还会分批删除旧代际的实际键。Redis 在同一脚本内写入条目和更新索引，清理旧代际期间仍可写入新代际。

调用 `Cache::tags(&["daily"])?.flush_stale().await?` 可清理指定 Redis 标签的过期引用。它保留有效缓存值和其他标签索引。传入空列表时不访问 Redis。

运行 `./artisan cache:prune-stale-tags redis` 可清理整个存储。两种方式都用 Redis 服务器时间和有序集合记录的到期时间判断引用是否过期，也会移除值键已不存在的引用。清理只修改索引，缓存值以及仍存在的永久条目引用均会保留。可显式指定存储名，也可省略以使用默认存储。

指定 `array` 等内置非 Redis 存储时，命令直接成功退出。例如，即使默认缓存存储是 Redis，运行 `./artisan cache:prune-stale-tags array` 也会保留 Redis 标签索引。

在 Redis Cluster 中，存储级清理还会在负责该存储标签槽的主节点查找标签索引。如果 Redis 淘汰了索引登记集合，清理可重新发现仍存在的索引，移除过期引用并保留有效值。如果待回收代际的索引和登记都已丢失，清理也会移除对应的待回收记录。清理还会移除格式无效的待回收代际标识。命令在同一槽内每批最多检查 128 个待回收代际。仍有有效索引引用的代际会保留，以便后续按标签清空时继续处理。

在 Redis Cluster 中，`flush_stale()` 会查找所选标签各代际仍存在的索引，也会移除这些标签中已无索引引用或格式无效的待回收记录，包括索引已被淘汰的代际。所选标签的索引丢失后，即使没有待回收记录，也会移除残留的索引登记。能确定归属所选标签的异常登记也会移除，其指向的 Redis 键会保留。无法识别标签归属的异常登记可通过存储级命令清理。仍有有效引用的待回收代际会保留，供后续按标签清空时继续处理。

即使标签索引的登记已丢失，索引键类型异常也会使清理失败。清理范围内的待回收集合类型异常时，清理也会失败。命令以状态码 1 退出，恢复正确的键类型后可重新清理。

Redis Cluster 槽迁移期间，清理批次涉及缺失的键，或同一批次的键分布在不同节点时，Redis 可能返回 `TRYAGAIN`。此时 `flush_stale()` 返回错误，`cache:prune-stale-tags` 以状态码 1 退出。槽迁移完成后可重试同一清理。已完成的批次保留结果，重试会跳过已移除的引用。

如果 Redis Cluster 中的标签清空中断，可再次执行 `./artisan cache:clear redis --tags=artists`，继续删除旧代际的值。重试时会分批清理已退役的代际，并移除格式无效的代际标识。如果 Redis 键类型异常，命令以状态码 1 退出。恢复正确的键类型后即可重试。

在 Redis Cluster 上，框架根据连接前缀和存储前缀为标签命名空间选择一个哈希槽，使值与标签索引能够通过 Lua 原子更新。当 `forget` 或 `pull` 移除某个标签索引的最后一个成员时，同一次原子更新也会移除该索引的登记。按标签清空和过期清理都分批扫描标签索引。遇到格式错误或指向当前存储标签命名空间之外的引用时，只移除索引引用，保留其指向的键。过期清理也会移除无效的索引登记。如果标签清空中断并留下待回收的旧代际，过期清理会在该代际的索引清空时移除对应记录。普通缓存键继续按集群规则分片。单槽成为瓶颈时，可以用不同存储或前缀分散标签缓存负载。

## 原子锁

用 `Cache::lock` 创建锁句柄。`get` 尝试一次，`block` 在限定时间内等待。持有者可释放或刷新有效锁。跨进程释放时，用持有者令牌调用 `Cache::restore_lock`。使用有限租期可在进程提前结束后恢复。

### 跨进程文件锁 {#managing-locks-across-processes}

同一主机上，文件缓存通过本地文件系统上的同一缓存目录协调多个进程。在 Windows 上，可把获取进程的令牌传给释放进程的 `Cache::restore_lock`。两个应用应使用相同的锁目录和缓存前缀。

### 锁状态与重试间隔 {#lock-status}

`is_locked().await?` 查询后端是否持有锁。`is_owned_by(token).await?` 比对指定令牌，`is_owned_by_current_process().await?` 比对当前句柄的令牌。`is_owned_by(None).await?` 检查是否没有所有者。状态查询不会获取锁或续期。`null` 存储始终报告未锁定，所有者查询使用当前句柄的令牌。

`between_blocked_attempts_sleep_for(milliseconds)` 设置返回句柄的 `block` 和 `block_with` 重试间隔，默认 250 毫秒。间隔为 0 时，每次重试前让出 Tokio 执行权。

锁租期、重试间隔与等待时长支持原生时间区间。`block_for` 等待获取锁，持锁执行回调的 `block_with` 接收相同的时间参数。恢复的句柄可以通过 `refresh_for(10.seconds())` 续期仍有效的锁。直接传入的租期必须为正数。既有可选 `Duration` 接口仍支持驱动默认租期。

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

### 持锁执行回调 {#lock-callbacks}

用 `get_with` 尝试一次，或用 `block_with` 等待。两者接管锁句柄，在回调返回时释放锁，包括回调出错的情况。锁被占用时，`get_with` 返回 `None`。等待超时则由 `block_with` 返回 `CacheError::LockTimeout`。获取失败时均不会调用回调。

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

Future 被取消或回调 panic 时，Tokio 会调度清理。运行时退出导致清理无法执行时，有限租期允许锁到期。

### 并发限制 {#concurrency-limiting}

`Cache::without_overlapping(key, callback).await?` 对同一键一次只执行一个回调，最多等待 10 秒。`without_overlapping_with(key, callback, lock_for, wait_for, owner)` 以秒指定租期和等待时间，并接受可选的所有者令牌。租期为零时使用驱动默认值。无法获得锁时返回 `CacheError::LockTimeout`。

使用 `Cache::funnel` 允许多个回调并行执行。各应用实例须使用同一个共享锁存储、缓存前缀、限制器名称和并发上限。租期应覆盖回调的执行时间，到期后其他调用者可以取得该名额。`null` 仓库允许所有调用通过。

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

用 `limit` 设置并发名额。租期默认 60 秒，等待默认 3 秒，`sleep(milliseconds)` 默认 250 毫秒。`block(0)` 只扫描一次名额。`then(callback)` 返回 `CacheError::LimiterTimeout`，`then_with(callback, fallback)` 可在回调中处理该错误。可用 `Cache::store(Some("redis"))?.funnel(name)?` 选取具名仓库。缺少原子锁能力的仓库返回 `CacheError::LocksUnsupported`。

### 清除缓存锁 {#clearing-cache-locks}

使用 `Cache::flush_locks().await?` 清除默认存储的锁，或用 `Cache::store(Some("database"))?.flush_locks().await?` 指定存储。Artisan 同样可以指定存储名。

```sh
./artisan cache:clear database --locks
./artisan cache:clear redis --tags=reports,daily
```

清锁命令会清除所选锁存储中的所有锁，包括同一后端中其他前缀的锁。数组和文件存储分别保存锁与普通条目。数据库需要独立锁表。Redis 会清空整个专用锁库。同一 Redis 实例应使用不同的逻辑库编号。不同入口配置相同库编号时，缓存存储会先核对 Redis 实例标识，连接需要允许 `INFO SERVER`。

仅清锁支持独立 Redis 逻辑库或独立 Redis Cluster。Redis 会清空整个锁后端。缓存连接与锁连接须指向不同的逻辑库或集群。涉及集群时，需要允许 `CLUSTER INFO`、`CLUSTER NODES`，直连的一侧还需允许 `INFO CLUSTER`，以便框架在清理前识别指向同一集群的别名。 [Redis 集群配置](../database/redis.md)

`--tags` 清理匹配的标签条目。非空 `--tags` 与 `--locks` 同时使用会失败。

## Redis 存储

设置 `CACHE_STORE=redis` 使用 [Redis 连接](../database/redis.md)存储缓存。原子取出使用 Redis `GETDEL`，该操作要求 Redis 6.2 或更高版本。

`cache:clear redis` 清空该缓存存储所用的整个逻辑库，包括该库内其他前缀的键。使用独立逻辑库的锁连接仍保留其锁。

## 缓存故障切换 {#cache-failover}

字符串存储返回无效 JSON 时不会触发故障切换。类型化仓储的 `has` 仍返回键存在，`get`、`many` 和 `pull` 返回解码错误并保留原值。`remember` 可在回调成功后替换原值。

故障切换仓储保留创建时已解析的成员实例。用 `add_store` 替换成员后，原仓储的读写和锁仍使用旧实例。要启用新成员，调用 `manager.forget_driver(Some("failover"))?` 后重新解析故障切换链。切换前应先完成在旧后端持锁的任务。

设置 `CACHE_STORE=failover` 可将 `failover` 设为默认缓存存储。`config/cache.rs` 中该驱动的 `stores` 列表决定尝试顺序。应用默认先尝试 `database`，再尝试 `array`。需要优先使用 Redis 时，可配置为 `["redis", "database", "array"]`。

存储发生故障后会跳过 10 秒，冷却结束后由首个请求重试。最后一个存储不受冷却限制。缓存未命中、返回 `false` 或值类型错误不会触发切换。所有存储均失败时返回最后一个错误。主存储恢复后，备用存储中的写入可能不可见。

在应用事件分发器中监听 `openrust::cache::events::CacheFailedOver`，可获知新出现的存储故障。事件包含 `store_name` 和 `exception` 错误消息。同一存储连续报错只产生一次事件，经过一次该存储未报错的操作后，再次报错才会重新触发。锁的创建、恢复、续期、释放和清理只使用第一个存储，即使它正在冷却也不会切换。

```rust
use openrust::{
    cache::{CacheManager, CacheResult, Value},
    contracts::cache::Repository as _,
};

pub async fn cache_status(manager: &CacheManager) -> CacheResult<Option<Value>> {
    manager.store(Some("failover"))?.get("status").await
}
```

## 添加自定义缓存驱动 {#adding-custom-cache-drivers}

为后端实现 `openrust::contracts::cache::Store`，在服务提供者的 `boot` 阶段注册驱动，并确保注册早于首次解析存储。下面用独立内存存储演示注册方式。

```rust
use std::sync::Arc;

use openrust::{cache::ArrayStore, support::facades::Cache};

Cache::extend("project", |manager, config| {
    manager.repository(Arc::new(ArrayStore::new()), config)
})?;
```

在 `config/cache.rs` 中将具名存储的 `driver` 设为 `project`。工厂收到缓存管理器和完整存储配置。用 `manager.get_container()` 获取应用服务，用 `manager.repository(..., config)` 保留存储名和事件设置。存储解析是同步的，回调负责构造后端，异步 I/O 放在具体缓存操作中。

具名仓库在首次访问时创建，后续继续复用。替换工厂后，可调用 `Cache::forget_driver(Some("reports"))?` 或 `Cache::purge(Some("reports"))?`，下一次解析就使用新工厂。`Cache::build(config)?` 按给定配置即时创建独立仓库。

## 缓存事件 {#cache-events}

通过应用事件分发器监听 `CacheHit::NAME`、`KeyWritten::NAME` 和 `CacheLocksFlushed::NAME` 等事件。`openrust::cache::events` 中的事件携带所选存储名。读写事件提供调用方传入的键和适用的有序标签。批量读取先派发 `RetrievingManyKeys`，再逐个派发命中或未命中事件。

在 `config/cache.rs` 的具体存储配置中设置 `events: false` 可关闭该仓库的事件。故障切换仓库默认关闭，底层每个存储仍按自身配置派发。记忆化仓库在访问底层时派发事件，命中记忆化快照的重复读取没有额外事件。

同步监听器失败时，操作返回错误。写入前的监听器失败会阻止写入，写入后的监听器失败会保留已写入的值。原子 `pull` 的读取和删除前置事件都在存储操作前发出。

测试缓存命中时，先写入 `reports/latest`，再通过已启动的 `TestApp` 读取并断言：

```rust
use openrust::{cache::events::CacheHit, contracts::cache::Repository as _};

let events = app.fake_events(&[CacheHit::NAME]).await?;
let _ = cache.get("reports/latest").await?;
events.assert_dispatched(CacheHit::NAME);
```


## 查询与恢复锁

`Lock` 契约提供 `current_owner()` 查询后端 owner，不获取锁；`force_release()` 强制释放锁，不校验当前句柄的 owner。`LockProvider::restore_lock(name, owner)` 使用保存的 owner 标识重建句柄。trait 对象也可直接调用这些方法；恢复句柄不会获取锁或续租。
