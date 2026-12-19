# LR-04 独立任务批量派发

初版对照 `7837d40d8`，本轮按 v0.3.0 复核。[公开入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue.rs#L719-L720)对应 `openrust::queue::bulk`，复用 `IntoJobs`。等待 `PendingBulk` 得到 `Result<Vec<JobId>>`，ID 顺序与输入一致。`on_connection` 和 `on_queue` 按需覆盖目标。按连续目标分组，同步、防抖和唯一任务走单条路径。数据库多行写入、Redis 脚本合并通知，需逐条事件时回退，SQS 复用 `send_batch`。[驱动默认方法](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/driver.rs#L116)对应本仓 `contracts/queue/queue_contract.rs`，自定义驱动默认依次 `push`。

以下实测范围限定 Windows x64 开发快照。托管 SQS、跨主机和最终制品仍需分别验收。

## 默认批量写入与入队事件

从已推送的 `c32cbbdca` 接续。固定版 [Driver::bulk](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/driver.rs#L114-L122) 顺序写入，遇到驱动错误停止，已成功的任务可能留在队列中。对照本仓 `QueueManager::flush_bulk` 与 `QueueContract::bulk`，保留按组准备和顺序写入，不由管理器补造驱动确认。

影响范围为数据库及 Redis 的即时、延迟和逐项批量写入。此前 `JobQueued` 监听器报错会把已经写入的任务当作派发失败，可能触发故障转移。沿用 [Horizon 与其他驱动的确认处理](../extension-parity.md)，写入前拒绝和驱动错误继续传播，写入后观察失败记日志。保留签名、事件载荷和数据库事务边界，写入事件不代表外层事务提交。

2026-12-19 Windows x64，沿用下节的 Rust 1.99.0、锁文件、隔离源码与构建守卫。以下测试通过 `--manifest-path` 选择快照并使用 `--locked --offline`，日志在 `target/tmp/rel-win-flow-86f9/`。

- 修复前 `cargo test -p openrust-framework --no-default-features --test queues custom_bulk_preserves_accepted_jobs_when_observers_fail -- --exact --nocapture` 在 SQLite 上把确认监听器错误返回为存储失败。Horizon 的 `redis_chain_publishes_successor_events_at_atomic_queue_boundary` 在 Redis 8.12.0 的 `post-error` 分组收到 `Backend { source: InvalidPayload }`。见 `obs-before.log` 和 `obs-h-red.log`。
- 修复后同一用例在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 各通过一次。后两者由 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 将隔离服务地址映射到 `TEST_BULK_DATABASE_URL`。通过 `QueueManager::extend` 注册委托数据库的自定义连接。写前拒绝时无记录；三项准备后驱动拒绝第二项，只有第一项收到确认且可领取。写后观察失败时两项均可按序领取，业务 UUID 与驱动 ID 分别一致。备用连接未重复写入，事务内延迟任务回滚后队列为空。见 `obs-after.log`、`dispatch-*-obs.log`。
- `queues` 的 `database_queue_over_http_on_*` 在三库均通过，MySQL 和 PostgreSQL 分别映射 `TEST_ELOQUENT_MYSQL_URL`、`TEST_QUEUE_POSTGRES_URL`。自定义驱动 HTTP、应用间隔离及 Provider 注册检查通过。见 `obs-extra.log`、`dispatch-*-obs-http.log`。
- `cargo test -p openrust-horizon --test runtime --no-run` 后用 `vendor/openrust-horizon/tests/redis_acceptance.py -- <测试程序> --ignored --exact <用例> --nocapture` 为每项单独启动 Redis 8.12.0。上述任务链用例确认写前失败无任务，写后监听器失败仍得到两对 `JobPending` 与 `JobPushed`，队列深度依次为 1、2，按驱动 ID 领取删除后为空。经 HTTP 及 `horizon:work` 复验后继任务。`redis_public_transport_events_follow_writes_reservations_and_commit` 与 `failover_selects_deferred_target_before_commit_and_surfaces_its_write_error` 均通过。见 `obs-h-green.log`、`obs-h-transport.log`、`obs-h-failover.log`。
- Beanstalkd 1.12 使用 WSL2 Ubuntu 24.04 软件包 `1.12-2`，核对 APT 索引 SHA-256 后仅在临时目录解包，独立回环端口设置 `TEST_BEANSTALKD_PORT` 和 `REQUIRE_QUEUE_BEANSTALKD=1`。`queues` 的 `beanstalkd_relative_retry_window_over_http` 通过，已停止临时实例。见 `obs-bean.log`。
- `cargo test -p openrust-framework --no-default-features --features sqs --test cloud` 的 8 项通过，包含回环服务部分拒绝时只确认成功项、观察失败不覆盖原始拒绝。见 `obs-sqs.log`。未访问托管服务。
- 关闭默认功能复验 `queue_sizes` 的 `bulk_preserves_http_context_until_independent_worker`，SQLite 的 HTTP 派发与独立 Worker 消费通过。见 `obs-worker.log`。
- Rust 1.100.0 按 metadata 的 edition 分组执行工作区 rustfmt 检查，41 个成员、866 个目标通过。`cargo clippy --workspace --all-targets --locked -- -D warnings`、关闭默认功能的 `queues` 与单开 `sqs` 的 `cloud` 严格检查通过。品牌工具保留 65 行来源、许可及外部契约。见 `obs-fmt.log`、`obs-clippy*.log`、`obs-brand.log`。
- 三语同步说明部分发送及重试前核对要求。`npm.cmd --prefix docs run build` 通过，Edge 的 `check_browser.mjs` 桌面及移动端共 12 组通过，`check_scope.mjs` 在 `/` 和 `/docs/` 各通过 6,828 个章节锚点。见 `docs-obs.log`、`browser-obs.log`、`scope-obs.log`。

## v0.3.0 派发上下文与事务边界

2026-12-19 从 `main` 的 `052ccfccd` 接续。固定版 [PendingDispatch](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/dispatch.rs#L126) 与 [PendingBulk](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/dispatch.rs#L249-L305) 先取当前上下文，再登记提交后发送。对应本仓 `queue/typed_job.rs` 的 `dispatch_routed` 和 `queue/typed_bulk.rs` 的 `PendingBulk::send`。原实现由提交后的 `QueueManager::dispatch_inner` 或 `flush_bulk` 读取，可能误用后来写入的值。

影响范围为事务内等待单个任务、任务链首个普通任务及独立任务批量派发时的上下文取值时点。保留原有签名、任务 ID、载荷格式、路由与数据库回滚语义。普通 `queue::after_commit` 回调、批次和生命周期驱动另外核对，不改变通用数据库回调的作用域。

- Windows x64，`rustc 1.99.0 (b940084d7)`、Cargo 1.99.0，隔离源码使用根锁文件 SHA-256 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`。以下 Cargo 命令由根目录 `py -3 -B tests/build_guard.py --workflow rel-win-flow-86f9 --` 启动，指定隔离清单和 `--locked --offline -p openrust-framework --no-default-features`。日志在 `target/tmp/rel-win-flow-86f9/`。
- `cargo test --test queue_sizes bulk_ -- --nocapture` 的修复前记录见 `bulk-before.log`。HTTP 请求在事务内派发三个独立任务及一个单条任务，随后把 source 和隐藏 tenant 从 http、7 改为 changed、8，新增隐藏 late。独立 Worker 四次均读到 changed、8、true，原断言失败。修复后仅在有活动事务时复制派发字段，提交时在隔离作用域内还原，沿用发送钩子。没有为快照新增载荷字段。
- `cargo test --test queue_sizes` 的 SQLite 四项通过。真实回环 HTTP 返回四个不同 ID，独立进程运行 `queue:work --queue=emails --stop-when-empty --sleep=0 --force`，依次核对序号、ID、连接、队列、原有字段及 late 缺失，队列清空且无批次记录。`bulk_fake_tracks_only_committed_jobs_and_their_destinations` 覆盖空输入、拒绝批次、回滚、提交时点、异构元组、单个任务、数组和路由覆盖。
- 分别由守卫运行 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py`，把独占 URL 映射到 `TEST_DEPTH_DATABASE_URL`，对同一个 `queue_sizes` 二进制运行 `--exact bulk_preserves_http_context_until_independent_worker --nocapture`，MySQL 8.4.13 与 PostgreSQL 18.7 各一项通过。日志为 `dispatch-mysql-bulk.log` 和 `dispatch-postgres-bulk.log`。
- `cargo test --features redis --test queue_sizes --no-run` 后在专属 tmpfs Redis 8.12.0 校验 PING、INFO server，把回环地址传给 `TEST_DEPTH_REDIS_URL`，同一 HTTP 用例通过，消费后 SCAN 为空。初次复验时容器尚未就绪，启动检查失败，回收后改为有限次等待 PONG 再验。三库与 Redis 最终日志见 `bulk-retry-sqlite.log`、`dispatch-*-bulk-final.log`、`bulk-redis-final.log`。
- `cargo test --features sqs --test cloud` 通过 8 项。真实 AWS SDK 向回环端点发出 FIFO 请求，13 项分成 10 和 3 两组，第二组拒绝中间项。核对组内 ID、消息分组、去重标识和载荷，`JobQueued` 收到 12 个成功 UUID，首个成功事件的监听器报错不影响后续确认，调用方保留 Rejected 错误。独立任务不建批次记录，原有 `Bus::batch` 失败回归一并通过。见 `bulk-final-sqs.log`。
- `npm.cmd --prefix docs run build` 通过入口检查、三语正文和构建。Edge 执行 `docs/tests/check_browser.mjs` 和 `check_scope.mjs`，根路径与 `/docs/` 下三语桌面和移动端共 12 组通过，每个前缀均通过 6,828 个导航章节锚点检查。

### 保存点与混合派发复验

- 初版修复提前构造发送 Future，`typed_dispatch_only_publishes_surviving_savepoints_to_an_independent_worker` 在 Windows 默认栈上报 `0xc00000fd`。改为闭包延迟构造，仅提交后的回调为发送 Future 增加一次堆分配，未调大线程栈。类型化派发、调度、上下文、保存点、任务链及混合派发定向 8 项通过。MySQL、PostgreSQL 保存点复验见 `dispatch-*-bulk-retry-typed.log`。
- 首次并行跑完整 `typed_queue_job` 时，混合用例的进程内 Worker 检测到整个测试进程超过内存限制，执行一项后按设计退出 12。改用独立 `typed_worker_fixture`，保持默认内存保护、任务断言和文件缓存。最终 `cargo test --test typed_queue_job` 报告 64 通过、0 失败，1 个标记 ignored 的 Worker 子进程入口由父测试显式调用。该次不计两个缺少端口而返回的 Redis 场景。另以 `--features redis`、`TEST_TYPED_REDIS_PORT`、`REQUIRE_TYPED_QUEUE_REDIS=1` 实测这两项及批次路由继承共 3 项通过，Redis 8.12.0 回收前无残留键。见 `bulk-complete-typed.log`、`bulk-redis-typed.log`。
- `bulk_keeps_unique_and_debounced_jobs_between_encrypted_deliveries` 使用 SQLite，另以 `TEST_TYPED_JOB_URL` 指向两库隔离实例分别通过。六个输入返回六个 ID，提交前无记录，重复唯一任务只入队一次。Worker 只处理最新防抖内容，两个显式使用 `Crypt::encrypt_string` 的字段在库中无明文，消费时成功解密。过滤钩子移除指定隐藏字段，原调用方保留自己的上下文。此处验证应用显式加密，不承诺队列自动加密整个载荷。见 `dispatch-*-bulk-complete-typed.log`。
- Rust 1.100.0 工作区 `cargo clippy --workspace --all-targets --locked -- -D warnings`、单开 sqs 的 cloud、单开 redis 的 queue_sizes 与 typed_queue_job 严格检查通过。按 Cargo metadata 的 edition 分组执行 rustfmt 检查共 41 个成员、866 个目标，规避 Windows 命令行长度限制。品牌工具通过，保留 65 行来源、许可和外部契约。临时容器已回收。
