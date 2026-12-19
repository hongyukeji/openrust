# LR-04 队列状态计数

## v0.3.0 接口差异与迁移范围

2026-12-19，基线 `050b47a20`。固定框架 [管理器入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue.rs#L635-L642)、[默认连接和统计](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue.rs#L380-L464) 与 [队列指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queues.md#L1168-L1182) 要求在活动应用内直接使用 `queue::manager().sizes("database", "emails").await?`，也能直接传入 `manager.default_connection()`。

本仓原入口返回 `QueueResult<Arc<QueueManager>>`，默认连接返回 `String`，上述调用均无法按原样编译。首发前迁移到 `Inject<QueueManager>` 和 `&str`。继续响应配置仓储的默认连接变更，既有借用在切换后保持有效。需在应用作用域以外处理解析失败或持有 Arc 的调用方使用现有 `queue::QueueFacade::manager()`。迁移 Admin 的检查、队列和批处理入口，保留错误响应；迁移 Outbox 中继及三语示例。任务载荷、后端结构和命令行参数不变。

原管理器仅根据批量派发后端判断估算值，Cloud 和 failover 转发 SQS 统计时会漏标。现由实际驱动在 `contracts::queue::QueueMetrics` 填写 `approximate`，管理器和 Artisan 共用这份快照。`queue:monitor --json` 新增同名布尔字段。使用完整结构字面量的自定义驱动须显式赋值，使用 `..Default::default()` 的精确计数驱动不受影响。

## Windows x64 消费者复验

在隔离源码中经 `tests/build_guard.py` 使用 Rust 1.99.0 MSVC 和原锁文件（SHA-256 `8fa3308e3daac88c220b9c669fa03faa45f1d58f73acad7957030092bdc50de3`），开发及测试 profile 的调试信息设为 0。对照固定版[数据库领取与统计](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/database.rs#L83-L117)、[Redis 查询](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/redis.rs#L60-L72)及[驱动返回类型](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/driver.rs#L129-L172)。

- `cargo test --locked --offline -p openrust-framework --features redis,sqs --test queue_sizes --test queues --test outbox --test cloud -- queue_depth_matches_independent_worker queue_manager_tracks_config_without_invalidating_borrowed_names transaction_rollback_restart_and_duplicate_delivery real_sqs_protocol_forwards_metrics_publish_reservation_and_settlement custom_queue_connections_resolve_per_application_and_dispatch_over_http` 通过 5 项。验证默认连接切换、新旧借用、连接排序、未知连接、同步与丢弃驱动零计数、仅提供总数的扩展返回 None、作用域外可失败的解析入口。
- SQS 使用本机 HTTP 协议夹具。旧实现返回 Cloud 待执行 3、延迟 2、已预约 1，但估算标记为 false，新增断言失败。修复后直接 SQS、Cloud、failover 的总数均为 6、最早时间为空、估算标记为 true，两个转发入口的 Artisan JSON 一致。未访问托管 SQS。
- `queue_depth_matches_independent_worker` 默认使用临时 SQLite。另经 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 将隔离连接传给 `TEST_DEPTH_DATABASE_URL`，以及为独立 Redis 8.12.0（INFO server、PING 已核对）设置 `TEST_DEPTH_REDIS_URL`，分别对同一测试程序执行 `--exact`。MySQL 8.4.13、PostgreSQL 18.7、Redis 各通过 1 项，容器均回收。
- 四种后端均从真实 TCP 请求和 `queue:monitor emails --max=2 --json` 对比总量、待执行、延迟、有效预约、最早时间、估算标记。正常领取一项并延迟另一项，分项从 0/1/1 到 2/0/0。统计读取不触发迁移，Redis 就绪列表仍空，数据库可读最早时间。独立 Artisan Worker 只执行延迟任务第一次与过期任务第二次，迟到的旧持有者不能确认。最终分项全零、告警解除、迁移回滚成功。
- Outbox 在 SQLite、MySQL 和 PostgreSQL 各通过 1 项，复验事务回滚、独立中继进程重启、重复收件和未清空时禁止回退迁移。
- 关闭可选功能后，以 `cargo test --locked --offline -p openrust-framework --no-default-features --test queue_sizes --test queues --test outbox --test typed_queue_job` 定向复验前述四个非 SQS 用例和类型化作业的 HTTP、事务、批次、调度、重试时钟五项，共 9 项通过。中继子进程不重复计数。日志为 `depth-default.log`。
- 首次编译 Admin 组合发现类型化派发仍对 `manager()` 使用 `?`（E0277）。改用可失败的 `QueueFacade::manager()` 后，`cargo test --locked -p module-admin --test session -- queue_dashboard_reads_the_current_default_and_handles_missing_connections inspection_matches_runtime_and_omits_handler_details` 两项通过。已登录管理员访问队列面板时切换默认连接，依次得到 sync 的 200、缺失连接的 503、恢复配置后的 200。日志为 `target/tmp/rel-win-queue-admin-050b/admin-fixed.log`。
- 稳定版 Rust 1.100.0 的 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。因 Windows 整仓格式检查参数长度限制，按锁定元数据及 edition 分批运行 `rustfmt --check`，42 个成员、864 个目标入口通过。品牌检查通过。
- 三语队列和升级指南完成站点构建、4 项文档测试，每种语言检查 118 个导航章节与 120 份 Markdown。Edge 在 `/` 和 `/docs/` 共通过 12 组桌面及移动检查，两种前缀各通过 6819 个章节锚点检查。

日志在 `target/tmp/rel-win-flow-86f9/`，包括 `depth-red.log`、`depth-final.log`、`depth-{mysql,postgres,redis}.log`、`depth-clippy-final.log`、`depth-fmt-final.log`、`depth-brand.log`、`docs-depth.log`、`browser-depth.log`、`scope-depth.log`。以上为 Windows 原生开发快照，跨主机、其他平台及最终制品仍按 REL-V01 验收。

## 早期实现记录

开发中，未编译或验收。对照固定框架 7837d40d8 的 crates/queue/src/queue.rs、queue/driver.rs、database.rs 和 redis.rs。新增 queue::manager、QueueManager 的 default_connection、connection_names 和 sizes、QueueSizes::total。仓内配置仓储动态读取默认名称，返回拥有所有权的 String。分项不全时返回 None，SQS 标记估算。

数据库以 Worker 领取条件统计到期和过期租约，取首个可领取 ID 的创建时间。Redis 用服务端时钟和 ZCOUNT 统计可领取任务，不移动任务，最早时间沿用就绪列表首项。

待集中验收：三库和 Redis 的延迟边界、租约回收前后、独立 Worker 与 queue:monitor JSON、HTTP 类型化读取、SQS 估算、同步与空驱动、自定义驱动只有总数、未知连接和三语示例。
