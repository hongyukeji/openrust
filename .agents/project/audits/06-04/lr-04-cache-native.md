# LR-04 类型化缓存

## 默认存储的启动校验 {#default-cache-startup-check}

2026-12-27 从 `424caf07d` 接续。固定 Laravel Rust 在 `booted` 后检查默认缓存存储是否已定义。OpenRust 旧版在回调前检查具名驱动，又未核对默认存储。隔离版通过 HTTP 入口复现 `booted` 注册的驱动被提前拒绝，通过应用启动入口复现回调设为 `missing` 后仍启动成功。校验移至回调完成后，复用配置、运行期注册及内置具名存储验证默认项与故障转移目标。启动校验不打开缓存后端连接。[固定启动流程](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/boot.rs) · [固定缓存校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/cache/src/cache.rs#L109-L122)

Windows x64、Rust 1.99.0 经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust -p openrust-framework --features webhook-client,webhook-server,redis,s3 --test cache_extensions --test cache_facade --test cache_memo --test alignment_services`。四个目标报告 55 项通过，HTTP 两次请求通过晚注册的默认存储保存并读回值。原有显式独占 Redis 场景随驱动组合接续。日志为 `target/tmp/artisan-db-sqlsrv/cache-startup-{baseline,fixed}.log`。

隔离 MySQL 8.4.13 和 Redis 8 实测 `mysql_artisan_migrate_isolated_coordinates_two_real_processes` 与 `redis_memoized_cache_expires_between_http_requests_and_worker_jobs`，各通过一项。默认存储缺失在 Artisan 启动时返回缓存错误，Redis 锁连接缺失仍走命令隔离错误，两条失败路径均未执行迁移。命令竞争、失败后释放及数据库缓存路径继续实测。原迁移夹具把自动清理租约当作残留锁，现逐键核对，退出后只允许保留该租约。结果见 `target/tmp/artisan-db-sqlsrv/cache-startup-artisan-retest.log`。

框架和应用库、上述四个框架测试目标以及 `migrations` 目标严格 Clippy 通过。改动文件格式、三语正文和差异空白检查通过。

## 类型化 flexible 与双键刷新

对照 `7837d40d8` 的 `cache/repository.rs` 和 `tests/cache.rs`。macOS、Rust 1.100.0，经构建守卫运行 `cargo test --locked -p openrust --features redis --test cache typed_refresh_preserves`。通过 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 和 `tests/redis_cache_acceptance.py` 提供隔离实例，设置 `TEST_CACHE_MYSQL_URL`、`TEST_CACHE_POSTGRES_URL`、`TEST_FAILOVER_REDIS_URL` 和 `REQUIRE_TYPED_REFRESH=1`。单个集成用例依次覆盖 array、memory、自定义字符串驱动、SQLite、MySQL 8.4.13、PostgreSQL 18.7 和单机 Redis。三库使用进程独立表前缀，实际迁移和重置。

`3a05df89f`、`632452da6` 和 `b4cb2ebf0` 在后台回调中暂停，核对普通改写、删除、同值重建、回调失败、零 TTL 删除和刷新期间原值与版本自然过期。等待后台任务结束后分别通过源仓储与 memo 回读值和版本。`replace_pair` 是本仓可选扩展。array 和 memory 使用互斥锁，单机 Redis 使用 Lua，数据库使用事务。自定义驱动默认不支持该操作，回调结束后复查仍能发现已完成的改写，最后一次检查与写入之间仍有竞争窗口。未覆盖 Redis Cluster。

`75d5531d5` 在三库临时创建唯一索引，使双键更新的第二行失败。两个旧值都保留，移除索引后同一批写入成功。`b0c706526` 在 MySQL 和 PostgreSQL 上先锁定第二行，通过第三条连接的 `SKIP LOCKED` 确认更新已锁定首行。推进应用时钟 61 秒，只有首行过期，释放第二行后返回 `Some(false)`，恢复时钟后两行仍是原值。SQLite 不支持该行锁场景。

`3f7fe3ae2` 在同一集成用例的三库夹具中分别插入 1001 条过期值和 1001 条过期锁。独立进程执行 `cache:prune database` 后两表过期行数均归零，原有效值可读，有效锁仍能由持有者释放。

对照 7837d40d8 cache/repository.rs 的 read、has、remember 和 cache/failover.rs 的 attempt。字符串驱动读取成功但 JSON 无效时，适配器将原文保留为 Value::Bytes，由类型化仓储解码；不进入故障冷却，也不读取备用数据。未编译，待验单键、批量、pull 保留原值、remember 成功及失败、真实后端故障对照。

## 故障转移成员实例

对照 `7837d40d8` 的 `crates/cache/src/cache.rs` 和 `cache/failover.rs`。`1cd0f7f86` 在 macOS、Rust 1.100.0 默认功能运行 `cargo test --locked -p openrust-framework --test cache_extensions` 通过 8 项。运行期替换同名存储后原链仍读写原实例，直接访问和重建链使用新实例。两个实例可持有同名锁，持有者令牌不能跨实例释放锁。

启用 `redis`，组合 `tests/mysql_acceptance.py` 和 `tests/redis_cache_acceptance.py` 的隔离实例，设置 `TEST_MYSQL_URL`、`TEST_FAILOVER_REDIS_URL` 和 `REQUIRE_CACHE_FAILOVER=1`，运行 `cargo test --locked -p openrust --features redis --test cache failover` 通过 3 项。MySQL 8.4.13 建表后第 9 秒仍由 Redis 提供值，第 10 秒恢复主库。再次删表后重新通知。未配置的首成员拒绝加锁和恢复，清锁只作用于首成员，嵌套循环返回错误。

对照 `7837d40d8` 的 `cache/lock.rs`。`f83487eb8` 实测 `TypedLock` 克隆沿用持有者且不可重入。克隆将五秒租期延长到十秒，前移六秒后其他持有者仍无法加锁。克隆释放后新持有者取得锁，旧持有者续租和释放均失败。

## 具名仓储 memo

对照 `7837d40d8` 的 `crates/cache/src/cache/repository.rs` 与 `tests/cache_extensions.rs`。`TypedRepository::memo()` 从 `Result<Self>` 改为 `Self`，具名调用移除 `memo()` 后的问号。`cache::memo()?` 和 `Cache::memo(name)` 保持原签名。`f83487eb8` 使用同一句柄交错访问两个应用作用域，普通读得到另一作用域写入的新值，记忆读保留本作用域首次结果。同一作用域的普通写入和删除均使记忆值失效。新作用域及没有活动作用域时均能读取源仓储的新值。

macOS、Rust 1.100.0 默认功能，经构建守卫运行 `cargo test --locked -p openrust-framework --test cache_extensions` 共 6 项通过。`005d703ed` 向字符串驱动直接写入损坏的 JSON，单项读取、批量读取及 `pull` 均报错并保留原文。`remember` 在主存储重建为 42，成功取出后未命中，备用存储仍为 99。

## 连续限流与 HTTP Throttle {#continuous-throttle}

对照 `7837d40d8` 的 `crates/cache/src/rate_limit.rs` 和 `crates/http/src/http/middleware/throttle.rs`。冻结到 2024 年 2 月 1 日时，原实现对 550 年两次的额度放行第三次请求，下一次扣费时间和截止时间均饱和到 `u64::MAX`。`e90b8a383` 改用 `Duration` 计算。旧的纳秒整数仍可读写，超出范围时存储秒和纳秒。旧版进程无法读取这种超长截止时间。

macOS、Rust 1.100.0 默认功能，构建守卫运行 `cargo test --locked -p openrust-framework --test continuous_limits` 通过 5 项。数组缓存验证闰年二月、超长周期拒绝与等待时间、32 个并发请求恰好放行 8 个、小时额度拒绝后分钟额度归还、429 响应头及 30 秒后恢复。`b81afc694` 的 `native_user_provider` 通过 1 项，SQLite 验证访客 IP 分桶、会话与请求守卫共享同账号额度、不同账号及另一用户类型独立。

嵌套限流保留内层更低的剩余额度及 429 的 `Retry-After`。自定义 `cache::Store` 在第二个周期写入时返回错误，HTTP 返回 500，首个周期的额度仍可使用。连续 100 次比较交换失败后返回 `LimiterTimeout`，下一次调用可成功扣费。

2027-01-01 使用 Windows x64、Rust 1.99.0 补验默认数组缓存和隔离单机 Redis 8.12.0。默认 Cargo 的 `continuous_limits` 五项通过，再以原测试的 HTTP 入口分别接数组与开启 `redis` feature 的实际 Redis，两个后端各通过五项。32 并发请求恰好放行八个，超长周期、嵌套响应头、有效期恢复及多周期额度归还在真实后端验证。自定义故障 Store 另验第二周期写入报错和 100 次 CAS 重试上限后的恢复。临时 Redis 实例仅绑定回环地址，验收后已退出。原始记录为 `target/tmp/lr06-contracts/continuous-{array,redis}-final.log`，Redis 版本见同目录的 `continuous-redis-fixture-final.log`。用户身份限流沿用上文 SQLite 证据，生产集群随目标部署验收。

对照 `7837d40d8` 的 `tests/cache_extensions.rs`。同平台默认功能运行 `cargo test --locked -p openrust-framework --test cache_extensions failed_driver_builds` 通过 1 项。`/api/visits` 首次返回 503 和 30 秒重试提示，第二次普通错误返回 500，未泄露后端细节或沿用重试提示。随后两次返回 200，四次请求共构造三次。

对照 `7837d40d8` 的 `tests/cache_extensions.rs`。`b35982fc6` 分别使首次读取、写入或加锁等待超时，在工厂返回前同时挂起三个后续操作。放行后均复用同一实例，首个超时操作未写值或持锁。两个驱动互相依赖时返回 `StoreResolutionCycle`。销毁应用后仍持有仓储句柄，容器弱引用已失效。

对照 `7837d40d8` 的 `cache/src/cache/failover.rs` 和 `tests/cache_failover.rs`。`1cd0f7f86` 在应用时钟下验证连续两次工厂失败只派发一次事件，冷却期结束后挂起首个恢复请求，同时发起的另一请求仍从备用存储取值。主存储恢复后未命中不读备用。独立管理器返回最后一个成员的错误。

接口迁移：按 7837d40d8 core/src/config/driver_settings.rs、cache/src/cache/drivers.rs、tests/cache_extensions.rs，CustomStore::settings 与 StoreDefinition::settings 改为进程内原类型传递，原 JSON 构造与解码移至 json_settings。配置缓存拒绝序列化内存对象。待验独立工厂、错误类型与替换。

7837d40d8 core/src/config/cache.rs：接入 Cache 配置段、StoreConfig、RedisStore、FailoverStore 和 CustomStore，骨架直接序列化 memory、discard、failover。类型化默认 memory，骨架保留 database；类型化默认前缀 app_cache_。数据库配置与管理器共用解析。尚未编译或实测。

`5fa0c89dc` 对照 `7837d40d8` 的 `tests/cache_extensions.rs`，默认 `cargo test --locked -p openrust-framework --test cache_extensions` 通过 11 项。替换 memory 和 Redis 的工厂收到原配置，具名连接和前缀按环境覆盖。配置定义的故障链能读写注册表中的运行时驱动，原子计数器保留身份，错误类型遭拒。JSON 往返保留嵌套参数，工厂收到的自定义配置保留扩展字段并去掉内部存储名。含进程内参数的配置在序列化时遭拒。

通过 `tests/redis_cache_acceptance.py` 的两个独立 Redis 实例提供 `TEST_FAILOVER_REDIS_URL`、`TEST_LOCK_REDIS_URL`，设置 `REQUIRE_REDIS_LOCK_SERVERS=1` 和 `REQUIRE_CACHE_FAILOVER=1`，执行 `cargo test --locked -p openrust --features redis --test cache redis_lock_flush -- --test-threads=1` 通过 2 项。覆盖同库别名、不同服务器和不同数据库的清锁范围，以及普通值和标签值保留。

对照 `7837d40d8` 的 `core/src/config/cache.rs` 和 `tests/cache_database.rs`。`a2cbe9243` 使用第二个应用读取，三库事务期间只能看到原值，回滚后值和版本均恢复。MySQL 和 PostgreSQL 的锁在事务期间可见，回滚后仍须持有者释放。SQLite 的锁随业务事务回滚。`deb768489` 通过 `config::cache::DatabaseStore` 设置 250 毫秒清理周期，新应用共享租约，第 249 毫秒过期行仍在，第 250 毫秒已删除。关闭自动清理后手动清理成功，保留有效值。

`3c5759aac` 运行默认 `cache_extensions` 共 9 项通过。普通仓储批量写入、计数、清空、首次累加和添加均使同作用域 memo 命中或未命中失效，批量读取保留重复键顺序。并发作用域与后台刷新另见本页对应记录。

## 内存驱动、工厂与锁

macOS、Rust 1.100.0，`0b0b30757` 运行 `cargo test --locked -p openrust-framework --test cache_extensions` 通过 18 项。首次读、写、加锁等待工厂期间替换同名存储，名称合并去重，原等待者与新仓储分别保留各自写入。`83b8b9cf1` 在替换后首次调用旧句柄的 `memo()` 仍读到原值。冻结时钟验证计数保留首次期限，回拨后确认扫描已删除过期值和锁，克隆共享数据，清空保留有效锁。

`manager.store("")` 返回 `UnknownStore`，`manager.store(Some(""))` 与 `manager.store(None)` 返回同一默认仓储。泛型选择不自动将 `Some(&String)` 转为 `Option<&str>`，可用 `driver(Some(&name))` 或 `Some(name.as_str())`。`382d96eef` 运行 `--test maintenance_state --test typed_queue_job -- memory_maintenance typed_unique_jobs_release_after_inline_cancellation` 通过两项。具名内存维护状态在 Artisan 与 HTTP 间共享，文件和内存唯一任务都在取消后释放锁。

## 2026-12-18 Redis 连接与集群

使用 `tests/redis_cache_acceptance.py` 的 `redis()` 分别启动独立实例，设置 `CACHE_FACADE_DRIVER=redis` 和 `CACHE_FACADE_REDIS_URL`。`cargo test --locked -p openrust-framework --features redis --test cache_facade -- --ignored cache_span_subscriber_fixture` 和 `redis,opentelemetry` 各通过 1 项。六次逻辑调用各有一条日志，开启追踪时另核对六条 span。Lua 模拟首次拒写，第二次返回计数 2，成功记录不带错误。命令和管道的标准错误保留 `ERR`，自定义错误归为 `_OTHER`，字段均不含测试私有值。

`8063c946a`、`11ac07624`、`59bd3a389` 在构建守卫内运行 `python3 -B tests/redis_recovery_acceptance.py`，7 项通过。主从在同一容器内，确认复制链接已建立且初次同步完成。代理先连只读副本，`ROLE` 确认角色，`INCR` 被拒绝后新连接转到主节点，计数为 1，后续查询复用第二条连接。此处由代理选择目标，未执行自动选主。另一组代理等到收到完整响应再断开，`GET` 重试成功，单次递增、两条命令的管道和事务都向调用方报错，直连回读计数依次为 1、2、2。

macOS arm64，Rust 1.100.0。使用 `tests/redis_cache_acceptance.py` 的独立服务设置 `TEST_REDIS_RECOVERY_URL` 和 `ALIGNMENT_REDIS_URL`，运行 `--features redis --test alignment_services redis_ -- --include-ignored` 通过 4 项。覆盖嵌套连接、配置替换、保留名称、无效 URL 和集群节点、超时重连、空闲探活和清除后旧连接继续读写。`ee251be6b` 单独运行 `redis_connector_cycle_across_threads_releases_waiters_and_allows_retry` 通过，两线程相互等待均收到配置错误，替换依赖后重新解析成功。应用 `--features redis --test redis named_redis_connections` 设置 `TEST_REDIS_PORT` 通过，使用两个逻辑库验证连接管理、缓存和跨进程锁。

`3cfd1927e` 在守卫内运行 `sh tests/redis_cluster.sh`，Redis 8.12.2 同一容器内建立三主三从集群、独立三主集群及单机服务。七个目标各实际通过一项，覆盖 Horizon、跨分片命令与锁、独立锁库清理、标签、HTTP 与 Worker 限流以及槽迁移恢复。代理在服务端完成 `INCR` 后丢弃回执，客户端返回错误，服务端计数为 1。Worker 测试显式启用 `redis`，限流释放延迟两秒以跨过一秒窗口，并核对第二次领取成功。未覆盖跨物理主机部署。

对照 7837d40d8 crates/cache/src/cache.rs：CacheManager::add_store 注册或替换字符串存储，复用仓储解析缓存并保留旧句柄；store_names 合并配置与运行期名称。default_store 返回类型化仓储，default_store_name 因运行时配置可变返回 CacheResult<String> 而非上游 &str。待验并发替换、旧句柄、记忆缓存和跨应用隔离。

`48dab688d` 用 `ErasedStore` 回读共用后端的原始键和锁持有者，验证不同前缀下批量读写、比较交换及恢复锁隔离。`8fa850fb5` 从 `cache:clear --tags` 和 `memo().tags_async()` 首次访问 `extend_value` 工厂，验证清理保留其他标签。`40b91d487` 验证 `discard` 不保存数据或排斥同名锁、`add_to_integer` 拒绝非整数和溢出、锁初始化前设置的 1 毫秒间隔生效。

续接 7837d40d8 crates/cache/src/cache/store.rs：字符串 Store 与 ErasedStore 已接入惰性工厂，批量、计数、CAS、触碰、清理和锁经同一实例转发。字符串适配器拒绝原始二进制值，旧值接口保留。待独立扩展验收，未编译。

接口迁移影响：cache::Store 从旧契约重导出调整为上游字符串契约，原 Value 接口继续使用 contracts::cache::Store；Registrar::cache().extend 对应字符串 Store，旧工厂改用 extend_value。CacheManager::extend 和内置仓储不改签名。独立扩展、批量操作、锁与错误尚未验收。

对照 7837d40d8 crates/cache/src/cache/store.rs，新增 discard 驱动、DiscardStore 与 add_to_integer。保留 null 的删除结果，discard 删除返回 false。基于现有 Store 契约，原生字符串 Store 与 ErasedStore 仍待对齐。未编译、未验收。

存储契约变更：固定版 src/cache/database.rs 按连接时间精度向上取整。OpenRust 的 cache、cache_locks 保留现有 BIGINT 结构，expiration 从 Unix 秒改为 Unix 毫秒，与共享引擎统一；不混用新旧进程，不兼容旧缓存，定制表需使用 BIGINT。涉及读写、计数、清理、租约、Telescope 和 Console 隔离消费者，DynamoDB 的 TTL 仍为秒。

开发中，未编译和验收。对照固定框架 7837d40d8 的 crates/cache/src/cache.rs 和 cache/repository.rs，新增默认、具名及 memo 读取入口，泛型 get、many、pull、put、put_many、add、touch、has、forget、flush 和 remember。沿用原 Repository 和 Facade 的存储与事件，另以 TypedRepository 提供泛型方法，避免覆盖现有 Value 契约。

新增 increment、decrement、increment_or_add。Store::adjust_counter 默认返回 AtomicUpdateUnsupported，StoreCore 复用 change，Redis 通过 Lua 调用 INCRBY 并读取整数字符串，memo、failover 和 null 已接入。原 Facade 计数行为不变。Memcached、DynamoDB、Storage 等未覆盖驱动暂不支持新原子操作。

类型化 flexible 已接入 task::background，复用原 Facade 的 UUID 版本标记和锁，持锁后绕过 memo 复查版本。Facade 保留终止阶段延迟刷新。待验收并发、刷新失败、取消释放、关停、过期与错误类型重算；现有仓储 TTL 按秒取整，与上游亚秒精度仍有差异。

对照 cache/lock.rs，新增 lock、restore_lock、owner_token、TypedLock、Block 和 LockTimeout（423）。原 cache::Lock 已是 ArrayLock、DatabaseLock 等的公开底层类型，暂不替换。新路径通过 acquire_exclusive 禁止数据库同持有者重入，原 get 保持既有行为。待验收竞争、超时、跨进程恢复、续租、取消、异常释放及旧接口回归。

`fc0980cda`、`a7b1fb9fd` 在本页 `typed_refresh_preserves` 三库夹具中验证嵌套锁。取消请求后，第二个应用在提交后回调结束前无法取得任一锁。回调成功或报错后，两把锁均可取得。推进应用时钟至旧租期结束，接管后等待旧请求正常结束，新持有者仍可释放锁。

对照固定版 src/cache/commands.rs、database.rs 及 crates/cache/src/cache/memory.rs，新增 cache:prune [store]、Repository 和 TypedRepository 的 prune。array 和 database 按同一时点清理值和锁，memo、failover 转发，其余驱动默认返回 false。待验收空表、过期边界、在用锁、独立锁连接、未知存储及不支持主动清理的驱动。

数据库缓存接入 prune_every、without_pruning 和 DB_CACHE_PRUNE_EVERY，默认 3600 秒，0 关闭自动清理。写入和获取锁时检查本进程间隔，后台任务持有共享表租约，按 1000 条分批读取写库，删除时复查过期条件。待三库实测跨进程协调、超千条批次、并发续租、后台失败与显式关闭后手动清理。

类型化 touch、increment_or_add 创建时长、put、put_many、add、remember 和 flexible 两个窗口已绕过整秒转换。Redis 使用 PEXPIRE 和 PX，内存及数据库采用毫秒到期时间，memo 和 failover 转发毫秒参数，原事件仍按秒记录。数据库读写、清理和锁续租同步改为毫秒，Telescope 和 Console 测试建表已更新，未运行。待三库核对零时长、亚毫秒、续期、批量写入、条件写入竞争与溢出。

待集中验收 HTTP、Artisan 和 Worker 的跨进程读写，array、三库、Redis、重复键和缺失值、JSON null、解码失败的 pull、remember 回调失败、零时长、并发计数、溢出、保留过期时间及作用域隔离，核对三语文档。
