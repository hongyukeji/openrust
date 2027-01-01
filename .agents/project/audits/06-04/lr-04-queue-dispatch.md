# LR-04 任务派发与超时错误

## Windows 绝对延迟与 Redis 毫秒取整 {#rel-v01-redis-absolute-precision}

`redis_queue_rounds_absolute_enqueue_and_chain_deadlines_up` 首轮在 Windows 上得到整秒分值，预期高 1 毫秒。原因是 `SystemTime` 在构造 `Delay::Until` 前已将 1 纳秒截成 0。Windows 改用可精确表示的 100 纳秒，其余目标保留 1 纳秒。新增断言先读回 `SystemTime` 的纳秒余数，再执行现有两次 `ZRANGE ... WITHSCORES` 校验。队列实现和向上取整断言均未变。

独立 Redis 8.12.0 的初始任务与后继任务均写入下一毫秒，未到期不可领取，清理各返回 1。另通过真实 HTTP 队列和二次检查拒绝后的归还用例。仅实测 Windows x64，未将其他系统的分支计入。

2027-01-01 Windows x64、Rust 1.99.0、守卫 `rel-v01-api`，日志均位于 `target/tmp/lr06-view/`。`six-search-final.log` 全仓 879 个 Cargo 目标格式与严格 Clippy 通过。`six-redis-queues.log` 记录首轮失败。修正后 `qrepro.log` 及 `seven-redis-queues.log` 同一组 3 项均通过。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 重试期限、并发重试与独立 Worker 上下文 {#rel-v01-jan-worker-retries}

2027-01-01，Windows x64、Rust 1.99.0。复用 `queue_worker` 的真实 HTTP、冻结应用时钟及独立 Artisan Worker 夹具。`absolute_deadline_settles_unreachable_retries_with_the_original_cause` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 下核对无法按期执行的重试保留原原因，五条最终失败，期限内重试保留 UUID 且第二次成功。

`competing_redis_retries_claim_the_database_failure_before_publishing` 使用独占 Redis 8.12.0 和独立的数据库失败记录。同一进程的两个并发重试只有一个返回成功，实际队列仅一条，旧快照和重复请求均未发布。无效队列派发报错并保留原失败记录。MySQL 及 Redis 的 `artisan_worker_*_retries_failures_and_hydrates_context` 各通过一次，覆盖独立进程重试、失败及上下文恢复。

守卫 `rel-v01-api`。`target/tmp/lr06-view/second-worker.log` 的 9 项默认结果已包含 SQLite，另见 `six-build.log`、`extra-{mysql,postgres}-queue_worker.log`、`extra-redis-claims.log`、`extra-{mysql,redis}-worker.log`，`extra-all.log` 退出 0。没有使用正式集群和跨主机故障切换。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 失败任务存储配置校验 {#failed-job-storage-settings}

2026-12-27 从 `ca522ab6e` 接续。固定 Laravel Rust 使用类型化失败任务设置区分数据库存储和丢弃。OpenRust 基线允许布尔值 `queue.failed.driver` 启动，配置在启动后被改为布尔值时，Artisan `queue:failed` 也退出 0。旧数据库提供器还会把非字符串连接名解释为默认连接。见 `target/tmp/artisan-db-sqlsrv/queue-failer-settings-baseline.log`。 [固定版失败任务配置](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/queue.rs)

应用启动和内置失败任务提供器使用同一份配置解析。驱动须为非空字符串或 `null`；数据库驱动的具名连接须为字符串，省略或使用 `null` 则采用默认连接。表名复用队列现有规则。启动失败归于 `StartupError::Queue`；启动后写入无效驱动时，Artisan 退出 1，容器工厂错误保留配置字段诊断。实际回归也确认省略驱动、JSON `null` 及字符串 `null` 都可关闭失败任务存储。

Windows x64、Rust 1.99.0 通过 `queue_boot` 6 项、`queues` 9 项及 `failed_job_collections` 的 Artisan 重试回归，子进程夹具由测试入口启动。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的实际 HTTP 与队列持久化回归通过。框架库与三个测试目标通过严格 Clippy，改动范围格式、三语内容及 Git 差异检查通过。托管 SQS 组合继续按原发布矩阵复验。日志见 `target/tmp/artisan-db-sqlsrv/queue-failer-settings-final.log`。

## 选定驱动后的队列表名校验 {#queue-driver-table-validation}

2026-12-27 从 `a88209da3` 接续。固定 Laravel Rust 对类型化 `ConnectionConfig::Database` 校验表标识符。OpenRust 的具名连接允许登记同名自定义驱动，并在运行时优先选择其工厂。旧版启动仍按 `database` 的内置表名规则拒绝该连接，在实际 HTTP 消费者复现 `queue.connections.exports.table` 启动错误。见 `target/tmp/artisan-db-sqlsrv/queue-driver-table-baseline-retry.log`。 [固定版队列校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue.rs#L589-L618)

启动校验先确认应用登记的驱动，再对内置数据库连接校验表名。自定义工厂在正常解析时接收原始 `table` 字符串，类型化校验和内置数据库驱动复用标识符规则。HTTP 回归使用 `booted` 注册的 `DaTaBaSe` 工厂读取 `warehouse/exports`，并在另一应用的内置路径复验表名拒绝。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test queues --test queue_boot --test workflow_config`，默认环境报告 20 项通过。SQLite 实测数据库队列投递与领取，MySQL 8.4.13 和 PostgreSQL 18.7 各用独占数据库重复实际 HTTP 队列测试。首次夹具变量名未匹配测试入口，按目标要求映射连接地址并启用必需变量后复跑通过。框架库与三个测试目标严格 Clippy、改动范围格式、三语内容和 Git 差异检查通过。日志见 `target/tmp/artisan-db-sqlsrv/queue-driver-table-verified.log` 与 `target/tmp/artisan-db-sqlsrv/queue-driver-table-databases.log`。

## 校验最终队列配置 {#queue-final-startup-settings}

2026-12-27 从 `12eaec41e` 接续。固定 Laravel Rust 在注册应用提供者后核对类型化队列配置。OpenRust 的应用仓储支持在 `booted` 更新最终配置，旧版队列 Provider 提前拒绝待修正的配置。基线实际 HTTP 报告 `queue 必须是配置映射`，没有进入 `booted` 回调。见 `target/tmp/artisan-db-sqlsrv/queue-final-config-baseline.log`。 [固定版启动校验](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L989-L1043)

Provider 启动检查静态任务及回调名称，应用在 `booted` 后通过既有 QueueManager 校验默认连接、驱动和表名。实际 HTTP 读取修正后的 `sync` 连接，另一个应用经 Artisan `queue:work --once --sleep=0` 退出 0。原有反例继续核对 `booting` 及 `booted` 留下无效配置时的 HTTP 和 Artisan 启动错误。

Windows x64、Rust 1.99.0 经守卫运行 `cargo +1.99.0 test --locked --offline -p openrust-framework --test queue_boot --test queues --test workflow_config --test search`，分别报告 5、8、6、17 项通过。队列 HTTP 覆盖 SQLite 和应用自定义驱动，外部队列后端沿用各自的环境门槛。框架库和四个定向目标通过严格 Clippy，改动范围格式、三语内容及 Git 差异检查通过。日志见 `target/tmp/artisan-db-sqlsrv/queue-final-config-verified.log`。

## 2026-12-19 绝对重试期限与失败结算

从 `1394ed757` 接续。固定版 [Worker::retry_or_fail 与 expires_within](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/worker.rs#L259-L284) 在重试前检查相对期限，保留本次错误。本仓另有 `JobOptions::retry_until` 及生成任务的绝对期限。修复前 HTTP 派发、独立 Artisan Worker 退避恰好触及绝对期限仍返回 `released_after_exception`，下次领取才失败，丢失本次原因（`target/tmp/rel-win-flow-86f9/abs-before.log`）。调整范围为当前尝试的退避、限流等待与主动释放，触及任一期限即结算失败。两种期限同时设置时延续领取时较早者生效的规则。保留公开签名、载荷和手工重试时重算期限的入口。

- `queue_worker::absolute_deadline_settles_unreachable_retries_with_the_original_cause` 通过真实 HTTP 派发 6 条任务并启动 7 个独立 Worker。退避、主动释放恰好到期，限流等待超过期限，以及两种期限分别先到的 5 条任务均在首次尝试写失败表并调用一次失败处理器，按 UUID 和原因核对。最后一条退避结束时仍差一个时钟刻度，仅把隔离库的 `available_at` 调到 `created_at` 模拟可领取，冻结应用时钟重领，原 UUID 的第二次尝试成功。
- Windows 的 `SystemTime` 不能表示相隔 1 纳秒的两个派发时间。绝对期限和既有相对期限回拨测试分别复现了这个边界（`abs-after.log`、`abs-bud.log`）。Windows 使用 100 纳秒，其他平台沿用 1 纳秒，均核对到期前成功和恰好到期失败。
- 对照固定版[异常次数与重试窗口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queues.md#L546-L565)，`typed_queue_job::exception_budget_settles_a_batch_chain_once_across_independent_workers` 用正式迁移、文件缓存和三个独立进程验证 `tries=1`、`retry_for=5.minutes()`、`max_errors=2`。首次异常、主动释放均不结算，第二次异常后任务失败记录与失败回调 UUID 一致。链和批次各执行一次 catch，批次执行一次 finally，链尾跳过，成功回调未执行。允许失败的批次未取消，已结束，待处理与失败计数均为 1，队列为空。

Windows x64，构建守卫 `rel-win-flow-86f9`，隔离快照与工作树受影响文件逐一核对。Rust 1.99.0，Cargo.lock SHA-256 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`。日志位于 `target/tmp/rel-win-flow-86f9/`。

- `cargo test --locked --offline -p openrust-framework --no-default-features --test queue_worker --test typed_queue_job --test queues --no-fail-fast -- absolute_deadline_settles http_dispatch_preserves_retry_deadline artisan_worker_uses_database_time worker_checks_the_dispatch_clock exception_budget_settles typed_jobs_restore_models_in_an_independent_worker typed_worker_timeout_only_reaches_failure_hooks typed_batch_tracks_skipped database_queue_over_http_on_sqlite artisan_worker_database_retries_failures_and_hydrates_context custom_reservations_isolate --nocapture` 通过 5 + 5 + 1 项。见 `deadline-regress.log`。
- 使用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 分别为上述两项新增测试启动独占数据库，依次将测试地址映射为 `TEST_WORKER_DEADLINE_URL`、`TEST_TYPED_JOB_URL`，运行对应测试程序的 `--exact <测试名> --nocapture`。MySQL 8.4.13 与 PostgreSQL 18.7 各 2 项通过，临时容器已回收。见 `dispatch-mysql-deadline.log`、`dispatch-postgres-deadline.log`。本批覆盖数据库队列与文件缓存，跨主机、外部队列确认丢失和最终制品另验。
- 稳定版工作区严格 Clippy、分组 rustfmt（41 个成员、866 个目标）及品牌检查通过，见 `deadline-clippy.log`、`deadline-fmt.log`、`deadline-brand.log`。三语 `npm.cmd --prefix docs run build`、Edge 浏览器 12 组、`/` 和 `/docs/` 各 6,828 个章节锚点通过，见 `docs-abs.log`、`browser-abs.log`、`scope-abs.log`。

## 2026-12-19 队列早于缓存恢复

`QUEUE_DEBOUNCE_FAIL_CLOSED=true` 在缓存缺失、标识不可解析或读取失败时按异常路径处理，默认关闭以保留上游行为。`strict_debounce_retries_until_the_cache_owner_is_known` 验证第一次未写业务表，恢复 UUID 后仅第二次执行。框架 `--lib`、`typed_queue_job`、`cache_facade` 共 127 项通过，4 项忽略。[现行 debounce_recovery 入口](../../../../tests/acceptance/tests/queue.rs) 使用 SQLite、文件缓存及普通和硬超时模式的 8 次独立 Worker，确认缓存目录缺失期间两条任务均保留，恢复后只执行最新任务。不能替代业务幂等或识别复制滞后造成的旧 UUID。

## 2026-12-19 入队失败恢复前一代防抖记录

`typed_job_debounce_keeps_latest_per_key` 连续派发两条同键任务，再重命名 SQLite 队列表制造真实写入失败。修复前最新 UUID 变为 `None`。改为比较交换取得前值，在窗口内及达到 `max_wait` 后失败均条件恢复原值，10 次独立 Worker 验证旧消息没有复活，前一条有效消息仅处理一次。`typed_queue_job`、`cache_facade`、框架 `--lib` 共 126 项通过，4 项忽略。未覆盖缓存与队列同时失联或跨服务原子提交。

## 2026-12-18 防抖窗口换代与失败清理

对照 Laravel Rust `dc1a14e32` 的 `crates/queue/src/queue/debounce.rs`，修复本仓整秒截断和无条件清理。`typed_queue_job::debounce_preserves_a_newer_window_and_honors_subsecond_deadlines` 在修复前复现旧处理器清除等待窗口。窗口改用首次应用时间和当前 UUID，比较交换换代，条件删除关闭到期窗口；兼容已有整数秒记录。SQLite + 文件缓存覆盖中间件同键派发、500 毫秒截止前 1 纳秒、恰好截止、回拨与旧记录。`failed_dispatch_cannot_forget_the_replacement_written_during_cleanup` 通过数组缓存的 `ForgettingKey` 监听器在删除前写入另一 UUID，确认失败回滚不能误删。

macOS arm64 经构建守卫运行 `cargo test --locked -p openrust-framework --test typed_queue_job --test cache_facade --lib`，126 项通过，4 个忽略入口。工作区严格 Clippy、格式、三语内容检查通过。自定义缓存须支持带零 TTL 的原子比较交换；本次未实测外部缓存服务。

## 2026-12-18 Worker 状态与 New Relic 导出

macOS arm64、Rust 1.100.0，构建 `cargo test --locked -p openrust --features new-relic --test new_relic_app --no-run`，通过 `PYTHONPATH` 提供 `opentelemetry-proto==1.43.0`，执行 `python3 -B tests/new_relic_acceptance.py <binary>`。SQLite 专项通过 18 次独立 `queue:work --once --json`，逐次比对进程输出、文件警告、应用报告计数、消费 Span、隔离子 Span 和 `queue.job.duration` 直方图。自动重试仅记录一次含任务名、尝试编号、延迟的警告，主动释放无警告；持续故障的第二次尝试只报告一次。隔离子任务可记录 `failed`，父 Worker 成功安排退避时记录 `retrying`，两者同一追踪且只计一次消费耗时。

缺行删除为 `missing_models`，被替代为 `debounced`，显式删除为 `deleted`。普通和隔离任务组成的两成员删除批次完成，无待执行或失败成员。结合 `6d3e8f678` 与 `6672bba3f` 的缺行策略、续链和延迟回调验证。三库常规 OTLP 回归通过，MySQL 8.4.13、PostgreSQL 18.7 使用独立容器。Rust 1.100 的 `type_name::<std::io::Error>()` 返回 `core::io::error::Error`，异常源断言精确接受两种定义路径。以上仅为本地 OTLP protobuf 接收器，未连接托管租户。

## 2026-12-18 限流、模型恢复和链失败

`TEST_WORKER_BACKEND=sqlite TEST_OUTCOMES_ONLY=1`：两个独立 Artisan 进程通过文件缓存读取同一防抖键，普通及硬超时模式下旧链首均输出 `debounced`，旧任务及其链尾均无副作用。新任务和显式删除链的两步各输出 `deleted`，成功延迟回调均交付，队列与失败表为空。此项核对 Artisan JSON 和实际执行结果，未采集 New Relic 数据。

macOS arm64、Rust 1.100.0，`cargo test --locked -p openrust --features redis --test queue_hard_timeout`。`TEST_WORKER_BACKEND=sqlite TEST_QUOTA_ONLY=1` 下普通和隔离 Worker 各跑三种限流路径。等待分支以 `available_at - created_at` 检查约 60 秒释放，异常上限 1 时仍能再执行成功；预期等待超出 `retry_for` 和显式终止时，首次尝试即失败，回调收到限流原始原因，合计四条失败记录。

`TEST_FAIL_EXCEPTION_ONLY=1` 通过 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7：普通和隔离 Worker 分别对临时缺表重试，恢复表后才按缺行策略处理；损坏的复合值键即使启用缺行删除也直接失败，异常不包含原始键内容。手动错误及类型化恢复均核对缺行删除与失败表。同步、普通及隔离链首缺行均按任务 UUID 验证只追加一次失败回调；数据库队列无遗留后继。另运行完整 SQLite 进程套件，验证硬超时后隔离任务与回调取得同一非空队列记录 ID，同步任务及回调无记录 ID，独立和应用内 Worker 内存策略、退出和恢复通过。

## 2026-12-18 独立 Worker、时钟与投递

macOS arm64、SQLite，`queue_worker::http_dispatch_preserves_retry_deadline_across_worker_clock_rollback` 通过。冻结 HTTP 应用时钟，发起 3 次请求、启动 5 次独立 Artisan Worker。`retry_for=1.5s`、退避 2 秒，回拨后允许重试。仅把 SQLite 可领取时间改为数据库当前秒，重领时 UUID 不变、尝试次数递增，原期限前 1 纳秒执行，恰好到期拒绝；首次异常退避恰好到期也直接失败。核对首次执行 3 次、第二次执行 1 次、失败表 2 行、队列空。

经构建守卫执行 `cargo test --locked -p openrust-framework --test queue_worker --test typed_queue_job --lib -- http_dispatch_preserves_retry artisan_worker_uses_database_time artisan_worker_database_retries worker_checks_the_dispatch_clock queue_fake_uses_application_time retry_deadline_includes_delay`，6 项通过，含冻结时钟限流、数据库排期与绝对延迟。工作区格式和严格 Clippy 通过。

`openrust-framework --test queue_worker artisan_worker_uses_database_time_for_delayed_jobs_with_frozen_application_clock` 在 macOS、Rust 1.100.0 和隔离 SQLite 通过。冻结派发应用时间后，普通相对延迟仍以数据库时间为基准（600 秒），绝对延迟按传入时间写入。独立 Worker 的应用时间推进至绝对排期之后时，两项任务仍未领取、尝试次数为零。将隔离记录的 `available_at` 设为数据库当前秒模拟到期，应用时间保持冻结，第二个 Worker 两项均首次成功，无剩余任务或失败记录。没有等待完整 600 秒。

`4e6f7c4bf` 在 macOS 上运行 `openrust-framework --test queue_worker artisan_worker_database_retries_failures_and_hydrates_context` 通过。独立 SQLite Worker 在启动后冻结应用时钟，数据库仍按自身时间领取。核对限流释放延迟 2 秒、锁冲突释放延迟 3 秒，第二个限流 Worker 推进应用时钟 2 秒后成功执行。

<a id="mail-attachment-rust-fixture"></a>

`c1e1a564c` 使用 MySQL 8.4.13、隔离 Redis、Mailpit 和回环对象服务，开启 `REQUIRE_DELIVERY_SERVICES=1`，配置 `TEST_DELIVERY_MYSQL_URL`、`TEST_REDIS_PORT`、`TEST_SMTP_PORT` 和 `TEST_SMTP_HTTP_PORT`。`openrust-framework --features redis,s3 --test mail_notifications` 分别筛选 `notification_envelope_and_attachment_sources`、`attachment_sources_resolve_over_http`、`artisan_worker_uses_real_smtp` 和 `artisan_worker_records_a_failed_smtp`，4 项通过。307 后目标下载次数为零。入队后移除定制器标记，缺文件和远端 503 分别触发退避，最终邮件保留定制头和正文，读取更新后的附件。HTTPS 地址校验后由测试中间件转至指定回环 HTTP 端口，未覆盖附件 TLS 握手。

`e7f1ed5e4` 的 SQLite `queue_worker artisan_worker_database_retries_failures_and_hydrates_context` 通过。主动释放输出 `RELEASED` 和 `released`，异常重试输出 `RETRYING` 和 `released_after_exception`，第二次均为 `DONE`。`typed_queue_job` 筛选 `typed_batch_tracks_skipped`、`worker_checks_the_dispatch_clock`、`queue_fake_uses_application_time`、`runs_jobs_` 共通过 7 项。取消批次的两次领取分别输出 `DELETED` 和 `deleted`，连同失败链的剩余成员，数据库有 4 项 `skipped`。冻结派发时间后回拨一秒和到期前一毫秒均成功，恰好到期写入一条失败记录。独立尝试覆盖释放、失败、成功、链和批次变更，与真实派发分开核对。

`e8a1e702b` 在 SQLite 独立 Worker 中验证 Slack Webhook 403 只投递一次，429 和 307 各向原地址重试一次，跳转目标没有收到请求。MySQL 8.4.13 和隔离 Redis 通过 `TEST_DELIVERY_MYSQL_URL`、`TEST_REDIS_PORT`、`REQUIRE_DELIVERY_SERVICES=1` 运行 `openrust-framework --features redis --test mail_notifications slack -- --test-threads=1`，共 6 项通过。Bot 使用 `ratelimited`，Webhook 使用 429，先检查首次释放与退避，再推进隔离队列到期时间。供应商接口均为回环 HTTP。

`delivery_placement_resolves_each_default_independently`、`artisan_worker_delivers_mail_and_notification_after_commit` 通过。`openrust-sms --test sms_manager native_sms` 通过 4 项，独立 Worker 夹具由父测试调用。覆盖默认与显式连接及队列、提交后投递、回滚、短信加密及应用隔离。

## 2026-12-18 监听器生成与消费

[现行 listener_consumer 入口](../../../../tests/acceptance/tests/queue.rs)在隔离源码复跑。Artisan 生成事件和两种队列监听器，Rust 1.100.0 以 `-Dwarnings` 编译后执行 `ListenerRegistry` 注册。脚本按 Cargo 报告的框架编译配置选择 Serde，并从本次产物收集依赖搜索路径。

Horizon 的 `runtime` 目标经 `redis_acceptance.py` 在 Redis 8.12.2 上运行 `redis_job_types_and_silencing_follow_native_producers_and_raw_retry` 通过。三库 `queue_worker` 的 `declared_model_updates_dispatch_through_http_and_independent_worker` 删除模型后，创建监听器返回 `missing_models`，更新监听器显式要求失败后返回 `failed`，只有后者增加失败记录。

已通过的 `typed_queue_job` 套件中，`typed_queue_fake_records_http_dispatch_and_restores_nested_selection` 覆盖嵌套选择恢复、错误诊断和载荷隔离。`isolated_attempts_do_not_resolve_a_delivery_driver` 记录 `offline` 连接与 `notices` 队列，隔离执行不调用驱动工厂，显式解析后调用一次。`typed_job_dispatches_through_the_actual_http_queue` 核对 HTTP 派发后的 `sync` 连接和 `notices` 队列，`typed_event_queued_macro_discovers_and_runs_in_independent_worker` 覆盖独立 Worker 消费。

## 2026-12-18 独立 Worker 与同步派发

设置 `TEST_FAIL_EXCEPTION_ONLY=1`，分别以 `TEST_WORKER_BACKEND=sqlite`、`mysql` 和 `pgsql` 运行 `cargo test --locked -p openrust --features redis --test queue_hard_timeout`。外部库通过 `TEST_WORKER_MYSQL_URL` 和 `TEST_WORKER_POSTGRES_URL` 指向隔离 MySQL 8.4.13 和 PostgreSQL 18.7。三库均通过。父进程按 UUID 查 `failed_jobs`，确认子进程回传 `IsolatedJobRow` 和完整主键 `9223372036854775807`，旧式错误保留 `users` 表名。两种任务启用缺行删除时都返回 `missing_models`，不写失败表。

macOS、Rust 1.100.0。`086e9c007` 修正 Cloud Agent 关停测试缺少 `sqs` 功能条件的问题。关闭时启动返回含连接名和驱动名的 `BootstrapError::Queue`。启用时使用 Unix 套接字模拟 Agent，验证等待和已领取两条关停路径。

`5b80288d9`、`f2f9da7dd` 经隔离脚本在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 上运行 `--test queue_worker declared_model_updates_dispatch_through_http_and_independent_worker` 和 `--test typed_queue_job typed_jobs_restore_models_in_an_independent_worker`。前者设置 `TEST_TYPED_MYSQL_URL` 与 `TEST_TYPED_POSTGRES_URL`，后者逐库设置 `TEST_TYPED_JOB_URL`。监听器模型标识损坏、类型化任务模型键损坏，允许三次尝试，首次即进入失败表。按 UUID 查询字段诊断。另验正常缺行默认删除、显式失败和 `Person` 主键 2 诊断。

`3e944c7d0` 之前默认栈下 `workflow_queueable_restores_models_and_fake_snapshots` 和 `timed_workflow_recovers_sleep_timeout_and_ordered_inbox` 先后触发栈溢出。`QueueManager::dispatch` 将内部派发任务放到堆上，每次调用增加一次分配。通过守卫运行 `cargo test --locked -p openrust-framework --test workflow_store` 通过 21 项，`--test broadcasting --test queue_worker --test typed_queue_job` 分别通过 14、11、56 项。上述套件合计标记忽略 5 项。部分外部服务用例缺少环境变量时提前返回，计数不代表实测所有服务。启用 `sqs` 后两个溢出场景与 Cloud Agent 关停均通过。默认 `--lib` 筛选 `wakeups_respect_rescheduling_and_cancellation`、`malformed_advance_is_not_retried`、`replaced_error_is_dropped_after_unlocking_attempt` 通过 3 项。

对照 7837d40d8 queue/delivery.rs、client/error.rs。delivery::refused 改接收框架 Error，标准错误入口迁为 refused_source，邮件、广播及通知同步调整。HTTP 客户端错误沿用 RequestFailed，新增 response、is_timeout、is_permanent 判定。待验拒绝与重试分流。

对照 7837d40d8 queue/delivery.rs:15，公开 queue::Placement，用本仓 Container 解析连接及队列；通知沿用原路径，邮件和短信 PendingQueue 共用同一类型。短信模拟器按提交时刻换算绝对延迟。delivery_placement_resolves_each_default_independently 已补，未运行。

对照 7837d40d8 queue/worker.rs:258 和 queue/commands.rs:246。迁移影响：已取消批次跳过的成员由 Processed 改报 Deleted；主动释放的 Artisan JSON status 从 success 改为 released，result 仍为 released。异常后释放保留 released_after_exception。待 queue_worker 与 typed_queue_job 实测。

对照 7837d40d8 queue/payload.rs:302、349，typed_job::restore 在 Undecodable 时标记 fail_without_retry，隔离进程沿用 fail_immediately；查询错误不作终态标记。Worker 和 SyncQueue 在缺失模型终态先运行链失败回调，再跳过无法恢复的任务钩子。待真实队列验收，未运行。

对照 7837d40d8 queue/fake.rs:748、core/clock.rs:39，Delay::remaining 按应用时钟计算绝对延迟，供 fake、Beanstalkd、重叠锁和限流中间件使用。queue_fake_uses_application_time_for_absolute_delays 覆盖未来、过去和相对值。未运行，实际驱动与中间件仍待验证。

LR-04 对照 7837d40d8 queue/payload.rs:385、worker.rs:452、core/clock.rs:39，派发与 Worker 改读应用时钟，保留亚秒精度，到期相等即拒绝。retry_deadline_includes_delay_and_clock_rollback 覆盖边界与回拨；未运行，HTTP 派发与 Artisan Worker 实测尚待完成。

对照 7837d40d8 testing/queue.rs:129、queue/payload.rs:153，单次测试记录任务提出的链与批次操作，独立于 Worker 实际提交。typed_queue_job 增补 EditChain 和 DynamicBatchRecord 的首次释放断言，以及 fail-after-edit 的链和批次同时追加后失败断言。待集中运行及 Worker 路径实测。

对照 7837d40d8 queue/worker.rs::retry_or_fail：可重试的 TooManyAttempts 按 retry_after 释放，不计普通异常次数；隔离响应传递额度及等待时长，父进程重建限流错误。等待超出 retry_for 或显式失败时走终态。待真实 Worker、限流缓存、隔离进程及失败回调验证。

对照 7837d40d8 queue/worker.rs::retry_or_fail：自动退避重试新增 WorkResult::Retrying 和 JobOutcome::Retrying，穷举匹配需补分支。保留已有 Artisan JSON status=released_after_exception，补 retrying 标识；成功安排重试仅告警，不重复触发应用异常报告。主动释放仍为 Released。待 Worker 和 New Relic 实测。

对照 7837d40d8 queue/payload.rs 与 worker.rs：WorkResult 和 JobOutcome 增加 Debounced、MissingModels，下游穷举需补分支。隔离进程在调用处理器前检查防抖，父进程按跳过处理，不派发链后继。模型缺失仅在配置允许丢弃时归类为 MissingModels。待真实 Worker、Artisan 与观测验收。

公开契约影响：对照 7837d40d8 queue/payload.rs 与 worker.rs，显式 Attempt::delete() 成功时新增 WorkResult::Deleted、JobOutcome::Deleted。下游穷举 WorkResult 需要补分支；删除仍按成功推进链、批次和延迟回调。待普通 Worker、硬超时隔离、同步连续任务与 New Relic 消费验收。

固定框架 7837d40d8 queue/attempt.rs 的 Attempt::id 保持派发 ID 语义。OpenRust JobContext::job_id 另取驱动记录 ID，隔离任务请求显式传递，不修改持久化载荷。tests/queue_hard_timeout.rs 的 blocking 场景记录并比较子进程、失败回调两端 ID；待编译及真实 Worker 执行。

## 异步驱动依赖

后续开发：按固定版本 Lazy::get_or_try_init 的独立任务契约，四类驱动共用独立应用作用域，每轮用 watch 通知等待者，成功值由 OnceLock 保留，失败后允许新一轮。取消所有等待者不取消创建；运行时终止导致通道关闭时返回工厂错误。待集中实测，未关闭。

对照固定框架 7837d40d8 的 core/src/container/lazy.rs 中 LazyDriver::get。队列、搜索、工作流与缓存的 DriverCell 在等待初始化前借用容器等待图，缓存独立任务显式继承驱动身份。待验收服务和驱动互相等待、两个并发工厂形成环、正常并发共享、失败重试及取消；未声明与上游共享失败结果等价。

## 类型化队列连接迁移

对照固定框架 7837d40d8 的 queue/src/queue/driver.rs，工厂 config 改为借用 ConnectionConfig，settings 借用原始对象。原 JSON 入口迁至 raw_config 和 json_settings，原始 extend 签名保留。影响 Registrar、异步 LazyQueue、Manager 与 Facade 的 extend_typed 和三语队列教程。以下早期 JSON 实现记录只作历史对照。

内建设置：对照固定框架 core/src/config/queue.rs，新增 DatabaseQueue、RedisQueue、DatabaseBatches、FailedJobs、DatabaseFailedJobs 及 Sync、Discard 连接。Discard 序列化到本地 null 驱动。骨架接入 DB_QUEUE_FAILED_CONNECTION 和 DB_QUEUE_FAILED_TABLE。Redis block_for 支持精确时长，保留整数秒，Beanstalkd 仍只接收整数。待集中验收配置缓存、独立失败库、批次表、Redis 亚秒阻塞及停止信号。

Queue 总入口、SqsQueue、SqsOverflow、AwsCredentials 和 CloudQueue 已开发。沿用 MANAGED_CLOUD_QUEUES_CONFIG 与 MANAGED_CLOUD_LOG_SOCKET；Provider 保留平台原始队列清单、地址和轮换凭据。骨架与类型化入口优先读取 AWS_ENDPOINT_URL_SQS。待集中验收配置缓存、凭据脱敏、SQS 回环、溢出存储和托管 Worker。

自定义连接（开发中）：对照固定框架 core/src/config/queue.rs 与 queue/src/queue/driver.rs。新增 ConnectionConfig::custom、CustomConnection、ConnectionDefinition 和 QueueManager／Facade::extend_typed；自定义驱动按 ASCII 小写注册和解析，旧 extend 仍接收原始 JSON。配置缓存要求 settings 可序列化，工厂按 DeserializeOwned 解码并复用同类型引用；与上游内存类型擦除不同，首次读取按 JSON 结构校验。仍需核对内建配置类型。待集中验收独立 Provider 两个命名连接、大小写、缓存重载、错误类型、脱敏、HTTP 与 Worker。

Registrar::queue 和 Drivers::extend 已接入应用服务注册。保留同步连接解析，按命名连接延迟初始化异步工厂，使用独立容器作用域与 OnceCell，失败或 panic 后可重试。完整应用在 booted 后检查驱动注册，不连接后端。待验收并发首次访问、初始化失败恢复、booted 注册、未知驱动启动失败、独立 Worker 派发及领取。

异步驱动能力：QueueManager 和队列 Facade 增加 connection_async，queue:clear、queue:work 和 horizon:clear 在检查 clearable 或 into_any 前取得实际驱动。同步句柄初始化后委托可选能力及分项统计。待验收冷启动首次清空、禁止清空不触发工厂、无清空能力、初始化错误与重试、实际 Worker 和 Horizon 扩展组合。

固定版 queue.rs 和 queue/dispatch.rs 的 after_commit 与 dispatch_borrowed：合并类型化任务、批量、批次和链首批次的事务回调入口。普通派发在登记回调前解析目标，dispatch_sync 保持立即执行。Schedule::job 记录调用位置，每轮借用任务并立即编码。待集中验收：三库事务提交、回滚与保存点，未知目标报错时机，QueueFake 可见性，独立 Worker 和 schedule:run 多轮执行及错误位置。

### 借用任务的派发时机与事务边界

2026-12-19，基线 `df150eaa9`。固定框架 [dispatch_borrowed](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/dispatch.rs#L173-L192) 在返回 Future 前取得应用、选择连接与队列并编码任务。[队列事务指南](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/queues.md#L437-L465) 区分提交后入队及立即执行。本仓原先仅提前编码，切换默认连接后首次轮询错误地发往 alternate，回归 `borrowed_dispatch_captures_route_payload_and_call_site_before_polling` 复现（退出 101）。影响调度器的借用入口，需固定本次派发的应用及目标，下一轮仍读取新配置。公开签名、普通任务等待派发的时机、持久化格式不变。

复用 `CapturedScope` 绑定原应用和事务，借用时按任务声明及显式覆盖解析目标，沿用单任务与链任务的提交后派发逻辑。测试将 Future 交给另一应用轮询，分别检查两端的 QueueFake、输入快照、两次派发的 ID、队列与连接及错误的调用位置。另用 `schedule:list --json` 和两轮 `schedule:run` 核对默认与具名目标、失败退出码及重复调度。链首批次使用 `queue::chain(queue::batch(...)).then(...)`，与[固定版 IntoJobs](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/chain.rs#L91-L157) 一致，普通元组只接受 Job。

队列统计、Admin 和 SQS 估算标记前批 `df150eaa9` 已正常推送并核实远端。其后快进到 `6d5531c21`，Admin 合并为单模块，重新从该提交归档源码并叠加本次改动。Windows x64 MSVC 使用 Rust 1.99.0，Cargo.lock SHA-256 为 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`。日志位于 `target/tmp/rel-win-flow-86f9/`。

在新快照中，以稳定版按 Cargo 元数据中的 edition 分组运行 `rustfmt --check`，41 个成员、863 个目标入口通过。品牌脚本使用 `git ls-files`，在 Git 归档子目录执行时未取得发行文件清单，改由守卫在实际工作树运行 `py -3 -B .agents/project/tools/check_branding.py`，65 行例外核对通过。三语站点 `npm run build` 的 4 个测试、每种语言 118 个导航章节与 120 份 Markdown 均通过。Vite 提示部分文件超过 500 kB。Edge 的 `check_browser.mjs` 在两个路径前缀共通过 12 组检查，`check_scope.mjs` 在 `/` 和 `/docs/` 各通过 6828 个章节锚点。日志为 `dispatch-main-{fmt,brand}.log` 和 `{docs,browser,scope}-dispatch-main.log`。

Rust 1.99.0 通过 `cargo test --locked --offline -p openrust-framework --no-default-features --test typed_queue_job -- borrowed_dispatch_captures_route_payload_and_call_site_before_polling scheduled_typed_jobs_use_fresh_ids_and_the_selected_queue typed_dispatch_only_publishes_surviving_savepoints_to_an_independent_worker typed_queue_fake_preserves_models_and_transaction_boundary typed_batch_dispatches_callbacks_and_waits_for_commit worker_checks_the_dispatch_clock_at_the_retry_deadline_and_after_rollback typed_chain_waits_for_chained_batches typed_chained_batches_inherit_routing_without_leaking_overrides typed_jobs_restore_models_in_an_independent_worker typed_job_dispatches_through_the_actual_http_queue`，10 项均执行。稳定版 1.100.0 的 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。见 `dispatch-main.log`、`dispatch-main-clippy.log`。首次复现的连接差异见 `dispatch-borrowed-red.log`。编译过程中发现批次元组约束和闭包捕获位置的生命周期错误，分别按固定版调用方式和显式 move 修正。

经 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py` 每次新建临时库，显式将对应测试 URL 传给 `TEST_TYPED_JOB_URL`，逐项以同一二进制 `--exact` 执行保存点、QueueFake、批次回调、重试时钟、链中批次、独立 Worker 模型恢复六项。MySQL 8.4.13 和 PostgreSQL 18.7 各 6 项通过，标签容器已回收。见 `dispatch-{mysql,postgres}-main.log`。

三库均确认未知目标在单条和批量派发时立即报错。保存点内同步写入立即可见，回滚后消失。普通、借用、批量、批次和链首批次随该层回滚，另一保存点释放后仍无任务。最外层提交后独立 Worker 只写入 outer、first、second 各一次，队列及失败表均为空。另验已提交的写入在同步连接的提交后回调失败时保留，返回 `DatabaseError::AfterCommit`。本次为 Windows x64 定向验收，最终候选及跨平台验收仍开放。

**LR-03 接续。** 独立消费者在 `db::transaction(async |_| { job.dispatch().await?; Ok(()) })` 的问号处编译失败（E0277，`dispatch-probe.log`）。[固定版事务入口](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db.rs#L516-L550) 允许传播应用错误，本仓回调限定 DatabaseResult。上面的运行时测试使用显式断言，未覆盖此签名。需核对默认事务与重试回调、缓存及模板查询调用方，保留数据库错误分类、回滚和已提交状态。

后续已修复上述 E0277。默认事务直接传播 `dispatch().await?` 的独立编译与三库消费者通过，底层连接继续使用 DatabaseResult。见[默认事务的应用错误](../02-04/README.md#2026-12-19-默认事务的应用错误)。

### 队列启动配置与重复注册

基线 `6e2afef4a`。按固定版 [validate](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue.rs#L589-L618)、[重复名称测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/job.rs#L401-L446) 与 [表名边界](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/db/identifier.rs#L80-L103) 调整。公开 `queue::validate` 参数由 `&dyn Repository` 改为 `&config::queue::Queue`，返回值不变。源码内原调用方只有 QueueServiceProvider。直接调用者改传类型化配置，默认连接必须显式存在。保留应用仓储未配置时的隐式 sync 和自定义驱动，内部检查复用表名与任务、回调各自的重名规则。Provider 注册前检查后仍须覆盖最终启动回调修改的配置。无持久化格式变化。

Windows x64，Rust/Cargo 1.99.0，锁文件 SHA-256 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`。在守卫 `rel-win-flow-86f9` 的隔离快照中运行以下命令，均从仓库根通过 `py -3 -B tests/build_guard.py --workflow rel-win-flow-86f9 --` 调用，在 Cargo 子命令后传 `--manifest-path <快照>/Cargo.toml`。

- `cargo test --locked --offline -p openrust-framework --no-default-features --no-fail-fast --test queue_boot --test queue_duplicate_jobs --test queue_duplicate_callbacks --test queue_sizes --test alignment_services` 通过 26 项。类型化函数指针、合法与非法表名、隐式 sync、任务和回调同名但分属不同注册表均已验。两个独立二进制制造静态重名，分别检查类型名与改名提示。12 种错误配置分别在 booting 和 booted_sync 写入，HTTP 内核拒绝启动，Artisan list 与 queue:work --once 退出 1 且报告原因。SQLite 的 main.jobs 经过迁移、回环 HTTP、queue:monitor 和独立 Worker 两次领取及过期租约保护。
- `cargo test --locked --offline -p openrust-framework --no-default-features --test queues -- queue_driver_validation_follows_provider_registration_and_is_scoped_to_the_app custom_queue_connections_resolve_per_application_and_dispatch_over_http --exact` 通过 2 项，过滤 5 项。初次自定义驱动夹具直接返回 sync，被连接名校验拒绝。改为复用具名 ExtensionQueue，确认 booted 注册有效，启动未连接，首次派发只建一次连接并执行一次。覆盖另一应用缺少驱动与 HTTP 自定义派发。
- 守卫检测到 32 GB 停线，三条在途命令均退出 75。安全退出后持锁清理 12 个构建目录、192 个测试输出和 2 个文档目录，保留锁文件。实测 44.76 GB（41.69 GiB）至 101.83 GB（94.84 GiB），释放 57.07 GB（53.15 GiB）。核对隔离源码与锁文件后重跑中断命令。日志见 `target/tmp/rel-win-flow-86f9/` 的 `qb-*`、`docs-qb-*` 及守卫事件记录。

- 三语队列与升级说明已同步。守卫执行 `npm --prefix docs run build`（4 项测试、每语 118 章及 120 个 Markdown 文件），Vite 提示部分分块大于 500 kB。Edge 执行 `node docs/tests/check_browser.mjs` 与 `node docs/tests/check_scope.mjs`，根路径和 /docs/ 共 12 组浏览器场景、每路径 6,828 个章节锚点通过。品牌检查 65 行保留项通过。稳定版按 Cargo metadata 和 edition 分批 rustfmt --check，41 个成员、866 个入口通过。

- Rust 1.100.0 执行 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。相邻测试初次失败及修复后两种功能组合的实测见[调度与 S3 回归](README.md#windows-调度与-s3-开关回归)，对应提交 `e57650ad6`。以上为本机定向证据，未验托管服务与最终候选制品。

### 类型化超时与嵌套批次恢复

对照固定框架 7837d40d8 的 queue/dispatch.rs、sqs.rs 和 job.rs。PendingDispatch 新增 deduplication_id，原 with_deduplication_id 委托新方法，沿用 FIFO 请求构造。普通队列忽略去重 ID。Worker 终态失败时将生效的 timeout 传入类型化 failed 和直接任务链 catch，公开 queue::JobTimedOut::after()。保留原始 QueueError::Timeout 与独立的 events::JobTimedOut。

对照固定版 worker.rs 和 batch.rs，终态超时在成员结算时转换为类型化错误。批次回调和子批次续跑记录通过可选 failure_timeout 持久化实际时限，恢复时重建 JobTimedOut，普通失败仍沿用原错误处理。使用既有 JSON 字段，不新增迁移。

2026-12-19，`bb6c3f8be`，Windows x64、Rust 1.99.0、锁文件同上。复核固定版 [Worker 超时](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/worker.rs#L227) 和 [批次回调](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/batch.rs#L809)。本批补真实消费者，三语 queues.md 已说明类型化错误与续行恢复，未改公开用法。

- `typed_worker_timeout_only_reaches_failure_hooks_after_the_last_attempt` 用 Artisan queue:work --once --timeout=1 执行两次。首次仅保留重试，第二次才写一条失败记录，任务 failed 和链 catch 各收到一次 1 秒的 JobTimedOut，链尾未执行。
- `typed_nested_batch_preserves_timeout_after_worker_exit` 用任务声明的 150 毫秒覆盖 Worker 时限。子批次 catch 核对类型及实际时限，独立 Worker 在 finally 退出 77。保留原始领取记录，等待 31 秒跨过 30 秒租约。恢复后父批次 catch 仍取得 150 毫秒，已确认的回调未重复，未确认的 finally 重试一次。核对失败表、队列、批次状态及续行清理。
- 通过构建守卫在隔离快照执行 `cargo test --locked --offline -p openrust-framework --no-default-features --features s3 --test typed_queue_job -- --exact typed_worker_timeout_only_reaches_failure_hooks_after_the_last_attempt typed_nested_batch_preserves_timeout_after_worker_exit typed_nested_batch_resumes_terminal_continuation_after_worker_exit typed_nested_batch_resumes_failed_continuation_after_worker_exit typed_nested_batch_resumes_cancelled_continuation_after_worker_exit`。复用已构建的 S3 组合，队列只使用数据库。SQLite 5 项通过，过滤 59 项。另经 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 分别将夹具 URL 映射为 TEST_TYPED_JOB_URL，逐项使用全新实例运行同一二进制的两条超时用例，MySQL 8.4.13、PostgreSQL 18.7 各 2 项通过，未遗留批次容器。日志 `qt-all.log`、`dispatch-{mysql,postgres}-timeout-final.log`。
- Rust 1.100.0 工作区分批格式检查、`cargo clippy --workspace --all-targets --locked -- -D warnings` 和品牌检查通过。本次未覆盖硬超时隔离执行、SQS 请求和最终候选制品。

### 类型化任务硬超时与重启

2026-12-19，Windows x64，`9d4147594`，Rust/Cargo 1.99.0，锁文件同上。复用 tests/queue_hard_timeout.rs 独立进程和三语 queues.md 已说明的 `JobOptions::hard_timeout`。在专用进程内写入 PID 后阻塞 7 秒，任务时限 2 秒，覆盖 Artisan --timeout=5。类型化 failed 回调在另一进程取得 `queue::JobTimedOut`，`after()` 为 2 秒。回调和超时事件均核对执行进程已回收，未写完成标记。Worker JSON 原因为 timed_out，退出码 124。按 UUID 查到一条超时失败记录，重启 --once 退出 0、无任务、无新增失败。

- 通过 `py -3 -B tests/build_guard.py --workflow rel-win-flow-86f9 --` 在隔离快照设置 `TEST_TYPED_TIMEOUT_ONLY=1`、`TEST_WORKER_BACKEND=sqlite`，运行 `cargo test --locked --offline -p openrust --features redis --test queue_hard_timeout`，通过。另使用同一二进制、SQLite 和 `TEST_OUTCOMES_ONLY=1` 单独复验普通及隔离 Worker 的删除和防抖结果，退出 0。
- 同一二进制逐库使用 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py`，分别传入 `mysql` 和 `pgsql`，将隔离 URL 传给 TEST_WORKER_MYSQL_URL 或 TEST_WORKER_POSTGRES_URL。MySQL 8.4.13、PostgreSQL 18.7 均通过。专属 tmpfs Redis 8.12.0 核对 PING 和 INFO server，后端 `redis` 通过 TEST_REDIS_PORT 使用独立回环端口、SQLite 存储失败记录。重启后 SCAN 为空，临时容器均已回收。
- Rust 1.100.0 执行工作区全目标严格 Clippy 及 `cargo clippy --locked --offline -p openrust --features redis --test queue_hard_timeout -- -D warnings`，分批格式检查和品牌检查通过。日志在 `target/tmp/rel-win-flow-86f9/hard-*.log`。本批仅验 Windows x64 的指定场景，未代替其他平台、跨主机和最终制品复验。

### SQS 类型化派发

2026-12-19，Windows x64，基线 `5d17baaa5`，锁文件同上。按固定版 [PendingDispatch](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/dispatch.rs#L107-L128) 与 [SQS 请求](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/queue/src/queue/sqs.rs#L189-L220) 复核现有三语 queues.md 的分组与去重示例。通过公开 `queue::dispatch` 显式选择连接和队列。复用 cloud 测试的回环端点，由 aws-sdk-sqs 1.123.0 发送实际 HTTP 请求。FIFO 的两次派发保留相同业务 ID，未指定时生成两个不同的 ID，显式空值沿用本地内容去重设置。标准队列保留分组并省略去重字段，FIFO 延迟请求失败且未多发。

守卫 `rel-win-flow-86f9` 隔离快照执行 Rust 1.99.0 `cargo test --locked --offline -p openrust-framework --no-default-features --features sqs --test cloud`，8 项通过，包含部分拒绝的批量发送。Rust 1.100.0 同一功能组合 `cargo clippy --test cloud` 加 `-D warnings`、工作区全目标严格 Clippy、分批格式和品牌检查通过。日志 `sqs-typed*.log`、`hard-sqs-workspace.log`。未连接 AWS，不据此判定托管队列去重窗口或 Unix 代理已验。
