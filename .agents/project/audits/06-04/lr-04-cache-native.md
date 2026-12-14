# LR-04 类型化缓存

对照 7837d40d8 crates/cache/src/cache/store.rs，新增 discard 驱动、DiscardStore 与 add_to_integer。保留 null 的删除结果，discard 删除返回 false。基于现有 Store 契约，原生字符串 Store 与 ErasedStore 仍待对齐。未编译、未验收。

存储契约变更：固定版 src/cache/database.rs 按连接时间精度向上取整。OpenRust 的 cache、cache_locks 保留现有 BIGINT 结构，expiration 从 Unix 秒改为 Unix 毫秒，与共享引擎统一；不混用新旧进程，不兼容旧缓存，定制表需使用 BIGINT。涉及读写、计数、清理、租约、Telescope 和 Console 隔离消费者，DynamoDB 的 TTL 仍为秒。

开发中，未编译和验收。对照固定框架 7837d40d8 的 crates/cache/src/cache.rs 和 cache/repository.rs，新增默认、具名及 memo 读取入口，泛型 get、many、pull、put、put_many、add、touch、has、forget、flush 和 remember。沿用原 Repository 和 Facade 的存储与事件，另以 TypedRepository 提供泛型方法，避免覆盖现有 Value 契约。

新增 increment、decrement、increment_or_add。Store::adjust_counter 默认返回 AtomicUpdateUnsupported，StoreCore 复用 change，Redis 通过 Lua 调用 INCRBY 并读取整数字符串，memo、failover 和 null 已接入。原 Facade 计数行为不变。Memcached、DynamoDB、Storage 等未覆盖驱动暂不支持新原子操作。

类型化 flexible 已接入 task::background，复用原 Facade 的 UUID 版本标记和锁，持锁后绕过 memo 复查版本。Facade 保留终止阶段延迟刷新。待验收并发、刷新失败、取消释放、关停、过期与错误类型重算；现有仓储 TTL 按秒取整，与上游亚秒精度仍有差异。

对照 cache/lock.rs，新增 lock、restore_lock、owner_token、TypedLock、Block 和 LockTimeout（423）。原 cache::Lock 已是 ArrayLock、DatabaseLock 等的公开底层类型，暂不替换。新路径通过 acquire_exclusive 禁止数据库同持有者重入，原 get 保持既有行为。待验收竞争、超时、跨进程恢复、续租、取消、异常释放及旧接口回归。

对照固定版 crates/core/src/db/callbacks.rs 的 Commits，根事务提交任务继承锁回调的所有外层跟踪作用域，ScopedLock 正常释放和取消释放均等待提交和提交后回调结束。已接入类型化锁、原有 run_locked 和 flexible。待三库验证嵌套锁、提交中止等待、提交后回调阻塞与失败、租期耗尽后的新持有者保护。

对照固定版 src/cache/commands.rs、database.rs 及 crates/cache/src/cache/memory.rs，新增 cache:prune [store]、Repository 和 TypedRepository 的 prune。array 和 database 按同一时点清理值和锁，memo、failover 转发，其余驱动默认返回 false。待验收空表、过期边界、在用锁、独立锁连接、未知存储及不支持主动清理的驱动。

数据库缓存接入 prune_every、without_pruning 和 DB_CACHE_PRUNE_EVERY，默认 3600 秒，0 关闭自动清理。写入和获取锁时检查本进程间隔，后台任务持有共享表租约，按 1000 条分批读取写库，删除时复查过期条件。待三库实测跨进程协调、超千条批次、并发续租、后台失败与显式关闭后手动清理。

类型化 touch、increment_or_add 创建时长、put、put_many、add、remember 和 flexible 两个窗口已绕过整秒转换。Redis 使用 PEXPIRE 和 PX，内存及数据库采用毫秒到期时间，memo 和 failover 转发毫秒参数，原事件仍按秒记录。数据库读写、清理和锁续租同步改为毫秒，Telescope 和 Console 测试建表已更新，未运行。待三库核对零时长、亚毫秒、续期、批量写入、条件写入竞争与溢出。

待集中验收 HTTP、Artisan 和 Worker 的跨进程读写，array、三库、Redis、重复键和缺失值、JSON null、解码失败的 pull、remember 回调失败、零时长、并发计数、溢出、保留过期时间及作用域隔离，核对三语文档。
