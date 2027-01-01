# LR-04 持久化工作流契约

## 模型事件替身与独立 Worker 缺行恢复 {#rel-v01-model-fake-commits}

对照固定框架的[模型生命周期](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/database/src/model/lifecycle.rs#L377)和[提交时记录替身](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/events/src/event/mod.rs#L494)。`typed_queue_job::model_events_without_listeners_record_only_committed_changes` 没有注册模型监听器。外层创建后内层更新、删除并回滚，提交前替身无记录，外层提交后仅一次 Created。原值更新和 `without_events` 都没有 Updated，静默写入从数据库回读确认。普通更新只记录 name 列，删除快照保留原主键。

`queue_worker::declared_model_updates_dispatch_through_http_and_independent_worker` 另走 HTTP、显式事务派发和独立 `queue:work`。提交后按连接和主键重新加载，更新载荷只列列名。损坏的模型标识首轮即失败。缺行时按策略分别得到 `missing_models` 和 `failed`，未重复写入回执。

2027-01-01，Windows x64，Rust 1.99.0。SQLite、MySQL 8.4.13、PostgreSQL 18.7 上述两项均通过，MySQL 与 PostgreSQL 的异常预算、批次链单次结算也通过。默认 `queue_worker` 通过 9 项，另以 Redis 8.12.0 实测跨传输嵌套批次及进程退出后恢复链，共 2 项。其他 Redis 队列时间精度用例独立跟踪。守卫 `rel-v01-api`，见 `target/tmp/lr06-view/` 的 `model-sqlite.log`、`second-worker.log`、`six-typedmodels.log`、`six-{mysql,postgres}-{queue_worker,typed_queue_job}.log`、`six-redis.log` 及 `six-build.log`。同一模型回归源码的检查见 `typed-sched-final.log` 的严格 Clippy 和 `six-final.log` 的格式阶段。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 持久化工作流的默认应用与独立 Worker {#rel-v01-jan-workflow-consumers}

2027-01-01，Windows x64、Rust 1.99.0。基于 `1375e96de` 加本批回归，复核[固定版工作流示例](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/workflows.md#resume-urls)和[恢复测试](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/workflows.rs#L140)。本仓测试使用 `openrust::workflow` 和 Artisan 入口。守卫 `rel-v01-api` 执行 `cargo test --locked --offline -p openrust-framework --test workflow_store -- --nocapture`，37 项通过。两个独立 Worker 和追踪子进程入口由父测试调用。记录在 `target/tmp/lr06-view/second-workflow.log`。

- 内存及 SQLite 验证签名链接恢复等待中的运行、令牌改派后不会恢复另一运行、HTTP 取消，以及替身只记录已提交启动。队列模型可重载，替身保留快照。
- Artisan 验证列表筛选、查看、缺失编号、按名称及数量取消、归档与清理。恢复预演不产生写入，实际扫描处理已到期的运行。
- 独立进程验证存储异常后重试、租约未能释放时的到期接管、进程中断、唤醒确认丢失及重复通知。已完成步骤不会重复产生副作用。此处没有把单机多进程计作跨物理主机。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 事件判断时机与队列连接的提交策略 {#rel-v01-queued-dispatch-commit}

2027-01-01，Windows x64 MSVC、Rust 1.99.0。以 `1375e96de` 为基线，沿用[固定框架](../../plans/laravel-rebuild-baseline.md)及 `7837d40d8` 的 `events/src/event/mod.rs` 和 `queued.rs` 对照记录。核对 `event::invoke_listener` → `push` → 数据库队列，保留事件与连接分别决定判断和写入时机的契约。复查 `e67594d1` 的 `crates/events/src/event/mod.rs:486–510`、`event/queued.rs:212–224` 和 `docs/events.md` 的示例，确认事件级标记决定同步派发时的监听器等待策略。

新增 `typed_event_at_dispatch_checks_the_listener_before_queue_commit`。通过属性宏发现监听器，事件声明 `at_dispatch`，队列连接设置 `after_commit=true`。判断回调确认活动事务，在独占应用目录创建仅允许写一次的标记。事务中查任务表为空，回滚后仍为零，提交后为一。独立 `queue:work --once` 消费后任务表清空，记录表仅有提交对应的一行。

`cargo test --locked --offline -p openrust-framework --test typed_queue_job` 定向执行。SQLite 使用独立文件，MySQL 8.4.13 与 PostgreSQL 18.7 通过项目夹具映射 `TEST_TYPED_JOB_URL`，每个用例独占实例。三库还分别通过已编译的测试程序执行 `typed_event_queued_macro_discovers_and_runs_in_independent_worker`、`typed_event_queued_macro_hooks_use_actual_worker`、`typed_event_listener_uses_queueable_models_and_actual_worker`、`typed_dispatch_only_publishes_surviving_savepoints_to_an_independent_worker`。普通事件在回滚后不投递，提交后重载最新模型。成功、跳过、异常钩子与失败表核对，嵌套保存点只投递保留的任务。

守卫 `rel-v01-api`，隔离日志在 `target/tmp/lr06-view/`。同一测试源码另以已构建的默认框架库运行，`current-typed-full.log` 实测 64 项，1 项独立 Worker 子入口由父测试执行，2 项 Redis 跨传输用例未计入。外库定向记录见 `early-mysql*.log`、`early-postgres*.log`、`second-{mysql,postgres}-typed_queue_job.log`。本项仅覆盖数据库队列和文件缓存。

正式 Cargo 默认回归 `second-six.log` 中 `typed_queue_job` 64 项通过，两个需要 Redis 的用例明确过滤，一个独立 Worker 入口由父测试调用。`typed_job_debounce_keeps_latest_per_key` 增加大写无连字符 UUID 和不可解析标识，在现有任务替换、回滚、拒绝入队、缓存损坏场景中启动独立 Worker。检查 11 条实际业务记录，每个新增键只落一条。搜索同步的另一套失败策略由 LR-03 分开核销。

[复验环境与全仓检查](../00-02/lr-02-http-testing.md#rel-v01-jan-windows-gate)

## 工作流配置段的输入形状 {#workflow-config-object}

2026-12-27 从 `63cad8482` 接续。固定 Laravel Rust 将默认名称与具名存储组织在同一个 `Workflow` 配置段。OpenRust 基线在 `booted` 把整段配置改成空数组后仍成功启动，Serde 使用了缺省字段。应用启动和惰性解析具名存储现在共用类型化配置读取，只接受对象。错误描述包含 `workflow` 配置段名称。旧版复现日志为 `target/tmp/artisan-db-sqlsrv/workflow-config-shape-baseline.log`。 [固定配置定义](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/core/src/config/workflow.rs#L6-L36)

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --no-default-features --test workflow_config --test workflow_store`。配置 8 项和存储 37 项通过，两项子进程入口由父测试运行。覆盖空数组、位置参数数组、Worker 启动失败及实际 HTTP 请求中惰性加载失败。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各复用同一制品通过定时唤醒确认丢失回归。框架库与两个测试目标严格 Clippy、范围格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/workflow-config-shape-{final,databases}.log`。

## 校验服务注册器提供的最终存储配置 {#registrar-final-workflow-config}

2026-12-27 从 `e1d888c21` 接续。固定 Laravel Rust 由服务注册器登记工厂，存储在消费者首次使用时建立。OpenRust 原先在服务注册阶段直接校验程序提供的工作流配置。真实 HTTP 基线以 `LifecycleFailed` 拒绝临时默认存储，应用的 `booted` 回调无法修正它。现在服务注册器保存具名配置和进程内参数，由已有的启动校验读取 `booted` 完成后的配置及已注册工厂。单独调用 `Drivers::register` 仍可立即校验传入配置。 [固定工作流驱动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/workflows.md#L1075-L1105) · [固定应用启动](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/lifecycle.md#booting)

回归中 HTTP 与 `workflow:list --json` 实际解析修正后的自定义存储，工厂读到原进程内参数。无效配置仍以 `BootstrapError::Workflow` 拒绝启动，`queue:work --once --sleep=0` 退出 1 并报告 `workflow.default`。旧版复现日志为 `target/tmp/artisan-db-sqlsrv/workflow-registrar-baseline.log`。

Windows x64、Rust 1.99.0，经 `artisan-db-sqlsrv` 执行 `cargo +1.99.0 test --locked --offline -p openrust-framework --no-default-features --test workflow_config --test workflow_store`，配置 7 项及工作流存储 37 项通过，两项子进程夹具由父测试调用。隔离 MySQL 8.4.13 和 PostgreSQL 18.7 复用该套件各通过 `acknowledgement::recovery_after_a_lost_wakeup_acknowledgement_consumes_duplicate_notifications`，实际 Artisan 与独立 Worker 核对定时通知的重新投递和去重。框架库及两个目标严格 Clippy、范围格式、三语正文和差异检查通过。通过日志为 `target/tmp/artisan-db-sqlsrv/workflow-registrar-{final,databases}.log`。

<a id="workflow-wakeup-acknowledgement"></a>
## 定时唤醒写入后丢失确认

2026-12-22 从 `0445beef8` 接续，比对[固定版恢复命令](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/workflows.md#L814-L839)及[挂起和成功结算顺序](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/advance.rs#L138-L173)。主线的 `workflow:recover` 从已到期的持久运行状态补派，队列确认不明确时可能出现同排期的多条通知。沿用主线的预演、排期保护和终态拒绝，增加实际消费者验收。

- `workflow_store` 新用例通过公开队列驱动工厂注册适配器。首次 `queue:work` 在实际数据库队列写入定时通知后收到连接中断错误，报告 `released_after_exception` 并保留原任务。预演在到期前为空，到期时列出运行且不写队列。实际 `workflow:recover` 补派一条携带相同运行 ID、相同排期及不同消息 UUID 的通知。
- 独立 Artisan Worker 完成工作流，保留休眠步骤原开始时间和排期并写入完成时间。其余两个独立 Worker 消费旧任务与重复通知，核对运行结果、完成时间及日志条目保持一致。队列、失败表和恢复预演最终为空，数据库迁移成功回滚。
- WSL2 Ubuntu 24.04，Rust 1.99.0，源码 `70dfec11b` 叠加本批测试，锁文件 SHA-256 `55dc8f4d4458fcb3cc060c1f285272ca47b98d3735bcc62c65ab3711dc373ab7`。在守卫下运行 `cargo test --locked -p openrust-framework --no-default-features --test workflow_store acknowledgement::recovery_after_a_lost_wakeup_acknowledgement_consumes_duplicate_notifications -- --exact --nocapture`，SQLite 通过（4.13 秒）。同一制品经 `scripts/fixtures/mysql_acceptance.py` 与 `scripts/fixtures/postgres_acceptance.py` 复验 MySQL 8.4.13（3.89 秒）和 PostgreSQL 18.7（4.28 秒）。
- 对照复测发现，旧通知可先于有效唤醒被领取，`jobs.available_at` 会向上取整到秒。夹具在实际入库时间到期后启动独立进程，并在每次领取后检查正确的中间或终态。实际外部消息服务与跨主机仍按交付组合验收。
- 关闭默认特性的 `workflow_store` 通过严格 Clippy，Cargo 发现 39 项。完整运行通过 37 项，标记为忽略的 2 个子进程入口由其父用例实际调用。交付源码与三库使用的测试源码逐字节一致。
- 同一快照经守卫 `--final-checks` 通过全仓格式（72.36 秒）及严格 Clippy（876.47 秒）。三库夹具容器已回收。品牌报告对照基线仍为 24 条，本批新增 0 条。

日志位于 `target/tmp/t93l/project-workflow-*.log`。

## 租约释放失败与新排期丢失投递

2026-12-19 从 `ded38ed2e` 接续，Windows x64，沿用下节锁文件与 Rust 1.99.0 隔离快照。固定版 [存储故障与挂起](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/advance.rs#L138-L174) 和 [恢复扫描](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/workflows.md#L829-L839) 区分推进阶段失败与保存后未送达。本仓 `advance_job`、`claim_for` 与 `workflow:recover` 已覆盖两种恢复路径，保留原实现及旧通知的改期保护。补充公开入口回归和三语操作说明。

- `workflow_reclaims_after_store_outage_prevents_lease_release` 通过独立 Worker 写完第一步，再于第二步临时改名隔离库的运行表，阻断写入和租约释放。恢复表后运行仍为 Running。租约到期前，恢复预演为空；第二个 Worker 领取重试后生成新消息 UUID，保留原运行 ID 和唤醒时间，步骤日志不变。等待 60 秒后预演只返回该 ID，不改变队列，第三个进程接管并返回 42。首步骤仍为原进程记录的 41，重新执行该步会得到 99。
- `workflow_recover_requeues_only_due_runs_after_wakeup_dispatch_fails` 在启动后用同步 `JobQueueing` 监听器拒绝首次后续投递。Worker 报告 `released_after_exception`，数据库已保存新排期。退避后旧任务携带原 UUID 与排期，不能覆盖新排期。冻结应用时钟并推进到到期前一秒，预演为空，到期时仅列出该运行。执行 `workflow:recover` 补发一条携带新排期的任务，Worker 执行后返回 42。两项均复查预演、队列表和失败表为空，回滚迁移成功。拒绝路径模拟写前错误，未模拟外部服务写后响应丢失。
- 构建守卫 `rel-win-flow-86f9` 下执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store -- --nocapture`，默认套件 36 项通过，两个独立进程入口由父测试启动。日志为 `target/tmp/rel-win-flow-86f9/wf-recovery-store.log`。Rust 1.100.0 工作区严格 Clippy、分组 rustfmt（41 个成员、866 个目标）、品牌检查通过。见 `wf-recovery-clippy.log`、`wf-recovery-fmt.log` 和 `wf-recovery-brand.log`。
- 使用 `tests/mysql_acceptance.py` 和 `tests/postgres_acceptance.py`，把独占地址映射到 `TEST_WORKFLOW_WORKER_URL`，对同一程序逐个运行 `--exact <用例> --nocapture`。MySQL 8.4.13 和 PostgreSQL 18.7 各 4 项通过，包含以上两项、上一批等待表故障以及 `database_workflow_is_advanced_by_artisan_worker` 的强杀和双 Worker 接管。见 `dispatch-mysql-wf-recovery.log`、`dispatch-postgres-wf-recovery.log`。临时容器已回收，未验跨主机和最终制品。
- 三语文档补充释放租约失败和新排期丢失投递的恢复条件。`npm.cmd --prefix docs run build`、Edge `check_browser.mjs` 共 12 组及 `check_scope.mjs` 的 `/` 与 `/docs/` 各 6,828 个章节锚点通过。见 `docs-wf-recovery.log`、`browser-wf-recovery.log` 和 `scope-wf-recovery.log`。

## 定时推进在领取后发生存储故障

从已推送的 `8fb853087` 接续。[固定版推进逻辑](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/advance.rs#L138-L145) 在存储报错时释放租约，让队列重试原任务。[工作流执行说明](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/docs/workflows.md#L65-L66) 要求重放已存步骤。本仓额外用 `Store::claim_for` 比对排期，防止改期前的通知误领。核对 `Ending::Store` 释放后的重试是否仍能通过排期检查。保留存储与队列公开接口、任务载荷、主动改期及取消保护。

2026-12-19 Windows x64，独立快照，Rust 1.99.0，Cargo.lock SHA-256 `e119aa14cdd4361a004da2f48b11dca1239fbd91a36ea76d3d4d25b2d8659167`。在仓库根通过 `py -3 -B tests/build_guard.py --workflow rel-win-flow-86f9 --` 和快照清单运行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store`，日志位于 `target/tmp/rel-win-flow-86f9/`。

- 以 `scheduled_workflow_retries_after_losing_wait_storage_during_replay -- --exact --nocapture` 复现。迁移隔离数据库后临时改名 `workflow_waits`，`queue:work --once --json` 返回 `released_after_exception`，计算步骤已保存，等待步骤未完成。修复前 SQLite 将唤醒时间从 `11:27:21.8965109Z` 改写为 `11:27:21.9962031Z`。恢复表后，独立 Worker 将原任务作为过期通知删除，队列为空，`waiting_for` 仍查不到等待者。见 `wakeup-before.log`。
- 修复仅在成功释放租约时保留定时通知原有的到期时间。即时通知仍使用当前时间。三库均在队列真实退避后由独立进程恢复等待，未提前执行扫描或修改队列时间。随后通过 `workflow::resume` 及 `workflow:recover` 产生两次唤醒。第一次得到结果 42，计算步骤与故障前的完整记录相同，第二次消费后两条日志不变，队列与失败表清空，迁移回滚成功。外部副作用发生后若结果没有持久化，业务仍需防重。
- 默认套件 34 项通过，两个独立进程入口由父测试启动。见 `wakeup-fixed.log`、`wakeup-store.log`。MySQL 8.4.13 和 PostgreSQL 18.7 由 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 分别提供独占服务，将连接映射到 `TEST_WORKFLOW_WORKER_URL`，逐项执行同一测试程序的 `--exact` 用例。见 `dispatch-mysql-wakeup.log` 和 `dispatch-postgres-wakeup.log`。
- 两库各 5 项通过。除新增用例外，`workflow_worker_reschedules_an_early_wakeup`、`database_workflow_lease_and_wakeup_boundaries`、`workflow_worker_retries_store_errors_but_reports_a_settled_failure_once` 和 `database_workflow_is_advanced_by_artisan_worker` 复验提前投递、主动改期、取消、失败结算、旧租约失效和进程中断后双 Worker 接管。隔离容器已回收。此处未验证跨主机、故障期间无法释放租约、第三方驱动和最终制品。
- Rust 1.100.0 的工作区 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过，按锁定 metadata 的 edition 分组执行 rustfmt 检查，41 个成员、866 个目标通过。品牌工具保留 65 行来源、许可与外部契约。见 `wakeup-clippy.log`、`wakeup-fmt.log`、`wakeup-brand.log`。
- `npm.cmd --prefix docs run build` 通过。Edge 的 `check_browser.mjs` 桌面与移动端共 12 组通过，`check_scope.mjs` 在 `/` 和 `/docs/` 各通过 6,828 个章节锚点。见 `docs-wakeup.log`、`browser-wakeup.log`、`scope-wakeup.log`。

## 清理后复用运行编号的租约隔离

2026-12-19，Windows x64 MSVC，基于 `86f9d8640` 的独立 Git 归档。对照 [v0.3.0 的 Store 契约](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/store.rs#L325-L347)、[内存实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/store/memory.rs#L120-L137)和[数据库实现](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/workflow/src/workflow/store/database.rs#L367)。内存实现的逐记录计数器在重建记录时从头计数。公开消费者 `pruned_workflow_lease_cannot_mutate_a_recreated_run` 先取消并清理运行，再以原 ID 重建并领取，修复前旧持有者成功写入步骤。内存存储改用已有的 `Lease::generate()` 后旧令牌写入、续租与结算均被拒绝，新租约可以写入和完成。令牌按不透明值传递，接口及数据库结构不变。

使用 `tests/build_guard.py`，Rust 1.99.0，锁文件 SHA-256 为 `8fa3308e3daac88c220b9c669fa03faa45f1d58f73acad7957030092bdc50de3`。沿用 Windows 验收的 `CARGO_PROFILE_DEV_DEBUG=0`、`CARGO_PROFILE_TEST_DEBUG=0`，控制调试符号占用。

- `cargo test --offline --locked -p openrust-framework --test workflow_store --test workflow_tables --test workflow_config -- --skip workflow_tables_on_mysql --skip workflow_tables_on_postgres` 分别通过 33、1、4 项。两个独立进程夹具由父用例调用。默认使用内存与内置 SQLite 3.54.1。
- `tests/mysql_acceptance.py` 与 `tests/postgres_acceptance.py` 分别提供隔离 MySQL 8.4.13、PostgreSQL 18.7。将夹具 URL 映射到 `TEST_WORKFLOW_WORKER_URL` 和对应的 `TEST_WORKFLOW_{MYSQL,POSTGRES}_URL`，指定相应 `REQUIRE_WORKFLOW_{MYSQL,POSTGRES}=1`。对同一批测试程序逐项传 `--exact`，各通过 9 项。包括各库的建表用例、租约与改期、补偿重试、定义版本、终态归档、分页恢复、存储异常结算、提前唤醒和独立 Worker 接管。批次容器均已回收。
- 三库的 `database_workflow_is_advanced_by_artisan_worker` 均在首步骤持久化后强制终止子进程，过期前领取返回 Held，等待 61 秒后执行 `workflow:recover` 并发启动两个 Worker。输出为 42，日志恰有两步，回滚迁移成功。跨主机与最终制品仍待验。
- 三语队列文档通过内容检查和站点构建，Edge 在 `/` 与 `/docs/` 各通过 6 组桌面及移动检查和 6819 个导航章节锚点检查。稳定版 Rust 1.100.0 整仓 `cargo fmt` 触及 Windows 命令行长度限制，按锁定元数据和 edition 分批运行 `rustfmt --check`，42 个成员的 863 个目标入口通过。

- 稳定版 Rust 1.100.0 的 `cargo clippy --workspace --all-targets --locked -- -D warnings` 通过。

日志位于 `target/tmp/rel-win-flow-86f9/`，见 `red.log`、`fixed.log`、`mysql-fixed.log`、`postgres-fixed.log`、`fmt-batches.log`、`clippy.log`、`docs-build.log`、`browser.log`、`scope.log`。

## 2026-12-18 租约、改期与故障结算

补验 `workflow_worker_retries_store_errors_but_reports_a_settled_failure_once`：三库分别将第二个失败工作流的推进任务放入批次链首，Worker 输出 `failed`，两次独立业务失败合计报告两次。批次失败数为一，已取消并结束，链尾未入队，`jobs` 和 `failed_jobs` 均为空。默认 `workflow_store` 另通过 27 项，两个独立进程夹具由父用例启动；`workflow_config` 4 项、`workflow_tables` 3 项通过。

在 MySQL 8.4.13 默认排序规则下复现大小写变体可以续租。`DatabaseStore::holding` 取写锁和回读均使用 `where_exact_text`，取锁不再写回外部令牌。唯一启动键冲突时逐字核对原值，大小写或尾空格不同的键不能取得另一运行的 ID。

macOS arm64、Rust 1.100.0，SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别运行 `nonzero_lease_is_available_at_the_exact_nanosecond` 和 `workflow_store` 的 `lease_and_wakeup_boundaries`、`workflow_worker_retries_store_errors`。临时表中的 125 毫秒租约在到期前 1 纳秒不可领，到期及之后可领。内存及三库均验证旧排期与新排期竞争、令牌变体、到期接管和唯一键隔离。改名运行表后执行 `queue:work --once --json`，确认异常释放；恢复后业务失败仅报告一次，清空任务且不重复写失败表。

## 2026-12-18 原生进程与工厂读取

macOS、Rust 1.100.0，`openrust-framework --test processes` 33 项通过，独立日志夹具由父测试运行。`Process::run` 同时收齐标准输出和标准错误各 1 MiB，`quietly().on_output().start()` 仍逐块交付同样的字节总量，最终结果不保留正文。重复读取工厂的增量输出不重放，完整错误流可继续读取。同期复验总超时的部分结果、管道继承、取消和超时终止进程组、后台进程存活及日志脱敏。

macOS 的 `sigaddset` 未拒绝编号 0，原生 `RunningProcess::signal` 现在显式拒绝非正编号，正常 `SIGUSR1` 仍可送达。日志断言在全量并行用例中曾漏录事件，改为由独立测试进程捕获，避免同进程的其他测试共享 tracing 注册表。

## 2026-12-18 签名恢复、冻结时钟和持久上下文

macOS、Rust 1.100.0。内存与 SQLite 的 `workflow_signed_resume_link` 两项通过。隔离 MySQL 8.4.13、PostgreSQL 18.7 各运行 `database_workflow_signed_resume_links` 和 `database_workflow_is_advanced_by_artisan_worker`，各两项通过。HTTP 签名恢复覆盖 GET、POST、自定义响应、类型错误、参数篡改、重复签名、禁止 HEAD、终态重投；冻结时钟恰好到期仍可校验，下一秒返回 403。数据库场景从顶层 `workflow::DatabaseStore` 独立读回 HTTP 恢复后的结果。

完整数据库 Worker 消费者核对启动请求的公开及隐藏上下文、恢复请求字段隔离、事务提交与回滚、扫描后改期、真实租约过期后的两个独立 Worker 竞争、步骤重放及回滚迁移。SQLite 的该独立 Worker 用例已在同批基线的 `workflow_store` 全量中执行。

`workflow_worker_reschedules_an_early_wakeup` 在三库各通过 1 项。覆盖提前送达的延迟启动与睡眠、旧排期重试晚到、改期和取消后不推进。新增场景在已有等待步骤的运行上发放零租期，恢复值派发即时通知；真实 Artisan `queue:work` 在无恢复扫描时接管运行，沿用既有日志步骤完成，未新增失败记录。SQLite 全量 `workflow_store` 共 26 项通过，2 项为独立夹具。

## 2026-12-18 零租期、续租和溢出

`openrust-framework --test workflow_store workflow_lease_and_wakeup_boundaries` 在 macOS、Rust 1.100.0 下通过 SQLite 和内存两项；另在隔离 MySQL 8.4.13、PostgreSQL 18.7 各通过数据库一项。过长租期拒绝后运行仍待领取；零租期立即被恢复扫描发现，两个并发领取仅一方获胜。过期持有者无法续租，当前持有者的溢出续租不缩短现有租期。续租到零后可再次接管，旧令牌不能提交结果，新令牌可提交一次。数据库专项冻结应用时钟，租约仍按实际系统时间变化。未单独控制系统时钟到同秒相差一纳秒的租约边界。

同组测试把待唤醒运行延后 1 纳秒，两个排期处在同一秒内。三库与内存均在到期前不扫描、恰好到期时可扫描；旧通知返回 `Superseded`，新通知能领取并回放含完整纳秒时间的休眠步骤，终态退出恢复清单。验收使用正式 Artisan 迁移，独立 Worker 的提前投递和重复通知仍由相应用例核对。

## 2026-12-18 管理器构造与驱动解析

macOS、Rust 1.100.0，`openrust-framework --test workflow_store -- named_store_is_resolved standalone_workflow_managers` 两项通过。独立 `Manager::new` 无需应用引导，两个同名存储使用各自的运行时参数和实例；未注册驱动在验证配置时拒绝，驱动名忽略大小写，后登记的工厂覆盖同名工厂。应用启动不构造驱动；首次失败后重新解析，默认名称与显式名称并发请求共享唯一成功实例。HTTP 写入、另一个 HTTP 请求和 `workflow:list --json` 读取同一记录，另一具名存储保持为空。工作区严格 Clippy 通过。

## 2026-12-18 恢复令牌换主与排序规则

macOS、Rust 1.100.0。`openrust-framework --test workflow_store database_resume_does_not_follow_a_reassigned_token` 在 SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 项。查询监听器把旧投递停在首次读出令牌与开启事务之间，另一独立连接取消旧运行并将同名令牌分配给新运行。旧投递返回 `NotFound`，新收件箱仍在等第一个值，随后接收正确的新值。MySQL 夹具明确指定 `utf8mb4_unicode_ci`，数据库认为大小写和尾部空格变体相等，但工作流拒绝查找与投递，冲突声明回滚，不留下新运行。SQLite 与 PostgreSQL 一并验证拼写变体拒绝。

内存和三库均验证等待编号 0 被拒绝且不改变等待状态。默认 SQLite 完整 `workflow_store` 目标 22 项通过、2 项独立进程夹具忽略（由相应父测试启动）。

## 2026-12-18 租约冲突后重试前的排期变化

`cargo test --locked -p openrust-framework --lib workflow::advance::unit_tests` 通过 3 项。内存仓储返回 `Advanced::Held` 后，将原排期延后 1 纳秒。旧通知不再入队，新排期和即时通知均尝试派发并返回预设的 `UnknownConnection`。取消后两类通知均停止，步骤记录为空。

## 2026-12-18 批次计数与事件

macOS arm64，Rust 1.100.0。`59fea53c8`、`c365f6d53` 使用 SQLite、隔离 MySQL 8.4.13 和 PostgreSQL 18.7 运行 `cargo test --locked -p openrust --test migrations --test job_batches -- artisan_migrations_use_a_real_ dispatches_and_tracks_batches_on_ --test-threads=1`，两组各通过 3 项。先跑批次再复用数据库跑迁移曾因残留 `job_batch_jobs` 失败，补全迁移夹具清表清单后按原顺序通过。总数和失败数到达 2,147,483,647 后再增加一项均被拒绝，回读整条记录一致。覆盖完成事件、重试失败回滚、重新派发、批次 JSON 和 UTC 时间戳。`typed_queue_job` 中 `runs_jobs_executes_single_attempt_and_callbacks_without_queue` 另验 `u64::MAX` 的模拟回调。

`cargo test --locked -p openrust-telescope --test provider batch` 通过 5 项。`3b6e60367` 加强后单跑 `native_database_worker_and_batch_bulk` 通过，两个批次成员均完成，另一个独立任务失败，批次失败数仍为零，进度 100%，创建和完成时间可按 UTC 解析且顺序正确。

Windows x64 MSVC 使用 `e91fb9f81` 的独立 Git 归档、Rust 1.99.0 和锁定依赖，在守卫 `rel-win-p0-04-e91fb9f81` 下运行 `cargo test -p openrust --locked --config profile.dev.debug=0 --test migrations` 的三条独立账本用例。SQLite、隔离 Docker MySQL 8.4.13 和 PostgreSQL 18.7 各通过 1 项。真实 Artisan 迁移后，三个数据库均验证批次计数的增量更新保留原有选项和失败 ID，以及清理 199、200、201 个批次后成员表无残留。SQLite 另以触发器验证禁止重写 JSON 字段，并在父批次删除失败时回滚成员清理。首次工具会话中断后复用原快照与 Cargo 缓存重跑，三条用例完整退出 0。日志见 `target/tmp/rel-win-p0-04-e91fb9f81/{sqlite-retry,mysql,postgres}.log`。

## 2026-12-17 搜索模型写入与队列同步

`06c97342e` 与 `49514f4cb` 的 `search_write_sync` 回归覆盖 SQLite 事务回滚、同步连接提交后即时交付、24 小时等待窗口、手动入队失败恢复、零等待窗口和 Artisan 重试。`search_worker_reloads_claims_across_processes` 共用 SQLite 文件与文件缓存，核对延迟后将任务设为可领取，两个独立进程分别运行 `queue:work --once`，旧任务跳过，最新任务读取派发后的修改。未等待实际 24 小时。

`cargo test --locked -p openrust-framework --test search_write_sync sqlite_model_write_sync` 通过。MySQL 8.4.13 和 PostgreSQL 18.7 经隔离脚本设置对应 `TEST_SEARCH_MYSQL_URL` 或 `TEST_SEARCH_POSTGRES_URL` 并启用 `REQUIRE_SEARCH_MYSQL` 或 `REQUIRE_SEARCH_POSTGRES`。三库均验证普通写入、计数器、静默增量、嵌套暂停同步、事务回滚、软删除移除索引、恢复重建索引、永久删除。使用记录型引擎核对文档内容。

## 2026-12-18 工作流唤醒与租约冲突

macOS arm64、Rust 1.100.0 默认线程栈。运行 `cargo test --locked -p openrust-framework --test workflow_store workflow_worker_reschedules_an_early_wakeup`。默认 SQLite，再用隔离脚本将 `TEST_WORKFLOW_WORKER_URL` 分别设为 MySQL 8.4.13 和 PostgreSQL 18.7，三库各通过一项。

对照 `7837d40d8` 的 `workflow/advance.rs`。测试直接领取 60 秒租约，随后通过 `queue:work --once` 处理同一运行的通知。工作流仍在运行，步骤为空，队列只有一条重试。持有者改期 300 秒或取消后提前交付重试，旧通知被消费，步骤仍为空，队列归零，失败表未新增记录。`wakeups_respect_rescheduling_and_cancellation` 另验一纳秒改期。实测覆盖重试入队后改变状态的时序，未在读取租约与重试入队之间注入并发修改。

租约冲突重新入队时曾在 SQLite 和 MySQL 上触发栈溢出。`Worker::process` 将 `process_attempt` 放到堆上，每次处理增加一次分配，避免观测层内嵌完整的尝试状态。

`malformed_advance_is_not_retried` 通过。`f9e7272e6` 在上述三库将实际载荷的 `wake_at` 改成布尔值。Worker 一次处理后任务表为空，失败表按 UUID 命中一条，工作流仍待运行且没有步骤。`workflow:recover` 重新派发后经等待和唤醒完成，输出 `42`，失败表仍只有原记录。`8f67392d8` 运行 `--lib early_wakeup_preserves_retryable_scheduling_error` 通过，提前通知重排时从 `QueueError::Execution` 还原 `UnknownConnection` 及连接名，允许重试且运行保持待处理。

`38c21b7b2` 的 `queue_worker`、`typed_queue_job`、`workflow_store` 默认套件分别通过 11、56、21 项，合计忽略 5 项。启用 `sqs` 后租约冲突与 Cloud Agent 关停各通过一项。`8f67392d8` 单独运行 `typed_chain_edits_join_only_successful_attempts` 通过，首项先请求失败再删除，实际 Worker 报 `deleted`，其余五项成功，每项只尝试一次，任务表和失败表均为空。`typed_queue_fake_records_batches_and_callback_snapshots` 验证模拟批次链总数为 3、取消前后快照、队列与连接继承、嵌套批次名称和类型读取，以及诊断显示 `batch` 并隐藏内部名称。

运行 `cargo +1.99.0 test --locked -p openrust-framework --doc Deleted -- --nocapture`，一项反例通过。E0277 提示 Worker 执行时该行已删除，建议使用非队列监听器并把字段值交给单独的任务。编译器另行建议增加私有 `RowIsGone` 约束，应用无法按该建议实现。

Dispatcher 按监听器配置写入任务删除策略。queue_worker 通过 HTTP 派发 Created 和 Updated 后删除同一行，断言两种结果及失败表计数；两份 Artisan 模板和三语示例已迁移，未运行。

公开契约影响：按 7837d40d8 docs/events.md，QueuedListenerOptions 增加 fail_when_missing_models，结构体字面量须补字段或使用默认值。默认缺行跳过，原有强制失败消费者须显式设 true。仓内涉及 queue_worker 与 Horizon runtime。前批 9bced3b2a 已推送 master。

对照 7837d40d8 queue/models.rs 的 Created，沿用本仓 Updated 注册式监听器的 ModelIdentifier 及提交后派发。queue_worker 新增 HTTP 事务回滚、提交及独立 Worker 读取最新记录断言，未运行。前批 b1fba87fd 已推送 master。

对照 7837d40d8 queue/models.rs 的 parse 和 payload.rs 的 is_unrestorable，模型列表格式及字节键越界改为带字段名的 Undecodable；新增 Queueable 恢复用例，未运行。前批 e906a6182 已推送 master。

对照 7837d40d8 queue/queueable.rs 和 payload.rs，类型化恢复统一返回 QueueError::MissingModels，保留旧式 MissingModel 分类。子进程按模型宏登记名重建静态引用，未注册回退旧式错误。typed_queue_job 增加 Worker 失败表诊断断言，未运行。前批 901a62f9b 已推送 master。

对照 7837d40d8 queue/payload.rs 的 unrestorable 和 src/testing/queue.rs，RunsJobs 不再把必需模型缺失失败降为 QueueError；消费者改断言 MissingModels、Person 及键 2。Worker 投递分类不变。未运行。前批 1c77428cb 已推送 master。

对照 7837d40d8 crates/queue/src/queue/attempt.rs 的 request，四个结果入口共用锁外析构逻辑。新增析构时尝试取锁检查与 IsolatedProbe 先失败再删除断言，未运行。前批 f7db6d6c8 已推送 master。

对照 7837d40d8 crates/queue/src/queue/chain.rs 的 Link::name 和 fake.rs 的 JobList::get，统一批次显示及类型隔离。typed_queue_job 已补嵌套链失败诊断，未运行。前批 25da11fb5 已推送 master。

对照 7837d40d8 crates/queue/src/queue/fake.rs 的 chains 和 recorded_names，按首任务列出实际后续链，断言不打印任务载荷。typed_queue_job 已补失败用例，未运行。前批 06fdeb649 已推送 master。

对照 7837d40d8 crates/queue/src/queue/batch.rs 的 Batch::new 与 pending，统一快照构造，模拟派发按 u64 累加链成员。typed_queue_job 已补取消前后断言，未运行。前批 32e1f4230 已推送 master。

对照 7837d40d8 crates/queue/src/queue/batch.rs 和 tests/queue_batches.rs：公开批次 JSON 从驼峰迁移为下划线键，未命名返回 null，不暴露内部 options；progress() 返回 u8。应用 job_batches、migrations 与 Telescope BatchWatcher 测试同步，Horizon 批次列表已读取 failed_jobs。数据库列与事件内部载荷不变。前批 ed9782db8 已推送 master。

对照 7837d40d8 src/testing/queue.rs TestCallback::call：Batch 公开计数字段与 processed_jobs 从 u32 迁移至 u64，事件快照同步，数据库仍按现有有符号整数列检查。前批 ee6a8e451 已推送 master。

对照 7837d40d8 src/testing/queue.rs TestJob::run，隔离执行仅取默认连接名及任务队列，未声明时使用 default。真实投递不变。typed_queue_job 新增 offline 无驱动用例，未运行。前批 26b0e4adc 已推送 master。

对照 7837d40d8 workflow.rs:189 和 store/database.rs。数据库投递首次读取后锁定同一运行并复查令牌，换主不再重试；查询和投递遇原文不符返回未找到，声明、等待及读取收件箱时检测排序规则冲突。内存等待与数据库一致拒绝编号 0。未编译，待三库双连接竞争、大小写与尾空格、签名回调和事务提交后投递实测。

对照 7837d40d8 workflow.rs 的 Manager 及 store/lazy.rs。新增隐藏 Manager::new、of、store，以本仓 Arc<Container> 构造、&Container 解析；注册为应用单例，Artisan 解析 Manager，StoreManager 保留具名异步入口。延迟句柄直接转发 claim_for，独立构造保留容器与配置覆盖，应用注册使用弱引用。未编译，待实测独立消费者、HTTP 和命令共享、并发初始化、失败重试、循环依赖及原子领取。

对照 7837d40d8 workflow/store/database.rs 的系统时钟租约和 store_contract.rs 零租期接管。运行表新增整数 lease_nanos 默认 0，已有开发库需补列。领取和恢复共用秒与纳秒判断，续租在持有记录后计时，释放清零。内存存储在变更运行状态前检查时间上限。未编译，待三库及内存 Worker 竞争、续租、冻结应用时钟和过期接管验收。

对照 7837d40d8 workflow/drivers.rs，补隐藏 Drivers::register(&Workflow) 与 Factories，使用本仓配置节。独立注册和 StoreManager 启动共用默认存储、驱动与工作流名称检查。工厂与运行时参数共用读写锁，异步创建在锁外执行。workflow_config.rs 已补未注册、大小写匹配、延迟创建与调试信息断言。尚未编译，待应用和扩展消费者验收。

对照 7837d40d8 workflow.rs：导出 workflow::DatabaseStore，保留 store::DatabaseStore；隐藏入口 routes 使用本仓 Router 注册错误返回值，encode_context 接受 log::context::Repository 引用，now 复用应用时钟。Application、PendingStart、testing/workflow 和 workflow_tables.rs 已迁入对应入口。待编译、HTTP 恢复及冻结时钟与隐藏上下文验证。

对照固定 commands.rs 的立即派发契约：workflow:recover 对已到期 Pending、Waiting 携带原唤醒时间，workflow:retry 携带 retry 写入时间；通知提前到达及 Running 租约失效不等待将来排期。workflow_store.rs 已补恢复入队后改期再消费的断言，待实际 Artisan、Worker 和三库验证。

存储变更：工作流运行表与步骤表新增整数 wake_nanos，记录 wake_at 的秒内纳秒数，无唤醒时为 0。已有开发库需同步两张表，原有秒级时间补 0。定时领取、提前交付、恢复扫描和步骤重放按完整时间比较。待三库同秒改期及恢复边界实测。

公开接口影响：Store 和 ErasedStore 增加带默认实现的 claim_for，Claim 增加 Superseded；原 claim 仍用于无排期领取。内存、数据库驱动原子核对唤醒时间，自定义驱动默认预读检查，需自行覆盖以保证并发原子性。待改期旧任务与新任务竞争验收。

提前交付的定时任务在 advance_run 领取租约前核对运行状态和唤醒时间。数据库存储精度为秒，重排沿用载荷中的完整截止时间；不改变即时通知和手动推进入口。workflow_store.rs 的 workflow_worker_reschedules_an_early_wakeup 增加延迟启动阶段，检查 Pending、空步骤和单条待执行任务。待真实 Worker、改期与取消场景验证。

对照 7837d40d8 workflow/advance.rs、queue/attempt.rs 和 queue/payload.rs：补隐藏 Attempt::fail_settled，AdvanceJob 在 Advanced::Failed 后使用相同的收尾语义。Worker 删除任务、标记失败并通知批次，不写 failed_jobs、不重试、不再次上报或调用失败钩子。同步队列停止链，隔离进程传递收尾标识。存储与调度错误仍按普通错误处理。未编译，待真实工作流、队列、批次与钩子验收。

## 原生进程退出与输出回收（待验）

对照 7837d40d8 crates/schedule/src/process/mod.rs:310，run 不创建 chunks 队列，start 仍支持流和回调。原生结果移交标准输出与标准错误缓冲区，省去工厂专用块索引；工厂仍可多次读取。待真实进程和替身验证大输出、quietly、超时部分输出、回调、流与重复读取。

对照 7837d40d8 crates/schedule/src/process/{driver,running}.rs。正常回收主进程后关闭控制通道，以 100 ms 读取尾部输出，替代总超时和空闲超时；运行中取消与超时保留进程组清理。wait/stop 在构建 Future 时释放未取走的输出队列。工厂接口仍使用原等待逻辑。未编译，待 Linux 与 Windows 实际进程核对后台存活、管道延迟、跨块 UTF-8、流及回调、超时和取消。

## 2026-12-19 条件取消与日志隔离

`workflow:recover` 增加只读预演、ID 游标、扫描上限和 JSON 汇总，单条派发失败继续扫描并返回非零。内建存储按页读取，数据库分别限制排期／失联与通知查询，合并去重后按 ID 取前一页。`workflow_store` 默认 29 项通过，2 个忽略的独立进程入口由父测试运行。MySQL 和 PostgreSQL 另各通过 `workflow_recovery_pages`、`lease_and_wakeup_boundaries`、`workflow_worker_reschedules` 筛选的 4 项，含移除连接后的部分失败、恢复续扫、旧游标排除和通知去重。

MySQL 8.4.13 修复前 `invoice` 错误选中 `Invoice`。名称、属性名和值保留索引等值条件并追加精确匹配；步骤唯一索引冲突拒绝覆盖既有输出。内存和数据库在取消临界区复核选择条件，命令拒绝同一属性的冲突值。查询结果每 200 条分别建立属性映射，内存恢复改用集合判断已到达的通知。`workflow_store` 筛选 `lease_and_wakeup_boundaries artisan_workflow_cancel_limits artisan_workflow_commands_filter`，依次在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 下运行，各 4 项通过（包含内存对照）。

## 自定义存储参数迁移

2026-12-18，macOS arm64、SQLite：`cached_workflow_store_is_rebuilt_by_independent_workers` 将启动后配置仓库的 JSON 快照传给两个独立 `queue:work` 进程，禁止回退到配置加载函数。HTTP 发起工作流，首个 Worker 执行步骤并等待，交付信号后第二个 Worker 恢复并返回 `42`。分别核对工厂收到的连接名，错误 JSON 类型和误用进程参数均拒绝。此项直接验证 `APP_CONFIG_CACHE` 的读取，未调用 `config:cache` 生成命令。

`named_store_is_resolved_lazily_and_shared_by_http_consumers` 同一驱动配置两种进程参数和一个缺参实例，验证配置快照排除进程参数、错误类型和缺参被拒绝、首次工厂失败后可重试、并发按名称复用及 HTTP／Artisan 读取隔离。经构建守卫执行 `cargo test --locked -p openrust-framework --test workflow_store --test workflow_config --test workflow_tables`，28 + 4 + 3 项通过，两个忽略的进程入口由父测试单独启动。格式和工作区严格 Clippy 通过。

固定框架 `7837d40d8` 的 `crates/workflow/src/workflow/drivers.rs` 以 `settings::<T>()?` 借用原始参数。原有 JSON 配置构造和工厂读取改用 `json_settings`，保留配置文件中的 settings 键；迁移 workflow_config 和 workflow_store。应用级配置由 Registrar 注册，进程内对象禁止序列化。待验 HTTP 共享实例、缺失和错误类型、配置缓存与 Worker 重建。

核对 OpenRust `ac0a6a8c1`、Laravel Rust Framework v0.1.3 `7837d40d8508957fd0e48a25d0087c851095fcc9` 和旧版 `origin/v0.x` `6d1a81924451e15f595f68c8dfb520ad6d6c44cf`。固定上游的 Workflows 是经现有队列推进的独立状态机。OpenRust 现有的任务链、批次和 Scheduler 可以作为运行基础。项目的工作流模块、应用持久化表、运行与恢复命令、测试夹具及相关公开入口均待实现。旧版的 `dispatch_chain` 和 `TaskGroup` 可供核对顺序与失败用例。 [固定教程](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/workflows.md) · [固定根导出](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/workflow.rs)

固定骨架 v0.1.2 `d72b9cec3a1ee5917950983e35148fff3f471321` 的 `src/app.rs` 通过编译期迁移和 Schema 挂载应用，`src/console/mod.rs` 只登记 `inspire` 的小时计划。应用采用工作流后，再依照框架教程把恢复与清理命令加入自己的 Scheduler。 [固定骨架装配](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/app.rs) · [固定骨架调度](https://github.com/laravel/rust/blob/d72b9cec3a1ee5917950983e35148fff3f471321/src/console/mod.rs) · [固定教程运维命令](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/docs/workflows.md#commands)

| 契约 | 固定 Rust 行为 | OpenRust 接续与消费者验收 |
| --- | --- | --- |
| 声明和启动 | `#[workflow]` 装配 `Workflow: Queueable` 和 `handle(self, &Run)`。`PendingStart` 可指定连接、队列、延迟、属性、预先领取的 token 和终态数据清除。`unique` 会区分新建与复用仍活跃的 `RunId`。 | 复用应用的具名任务注册与序列化载荷，单独核对宏及其编译错误。独立应用通过 HTTP 启动，要求同键并发只有一个执行实例，完成后可再次启动，未知工厂和无效配置产生可观察错误。 |
| Worker 推进和步骤 | 每个队列任务从 `handle` 开始重放，已记录的具名步骤返回保存的结果。`Run::step` 支持尝试、退避和超时。永久错误、耗尽及 `StepFailed` 在重放时保持分支一致。`current_step().key()` 在重试间稳定，外部操作成功与结果落库之间仍可能重复执行。 | 复用 Worker 的连接和进程处理。持久步进应由工作流账本推进。以独立 Worker 验证两个已记录步骤重启后复用、失败步骤按计划重试、旧领取提交受阻、取消后不开始后继步骤，并在独立消费者覆盖分支不一致和重复外部投递。 |
| 类型化等待与恢复 | `sleep`／`sleep_until` 持久化唤醒时间。`wait`、`wait_for`、`TimedWait`、`Inbox`、`Token` 通过活动运行的 token 交付值。支持提前领取、并发有序消息、超时、`waiting_for` 和返回 `Resumed` 的 `resume`。`Resume` 请求提取和 `resume_url`／`webhook_url` 分派到对应运行。 | 复用 LR-02 签名和路由能力。以真实 HTTP 及两个 Worker 验证通知提前到达、并发顺序、重复消息、过期和无效签名、跨运行 token、重启后恢复和重复唤醒消化。Webhook Client 的接收与鉴权按现有专项验收。 |
| 配置、驱动和表 | `config::workflow::Workflow` 默认 `database`，另有 `memory`，读取 `WORKFLOW_STORE` 与 `DB_WORKFLOW_CONNECTION`。`Store` 管理运行创建、原子领取、租约条件写、等待匹配、查询和清理。`Drivers::extend` 可登记外部存储。`tables!` 创建运行、步骤、等待、恢复值和属性表。 | 先固定配置、Store 和迁移契约，再接可靠推进。现有批次计数表和发布凭据继续支持任务批次。SQLite、PostgreSQL 与 MySQL 实测迁移与回滚、冲突和租约失效、并发 token 所有权。通过独立 crate 登记 Store，验证内存与数据库入口及无效默认名称。 |
| 运维与测试入口 | `RunInfo`、`StepInfo`、`Status`、`find`、`cancel` 及三个终态事件。Artisan 对齐 `workflow:list/show/retry/cancel/recover/prune`，包括 JSON、过滤、审计理由和过期清理。`WorkflowFake`、`RunsWorkflows`、`TestWorkflow`、`TestRun` 覆盖替换步骤、等待、推进与断言。 | 独立 Artisan 核对帮助、退出码、读取和副作用。实际 Scheduler 恢复丢失的唤醒任务且幂等，验证终态重试门禁、清除输入和输出、并发取消与过期清理。测试替身应隔离应用且不替代跨进程消费者。 |

固定测试覆盖了已记录步骤重放、提前和并发恢复、失联唤醒、签名 URL、确定性违规、唯一启动及终态清除。现有实际 HTTP 和 Artisan 的任务链及批次记录用于复用队列入口和故障夹具。工作流实现与 macOS Rust 1.95.0 消费者仍待完成。 [固定 Workflows 测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/tests/workflows.rs) · [固定 Store 测试](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/src/tests/workflow_store.rs) · [本地任务链](job-chaining.md) · [本地链与批次](chained-batches.md)

三语正文沿用队列章节，说明现有链、批次、调度入口和持久化工作流缺口。 [简体中文](../../../../docs/zh-Hans/digging-deeper/queues.md#workflow-orchestration) · [繁體中文](../../../../docs/zh-Hant/digging-deeper/queues.md#workflow-orchestration) · [English](../../../../docs/en/digging-deeper/queues.md#workflow-orchestration)

Windows／Node 24.15.0 经构建守卫运行 `npm --prefix docs run build`，三项命令与版本检查、三语内容和 VitePress 构建均通过。Chrome 158 在 `/` 和 `/docs/` 六组三语实际页面核对工作流边界，并点击任务链、批次和调度入口。日志位于 `target/tmp/lr04-workflow-docs/`。

## 数据库迁移基线

- 从 `0fb74b128691643f772ddb897479699bccb12878` 接续，按固定框架 `macros/database/src/tables.rs` 实现应用迁移宏 `openrust::workflow::tables!()`，创建运行、步骤、等待、恢复值与属性五张表及对应约束。应用显式登记迁移，回滚按逆序删除。 [固定迁移定义](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/database/src/tables.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_tables` 三库定向消费者。SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 通过实际 Artisan migrate 与 migrate:rollback，检查五表列及主键与唯一索引。三语文档构建和两个部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-tables/`。具名 Store、原子领取、运行与恢复仍待实现。

## 具名存储配置

- 从 `09fa0789811f01ca4dd53f6824c7c74d4f30b4c2` 接续，加入类型化 `Workflow`、`StoreConfig`、`DatabaseStore` 与 `CustomStore`，启动时装配环境默认值和验证默认名称及表标识。外部驱动设置经 serde 序列化，以兼容配置仓库，注册工厂与实际 Store 待后续实施。 [固定配置](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/core/src/config/workflow.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_config`，三项通过，覆盖 HTTP 类型注入、Artisan 配置读取、启动拒绝未知默认名称及配置序列化。首次编译内层卷空间不足，持 Cargo 锁清理十一项废弃编译可执行文件后继续通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-config/`。

## 内存 Store 与公开存储契约

- 从 `d1ad6fd90ad5db24ce93e4376c70667e61e971a2` 接续，复用 MIT 许可的固定上游 Store 与内存实现并适配本地错误、UUID 与时间类型。新增 `RunId`、`Status`、`Store` 及运行、日志、租约、等待、恢复、筛选相关类型。保留上游许可。 [固定 Store](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/store.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store`，两项通过。实际 HTTP 验证应用内部共享 Store，契约用例验证唯一键、token 归属、重复读取、租约换代、过期唤醒、日志及完成状态。三语文档构建和六项浏览器检查通过。具名解析、数据库驱动及 Worker 推进、失败重试和清理的扩展消费者仍开放。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-memory-store/`。

## 具名 Store 解析与驱动注册

- 从 `9281466a13de8cd0b03015341dc3b739054065bc` 接续，接入 `ErasedStore`、`Drivers::extend`、`StoreDefinition`、`StoreManager::store` 与应用默认 `workflow::store()`。Registrar 按应用注册驱动，名称忽略大小写，具名 Store 惰性解析并缓存。保留已有 MIT 许可。 [固定驱动](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/drivers.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store` 三项通过，HTTP 消费者核对自定义设置、工厂延迟调用、具名隔离和跨请求复用。三语文档构建和两个部署前缀六项浏览器检查通过。数据库驱动、工厂失败重试及独立包消费者专项仍开放。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-drivers/`。

## 数据库 Store 运行创建与租约领取

- 从 `516c3fa4f8d19ab437e23b2e3a55cdb8c8281f90` 接续，实现数据库 Store 的事务化创建、运行记录读取及条件领取。创建事务共同保存运行、预领 token 与属性，冲突回滚，领取采用独立租约令牌。 [固定数据库 Store](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/store/database.rs)
- Rust 1.95.0／WSL2 的 `workflow_tables` 三项分别在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 实际执行通过。验收覆盖 Artisan 迁移、创建、唯一键重复、预领 token 冲突回滚、属性读取及有效租约拒绝重复领取。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-db-core/`。步骤写入、续租与释放、恢复值、失败重试、查询与清理、默认驱动装配及并发消费者仍开放。

## 数据库 Store 步骤日志与租约结算

- 从 `46101165e1826acece961a56ab01c4db5850df73` 接续，补齐 `record`、`entries`、`set_attributes`、`renew`、`release`。通过事务锁定运行记录并核对租约，实现步骤更新、属性替换和终态的唯一键及 token 回收。
- Rust 1.95.0／WSL2 的 `workflow_tables` 三库实际消费者通过，覆盖步骤重放、旧租约写入及续租拒绝、再次领取、终态释放和 token 重用。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-db-journal/`。恢复、取消、重试、查询、清理和完整 Store 装配继续开放。

## 数据库 Store 等待与恢复值

- 从 `4193bdb1baeb38babc3bbaf5753db2bf2e565991` 接续，实现 `wait`、`stop_waiting`、`resume` 和 `waiting`，使用事务与一致的运行锁顺序保护 token 所有权、按序编号和可重放的恢复值。
- Rust 1.95.0／WSL2 的 `workflow_tables` 在 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 实际运行通过。验收包括提前恢复值、两个并发恢复请求分别编号、等待取消、重复读取、重新领取以及旧租约拒绝。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-db-resume/`。取消、失败重试、查询、清理、完整 Store 装配及独立 Worker 仍开放。

## 数据库 Store 查询、终态操作与默认驱动

- 从 `5a224eb1543bcd842888ef0a0e08fdfe51cc44ca` 接续，补齐 `list`、`cancel`、`retry`、`overdue`、`prune`，实现完整 Store trait 并接入默认数据库驱动解析。事务内校验终态，清理前复核候选记录，避免删除并发重试的运行。
- Rust 1.95.0／WSL2 的 `workflow_tables` SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 三项实际通过。应用默认 Store 解析、属性筛选、待执行查询、失败重试、取消及终态清理均有消费者证据。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-db-complete/`。独立 Worker、恢复命令、工作流运行状态机及完整并发故障专项仍开放。

## 公开运行快照与取消入口

- 从 `91d5f540315b8bf4fb346da407df9d76dac3a0a3` 接续，实现 `RunInfo`、`StepInfo`、`find`、`waiting_for`、`cancel` 和 `RunCancelled`，复用默认 Store 和应用事件派发器。
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store`，四项通过。新增 HTTP 消费者验证等待 token 查询、步骤快照、取消理由、重复取消、取消事件单次派发、取消后 token 释放和 JSON 响应。三语文档构建和两个部署前缀六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-operations/`。运行状态机、独立 Worker、其余生命周期事件、运维命令和测试替身继续开放。

## 类型化 token 与 Artisan 运行管理

- 从 `21f211b40dec88eef3086690af0f0411b30e63d2` 接续，按固定上游实现 `Token<T>` 及字符串转换、比较、哈希和序列化契约。实现 `workflow:list/show/cancel/prune`，支持 JSON、状态和名称与属性筛选、结果上限、取消理由和批量确认。 [固定命令](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/commands.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store`，五项通过。HTTP 消费者验证类型化 token 查询与序列化，实际 Artisan 验证空存储、属性筛选、JSON、过滤取消和理由、重复取消、未知运行及清理终态记录。三语文档构建和两个部署前缀六项浏览器检查通过。首次测试在应用启动前解析 Store 失败，经实际 Artisan 启动后通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-console/`。独立数据库 CLI 消费者、交互确认、运行推进、`workflow:retry/recover`、类型化恢复及其余生命周期事件继续开放。

## 运行状态机与编译期声明

- 从 `cbecd2ab7ec994742365b384e276a8b599acff2c` 接续，基于固定上游实现 `Run`、`Step`、`Sleep`、`Wait`、`TimedWait`、`Inbox`、`current_step`、`fatal`、`retry_after`、编译期工作流注册与租约推进，补齐运行完成与永久失败事件。按本地错误、事件、时钟和序列化体系适配。公开启动与声明宏尚待接入。 [固定运行实现](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/run.rs) · [固定推进](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/crates/workflow/src/workflow/advance.rs)
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --no-default-features --test workflow_store`，六项通过。HTTP 测试使用实际注册的工作流与内存 Store，覆盖步骤持久化重放、等待与恢复、输出和属性、终态门禁、完成与失败事件、永久失败不重试。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-runtime/`。公开启动、签名恢复、Queue Worker 跨进程接入、运行上下文、睡眠及 Inbox、定时重试和租约故障恢复的专项消费者仍开放。

## 公开启动、恢复与队列推进

- 从 `93d7f7fba0e513c5394ab5318bfd17cdaccd776c` 接续，加入 `Workflow::start`、`PendingStart`、`Started`、类型化 `resume` 和 `Resumed`，实际队列注册推进任务，支持指定连接、队列、延迟、属性、唯一键、提前领取 token 和终态清理，并接入事务提交后回调。
- Rust 1.95.0／WSL2 的 `workflow_store` 八项通过。HTTP 消费者核对同步队列启动、重复唯一键、恢复及终态门禁。SQLite 实际 Artisan migrate 和两次 queue:work 消费者核对数据库 Store 运行从 pending 到 waiting，再由 HTTP 恢复推进到 completed。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-start/`。声明宏、事务提交及回滚消费者、跨进程 Worker、三库队列消费者、签名恢复 URL、上下文、定时重试和 recover 命令仍待验收。

## 失败重试与丢失唤醒恢复

- 从 `33abd4a0491aa59a9f5263008d0091fd7146725f` 接续，按固定上游补齐 `workflow:retry` 与 `workflow:recover`，复用运行状态、持久化队列目的地和推进任务。重试逐 ID 校验失败及数据保留条件，恢复扫描逾期运行并重新派发。
- Rust 1.95.0／WSL2 的 `workflow_store` 八项通过。SQLite 实际 Artisan 和 HTTP 消费者验证丢失唤醒、连续两次恢复、重复推进后的日志及输出、已完成运行拒绝重试、失败运行重新入队与再次终态失败。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-recover/`。Scheduler 定时触发、独立进程重启、事务回滚及三库故障恢复仍待验收。

## 事务内启动与恢复

- 从 `22190f3f4a5b4c9d28653512e18c0ecbc4454270` 接续，扩展实际 HTTP 与 SQLite Artisan Worker 消费者。验证事务内唯一启动返回 Pending，提交前不可见，回滚不保存运行，提交后入队。验证恢复返回 Pending，回滚值未进入步骤日志，提交值经 Worker 产生预期输出。
- Rust 1.95.0／WSL2 的 `workflow_store` 八项全部通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-transaction/`。嵌套事务与其他数据库的专项消费者仍待验收。

## 工作流声明宏

- 从 `f5a28f35e8f07b4e69b12466338a4e7a3b14d212` 接续，实现 `#[workflow]`、`name`、`queue`、`handle` 与可选 `failed` 适配、`Inject<T>` 和 `Section<T>` 解析、编译期注册与固有启动方法。 [固定声明宏](https://github.com/laravel/rust-framework/blob/7837d40d8508957fd0e48a25d0087c851095fcc9/macros/queue/src/workflow.rs)
- Rust 1.95.0／WSL2 的 `workflow_store` 八项通过，应用工作流改用属性宏及两类依赖注入，经 HTTP 与 SQLite Artisan Worker 实际消费。`openrust-routing-macros` 的 `workflow::tests` 验证八种无效声明的诊断。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-macro/`。Queueable 模型恢复、失败钩子注入专项、默认名称及独立进程验收仍开放。

## 运行上下文的持久化与重建

- 从 `93ba77c8698f6848698e2996bc396532c887e315` 接续，按固定上游保存启动时的公开及隐藏日志字段，每次推进在独立日志作用域中恢复字段。推进结束后释放作用域，兼容此前空上下文记录。
- Rust 1.95.0／WSL2 的 `workflow_store` 八项通过。SQLite 实际 HTTP 和 Artisan Worker 消费者验证启动字段、隐藏字段、恢复请求的上下文隔离与重复推进后的输出。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-context/`。独立进程及生命周期事件监听的上下文专项仍待验收。

## 定时休眠、等待超时与 Inbox

- 从 `5ce9e598e9bed5c4a7d3300d2dac6412cf0fb91a` 接续，新增 HTTP 与 Artisan 消费者，使用应用时钟验证具名休眠在截止前不推进、截止后进入限时等待、等待超时后按原始投递顺序读取两个提前投递的 Inbox 值。
- Rust 1.95.0／WSL2 的 `workflow_store` 九项通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-timed/`。真实延迟队列、独立进程和并发租约恢复仍待验收。

## Scheduler 与真实延迟队列

- 从 `fa6ed14d2e66b451cb5f14f1b53ee6f1018b6083` 接续，应用注册每分钟的 `workflow:recover`，通过实际 `schedule:run` 验证具名休眠和等待超时。SQLite 数据库队列消费者验证延迟首次启动及休眠后再次投递，运行依次进入 Pending、Waiting、Completed。
- Rust 1.95.0／WSL2 的 `workflow_store` 九项通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-scheduled/`。独立 Worker、多数据库与并发故障恢复验收继续开放。

## 独立 Worker 正常退出与重新启动

- 从 `956449fb556e79561d9457d8ad5bc2a6e71284b6` 接续，SQLite 持久化消费者使用同一迁移后的数据库。父进程 HTTP 启动工作流，独立 Artisan Worker 进程领取任务并进入 Waiting 后退出。父进程 HTTP 恢复后启动新的 Worker 进程，验证运行完成与持久化步骤重放。
- Rust 1.95.0／WSL2 的 `workflow_store` 九项通过，另一个标记忽略的测试入口由父测试实际启动两次。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-independent/`。异常退出后的租约回收、并发 Worker 及其他数据库消费者仍待验收。

## 三库独立 Worker 与持久化队列

- 从 `1fb38476b5523c4263cec77c8cc19954a71b77a0` 接续，共享父进程 HTTP 与独立 Worker 的数据库配置，在 SQLite、MySQL 8.4.13、PostgreSQL 18.7 实际执行迁移、启动、恢复、重试、延迟队列、事务提交和回滚、上下文隔离与迁移回滚。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 九项通过，MySQL 与 PostgreSQL 各一项完整数据库消费者实际通过。首次 MySQL 夹具使用了 Unix 纪元时间，改为当前时间之前五分钟后复测通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-multidb/`。异常退出和并发 Worker 仍待验收。

## 异常退出、真实租约过期与并发恢复

- 从 `dab677f79f338b49512d12e74f32673c5cb00b81` 接续，独立 Artisan Worker 保存首个步骤后进入下一步骤并阻塞，父测试实际终止进程。验证过期前领取返回 Held，等待真实租约过期 61 秒，再由 Artisan 恢复命令派发任务并启动两个独立 Worker 并发消费。验证最终输出来自已持久化首步骤，日志仅保留两个完成步骤。
- Rust 1.95.0／WSL2 的 SQLite 九项完整测试通过，MySQL 8.4.13 与 PostgreSQL 18.7 各一项故障恢复消费者通过。首次 SQLite 测试的夹具路由登记错误，修正后通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-crash/`。

## 默认签名恢复路由

- 从 `58585fcc3088390f66b8ea07a28b1ff786142cd3` 接续，复用应用 URL 签名及请求抽取契约，实现 `resume_url`、`webhook_url`、`ResumeUrl::expires`、`Resume<T>`，在默认路由处理固定值及 JSON 正文。`Wait` 与 `Inbox` 提供链接生成方法。
- Rust 1.95.0／WSL2 的 `workflow_store` 十项通过。实际 HTTP 验收固定值链接、JSON 回调、HEAD 返回 405、终态后返回 404 以及工作流输出。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-urls/`。自定义响应路由、过期和无效签名的拒绝行为及类型化抽取器专项仍待验收。

## 签名恢复链接的自定义响应与有效期

- 从 `300afcffe1f385e0c0aaa4d689353bded5f0b27c` 接续，复用现有 URL 签名实现 `ResumeUrl::respond`，约束应用处理器的最后一个参数为 `Resume<T>`，并强化工作流有效期校验。
- Rust 1.95.0／WSL2 的 `workflow_signed_resume_link_delivers_to_waiting_run` 定向 HTTP 消费者通过，覆盖默认恢复、JSON 回调、自定义响应、过期拒绝及终态查询。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-respond/`。自定义路由参数组合和拒绝行为的扩展覆盖仍待继续。

## 工作流启动测试替身

- 从 `3e8f89bf5724e1d380dc42cf722b70f2c7c3e5f5` 接续，核对固定上游 `crates/workflow/src/workflow/fake.rs` 与启动入口，实现 `workflow::fake()`、`WorkflowFake` 及五个公开记录与断言方法。替身按应用隔离，支持嵌套恢复，启动返回临时 ID 并跳过 Store 和 Queue，事务提交后才记录启动。输入通过当前项目的序列化契约恢复，Queueable 模型恢复仍待对齐。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 11 项通过，独立 Artisan Worker 夹具由父测试实际执行。新 HTTP 消费者覆盖类型化输入断言、无持久运行、嵌套替身、应用隔离、事务提交与回滚及释放后恢复真实启动。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-fake/`。`RunsWorkflows`、`TestWorkflow`、`TestRun` 仍待实现和验收。

## 应用级工作流测试入口

- 从 `e18eb901bfb581abd7e7d2f158e3cf499ecf5b32` 接续，核对固定上游 `src/testing/workflow.rs` 的 `RunsWorkflows`、`TestWorkflow`、`TestRun` 全部公开方法。复用真实 Store、Advance 和应用时钟，在测试进程内直接创建、推进、投递及读取，不派发队列任务。公开输入仍沿用本地序列化契约。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 12 项通过，独立 Worker 夹具由父测试运行。新增应用消费者覆盖替换外部步骤、提前 token 投递、状态快照、休眠及时间推进、等待恢复、重试次数和完成/失败断言。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-test-runner/`。下一批核对 Queueable 模型恢复和剩余签名路由拒绝条件。

## Queueable 工作流输入及模型恢复

- 从 `e47a381e4fbde25803bb62bf66567079bedf7eea` 接续，复用固定上游的 Queueable trait、派生宏、字段解析和模型分组契约，实现工作流输入按主键持久化及模型批量重新读取，并在推进前完成模型恢复。启动替身保留启动时的模型快照，应用级测试入口使用同一编码。现有工作流消费者从 Serde 派生改用 Queueable。普通队列 Job、事件监听器与回调的 Queueable 接入及独立编译诊断仍须按所属专项验收。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 13 项通过，独立 Worker 夹具由父测试执行。新增实际消费者核对主键载荷、最新模型行、可选模型、向量顺序与缺失行、省略缺失向量成员、缺失必需模型失败和替身模型快照。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-queueable/`。模型关联清除、跨库、字符串主键及编译诊断尚需补充覆盖。

## Queueable 模型边界与三库验证

- 从 `ac6807ca4a2cff3d83a3ae789137a4fdeba92f88` 接续，修正缺失字符串主键的显示值，扩充工作流真实消费者覆盖关联清除、字符串主键持久化、非空可选模型缺失及结构化 MissingModels 错误。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 13 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 的 Queueable 模型消费者各一项通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-model-boundaries/`。现有三语用法未发生变化。独立编译诊断和签名路由补充验收仍开放。

## Queueable 派生诊断

- 从 `ba2b342f7e3a422bb951a7e8dc2bee2f1230b66e` 接续，核对固定上游派生宏诊断，覆盖泛型、枚举、结构体级和不支持的字段 Serde 属性、重复选项和元组字段属性。新增实际编译消费者，验证普通不可序列化字段、必需模型默认值和模型集合自定义默认值函数均被拒绝。
- Rust 1.95.0／WSL2：宏专项 2 项通过，公开 Queueable 文档的正向编译 1 项与 compile-fail 3 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-queueable-diagnostics/`。签名路由补充验收仍开放。

## 自定义恢复路由的类型化消费者

- 从 `359881a6d70348dea6c1f10a4a1822086e6908a1` 接续，按固定上游的 ResumeUrl::respond 和 Resume<T> 公共契约，扩展实际 HTTP 消费者，验证具名路径和查询参数随链接传递，前置元数据抽取器与末尾类型化恢复抽取器共同装配。
- Rust 1.95.0／WSL2 的定向 HTTP 测试通过，普通类型不匹配返回 400 并保留等待状态，随后合法 JSON 提交完成工作流。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-custom-route/`。原三语文档契约保留。下一批继续失败钩子、注册默认名称及剩余公开契约核对。

## 默认注册名称与失败钩子

- 从 `0fd18f8902bec847bed450b46c2e1bcf51418305` 接续，实际 HTTP 启动无 name、queue 选项的工作流，核对持久化名称和默认队列，验证终态 failed 方法恢复原输入、注入 Section 与 Inject，重复推进终态不会再次调用钩子。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 14 项通过，独立 Worker 夹具由父测试执行。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-failed-hook/`。继续剩余公开契约和相关专项依赖核对。

## 确定性约束及显式重试时间

- 从 `f81eabfd11ebb437a9832ace96ae3a18d727befc` 接续，核对固定上游的步骤外等待、重复名称及并发休眠规则。实际应用测试运行器验收失败路径、并发具名休眠和 CurrentStep 名称、稳定键、尝试次数，以及 retry_after 覆盖配置退避并禁止提前重试。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 15 项通过，独立 Worker 夹具由父测试运行。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-determinism/`。继续唯一启动、自动 token 和终态清除的消费者补充验收。

## 唯一启动、自动 token 和终态数据清除

- 从 `0f30ad2d0f7cf1e7ae41afdb635847c0d727fa59` 接续，新增实际应用消费者，验证并发唯一启动、终态释放唯一键、自动 wait 和 inbox token 跨次推进稳定、完成后清除输入与步骤输出，同时保留运行轮廓及 Artisan 查询结果。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 16 项通过，独立 Worker 夹具由父测试执行。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-unique-purge/`。该新增消费者使用内存 Store，数据库 Store 专项证据继续按既有三库账本追溯。

## 数据库 Store 的唯一启动、自动 token 和终态数据清除

- 从 `5324996c3905fe0e10a63aacee64da7121eae37e` 接续，复用内存 Store 应用消费者，以实际 Artisan 迁移和反向迁移核对数据库 Store 的并发唯一启动、自动 token 重放、终态数据清除及保留轮廓。
- Rust 1.95.0／WSL2 的 SQLite `workflow_store` 完整回归 17 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 的数据库专项各一项通过。日志见 `target/tmp/rel-v01-wsl/lr04-workflow-database-purge/`。

## 原生 Job 运行入口

- 从 `74b3d5bec07fbec2e72b4a743f343e9a92068130` 接续，核对固定队列 Job、Attempt、PendingDispatch 和 JobOptions。实现类型化注册、Queueable 输入编码和恢复、队列选择、执行上下文以及提交后派发的运行基础。保留现有注册式 JobHandler 消费者。
- Rust 1.95.0／WSL2 的 `typed_queue_job` 实际 HTTP 消费者 1 项通过，既有 `queues` 与 `queue_worker` 16 项回归通过，独立 Worker 夹具按父测试运行。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-job/`。原生 Job 属性宏、模型恢复及失败、独立 Worker、事务、动态中间件、去抖和后续队列公开契约仍须逐项验收。

## 原生 Job 属性宏和同步派发

- 从 `63a810d2409afcbb8ec1689d4b6f92d01ea34046` 接续，实现 `#[queue::job]` 对 Queueable 输入的注册、处理方法和可选失败方法的依赖注入，以及常用队列与尝试选项。直接同步派发复用现有同步队列并立即执行。
- Rust 1.95.0／WSL2 的 `typed_queue_job` HTTP 消费者通过，核对属性选项、具名队列、类型化服务注入及同步派发。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-job-macro/`。去抖选项、动态中间件、编译诊断及数据库独立 Worker 仍须继续对齐验证。

## 原生 Job 独立 Worker 与模型恢复

- 从 `1abb270dde973fba5b9d16c4efa717724cebd0d5` 接续，独立 Artisan Worker 消费 Queueable 模型任务，核对提交后派发、事务回滚、模型最新值、缺失模型默认删除和显式失败，以及终态失败钩子重新恢复模型并写入应用记录。
- Rust 1.95.0／WSL2 的 SQLite 类型化任务测试 2 项通过，独立 Worker 夹具由父消费者执行四次。MySQL 8.4.13 和 PostgreSQL 18.7 的独立 Worker 专项各一项通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-job-worker/`。

## 原生 Job 动态中间件

- 从 `355a4862252a935a61fe57bed58e8b16744b9e1c` 接续，复用固定上游 Middleware、Next、MiddlewareGroup 与 IntoMiddleware 契约，任务在模型恢复后按输入构建中间件，按声明顺序包裹处理方法。
- Rust 1.95.0／WSL2 的 SQLite 类型化任务消费者 3 项通过，覆盖嵌套顺序、动态条件跳过和原有独立 Worker 回归。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-job-middleware/`。函数形式 Middleware 属性宏、故障与重试专项仍待继续。

## 原生 Job 函数式中间件

- 从 `e2e3ea14fc0e0948ca6f937b824e61f1faebd333` 接续，实现 `#[queue::middleware]` 异步函数声明、Next 前依赖解析及 Next 后构造参数存储。核对固定 Rust 上游的参数约束。
- Rust 1.95.0／WSL2 的宏诊断专项通过 7 种非法声明，SQLite 类型化任务消费者 3 项通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-function-job-middleware/`。继续去抖、尝试状态和剩余队列公开契约。

## 原生 Job 去抖派发

- 从 `ff004d4157a1f07ecd1e46485f0d03a316599a75` 接续，按固定上游新增去抖选项、按任务名称及业务 ID 的缓存记录、提交后派发与 Worker 执行前判定。保留现有队列处理入口。
- Rust 1.95.0／WSL2 的 SQLite 类型化消费者验证独立 Worker 仅执行同 ID 最新任务及不同 ID 的任务。类型化、队列及 Worker 合计 20 项回归通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-job-debounce/`。最大等待窗口、缓存失败、事务、重试和任务链的去抖边界仍需专项消费者验收。

## 原生 Job 去抖边界

- 从 `879ce0d1662cf84901a406ec0c0443a13b727247` 接续，扩展独立 Worker 消费者，验证最大等待窗口到期后执行及重新开启窗口、事务回滚后的旧任务、入队拒绝后的旧任务、显式延迟和同步派发跳过去抖。
- Rust 1.95.0／WSL2 下 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 的去抖专项分别通过，日志见 `target/tmp/rel-v01-wsl/lr04-debounce-boundaries/`。缓存读取和写入故障、重试及任务链的去抖仍待验证。

## 原生 Job 去抖缓存失败与重投递

- 从 `fdadbecc8f6f0945aa05bb3f2a4215bf789a66e0` 接续，真实文件缓存的单记录读写异常导致新任务派发失败且队列数量不变。独立 Artisan Worker 在同一缓存读取异常时执行之前已派发的任务。
- 旧任务首次执行后主动释放，新任务覆盖同一默认去抖 ID，独立 Worker 不再次执行旧任务且正常执行新任务。队列最终为空，消费者确认两条首次执行记录。
- Rust 1.95.0／WSL2 下 SQLite 类型化任务消费者 5 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 的去抖专项各 2 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-debounce-failure/`。任务链去抖及剩余类型化队列公开契约继续登记。本批为消费者验收补充，公开文档契约沿用前批。

## 原生 Job 去抖与中间件等待窗口

- 从 `3409b39df310944a2780df5b758cf84981adb039` 接续，核对固定 Rust 上游 `queue/job.rs` 的 `run` 以及 `tests/queue_debounce.rs` 的最大等待用例，将等待窗口清理移入真正进入类型化处理器时的执行流程。
- 独立 Worker 在中间件释放任务后保留等待窗口，时钟推进至最大等待时间后新任务立即派发，经实际 Artisan Worker 执行且旧任务仍处于等待状态。
- Rust 1.95.0／WSL2 下 SQLite 类型化任务消费者 5 项、MySQL 8.4.13 和 PostgreSQL 18.7 去抖专项各 2 项通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-debounce-middleware/`。

## 类型化任务链和链式去抖

- 从 `154a6bd149bca53cd245dc09c27e4349a81a694e` 接续，核对固定上游 `queue/chain.rs`、`queue/debounce.rs` 及 `tests/queue_debounce.rs`。新增等待式 `queue::chain`、`IntoJobs`、`PendingChain::then`、连接及队列选择、首任务延迟、首任务 ID。复用既有持久化载荷与原子链推进。
- SQLite、MySQL 8.4.13、PostgreSQL 18.7 下真实数据库 Artisan Worker 验证首任务与后续步骤的独立去抖登记、被替代链的停止、连续步骤执行以及同步队列略过去抖。首次验收使用应用时钟推进，观察到数据库队列基于数据库真实时间仍未到期，改用真实延迟后通过。
- Rust 1.95.0／WSL2 下 SQLite 类型化任务消费者 6 项通过，MySQL 与 PostgreSQL 专项各 1 项通过，队列及 Worker 回归合计 16 项通过（外部服务条件以测试配置为准）。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-chain/`。
- 类型化链回调、批次作为链步骤、Attempt 动态编辑、事务及不同连接路由专项继续登记，现有 Bus 公开契约保留。

## 类型化 Attempt 动态链编辑

- 从 `0c4b7e6dbb9ef3056d8742d4fa539a7f42857adb` 接续，核对固定上游 `queue/attempt.rs`、`queue/payload.rs` 和 `tests/queue_chains.rs`。实现 `Attempt::prepend_to_chain` 与 `append_to_chain`，通过既有持久化链编辑交付成功尝试的步骤。
- 实际 Artisan Worker 验证多次前置的顺序、显式删除仍执行后续、原始链与追加步骤的相对顺序、独立任务形成链、释放后舍弃当次编辑、重试成功提交新编辑、无法编码的动态步骤导致终态失败及链停止。同步原有执行路径及批次动态编辑专项继续登记。
- Rust 1.95.0／WSL2 下 SQLite 类型化任务消费者 7 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-chain-edits/`。

## 类型化任务链失败回调

- 从 `102b0ebe33c66f503533d8ccb29d15e9e4ae8c3d` 接续，按固定上游 `queue/callback.rs`、`macros/queue/src/queue_callback.rs` 和 `tests/queue_callbacks.rs` 引入回调契约、持久化编码和结构体及函数属性宏。类型化链 `catch` 复用现有链终态分发，原 Bus 的具名回调载荷仍可解析。
- 首轮实际验收发现类型化回调收到队列包装错误，修正为恢复原应用错误并同步用于任务失败钩子。独立 Worker 验证回调恢复最新模型、跳过缺失模型、后续回调继续执行、失败后链停止及原始错误消息。
- Rust 1.95.0／WSL2 下 SQLite 类型化任务消费者 8 项、MySQL 8.4.13 与 PostgreSQL 18.7 各 1 项专项通过。三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-chain-callback/`。
- 批次 then、catch、finally 的消费路径、模型缺失严格选项及回调编译诊断继续纳入批次和测试专项。

## 类型化批次基础派发及回调

- 从 `b7b611a64c896a9402266c75bdc9e51bd0144a5e` 接续，核对固定上游 `queue/batch.rs`，新增 `queue::batch`、`BatchId`、批次查询与取消入口、单任务、元组和迭代器输入，并接入既有持久化批次和类型化回调。事务内派发延迟至提交。
- 实际 Artisan Worker 验证事务回滚不创建批次、事务提交后批次可查询、默认任务队列、成功和终态失败回调、原始错误、批次进度与空批次回调。SQLite 类型化消费者 9 项通过，MySQL 8.4.13 与 PostgreSQL 18.7 各 1 项专项通过，既有 queues 测试 9 项通过。三语文档构建及六项浏览器检查通过，日志见 `target/tmp/rel-v01-wsl/lr04-typed-batch/`。
- 批次和链的双向组合、取消后的跳过、允许失败的完成状态、动态成员、批次去抖及同步/多连接行为继续登记。现有 Bus 持久化机制保留。

## 类型化批次内任务链

- 从 `4bf33992285475e892ec8ad9e13987291feb5281` 接续，核对固定上游 `queue/batch.rs` 的 IntoBatchJob 与 IntoBatchJobs，支持在批次中混合独立任务与任务链，保留链的队列配置、回调及成员计数，拒绝空链和带首任务延迟的链。
- SQLite、MySQL 8.4.13 与 PostgreSQL 18.7 实际 Artisan Worker 验证不同队列的独立任务及顺序链、每步待处理计数、批次完成与回调。SQLite 类型化消费者 10 项通过，MySQL 和 PostgreSQL 各 1 项通过，既有 queues 回归 9 项通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-chains/`。
- 链内批次、批次失败后的未运行链成员结算、取消、动态成员、批次去抖及多连接实际消费仍需验收。

## 类型化批次成员状态及取消

- 从 `31b96db5beccda1fad7c69b3d4be2155abf5a1bf` 接续，核对固定上游 `queue/batch/store.rs` 和队列表迁移宏。增加 `job_batch_jobs` 复合主键成员表及 `queue.batching.jobs_table` 设置，类型化批次和成员在同一事务创建。
- 实际 Worker 验证取消后跳过头任务和未派发链成员、允许失败时继续独立任务、失败成员与跳过成员独立计数、完成状态及终态回调。SQLite 类型化消费者 11 项、MySQL 8.4.13 与 PostgreSQL 18.7 各 1 项通过，三库均执行应用迁移与回滚。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-members/`。
- 失败重试恢复成员、动态新增成员的并发交付、成员表清理以及链内批次继续专项验收。

## 类型化批次重试和成员清理

- 从 `5cd255e400ad46e80d3c0273232b134e49fc8a24` 接续，按固定上游批次 Store 的重试状态和清理契约，在批次行锁及同一数据库事务内删除批次成员和批次记录。
- 实际 Artisan `queue:retry-batch`、Worker 与 `queue:prune-batches` 验证失败链修复后恢复跳过的成员、重新开启完成状态、成功回调及再次完成回调、清除批次和成员表数据。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 12 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-retry/`。动态成员和链内批次继续验收。

## 类型化 Attempt 批次动态成员

- 从 `9071fce1c8e9dcd8e8466de54a6991c073582190` 接续，核对固定上游 Attempt 的批次接口。实现 `batch_id`、`add_to_batch`、`cancel_batch`，将尝试效果传递至 Worker，沿用既有批次追加事务及取消入口。
- 实际 Worker 验证释放时舍弃新增成员、成功重投递时加入独立任务及顺序链并等待全部成员完成、释放尝试时取消批次并跳过待处理成员。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 13 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-dynamic/`。跨进程异常恢复及并发新增的结算顺序仍需专项验收。

## 类型化链内批次

- 从 `4394a8f4a00590371a89c9057bad1b91fb51e91d` 接续，核对固定上游 `queue/chain.rs` 的批次步骤，支持 `PendingBatch` 作为链步骤，并返回 `ChainDispatched::Batch`。
- 实际 Artisan Worker 验证首批次直接持久化、批次完成后续链、中间批次、空批次连续推进，以及拒绝首批次的显式延迟。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 14 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-chain-batch/`。链内批次失败、嵌套批次结算及重复交付故障恢复继续登记。

## 类型化链内批次失败和取消

- 从 `3d84fc38f0debdc7054ef51fb0d80edf4257f3ed` 接续，核对固定上游批次终态处理。外层链失败回调传入原始任务错误，续链派发错误也交由链失败回调处理。
- 实际 Artisan Worker 验证批次失败停止外层链并执行两类失败回调、允许失败则继续续链、手动取消则停止续链，且批次 finally 回调仍执行。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 15 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-chain-batch-failure/`。续链派发错误、嵌套批次结算和并发故障恢复仍需专项实际消费者验收。

## 类型化嵌套批次结算

- 从 `0d9ba7ba7d33c120923c58ad0024c0e282ca5728` 接续，核对固定上游批次作为父链成员、子批次标识和终态传播。父批次以子批次 ID 登记一个成员，子批次完成时结算该成员，然后继续父链。
- 实际 Artisan Worker 验证子批次的两个任务各自结算时父批次始终保持正确的待处理数量，子批次完成后父链推进及父批次终态。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 16 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-nested-batch/`。嵌套失败、取消、并发和重复交付仍需专项验收。

## 类型化嵌套批次失败结算

- 从 `5fd9732af311f88b5a1f5e95b5b12e453c0f9b90` 接续，核对固定上游子批次终态传播。子批次首次失败后保留续链中的失败信息，待其成员结算完毕后将子批次步骤在父批次标为失败，并保留原始错误消息。
- 实际 Artisan Worker 验证子批次失败时父成员仍待处理，子批次其他成员跳过后父批次失败计数、允许失败、剩余链跳过及父子回调均正确。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 17 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-nested-batch-failure/`。嵌套手动取消与并发故障恢复继续专项验收。

## 类型化嵌套批次手动取消

- 从 `83d477ff77ec76725b12ce7c8a112430b2816ee6` 接续，实际取消已派发的子批次。验证父批次在子批次未完成时保持待处理计数，子批次成员跳过后结算父成员失败并完成父批次取消，父子 finally 回调各执行一次，剩余链不再派发。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 18 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。日志见 `target/tmp/rel-v01-wsl/lr04-nested-batch-cancel/`。本批为消费者验收，三语文档沿用现有取消契约。并发和重复交付继续验收。

## 类型化批次并发独立消费者

- 从 `a6ad490bb8f9137c1d488b7706aedbf03c1c2518` 接续。通过两轮各四个独立 Artisan Worker 进程消费八个成员，验证成员状态、汇总计数及两个终态回调各执行一次。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 19 项、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项并发专项通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-concurrent/`。动态插入链成员的登记和派发顺序，以及消费者异常退出后的恢复仍需实测。

## 批次结算与 Worker 回归

- 从 `9867ca8c3` 接续。SQL 批次仓储把单次成员更新作为事务重试的输入。结算状态、失败详情、动态链成员和待派发载荷仍在原有事务内处理，Worker 沿用公开队列和 Artisan 入口。
- Rust 1.95.0／WSL2 执行 `cargo test --locked --offline -p openrust-framework --test typed_queue_job --test queue_worker`。类型化队列报告 47 项，Worker 报告 7 项，覆盖 SQLite 实际独立 Artisan Worker、失败和取消、续链、预约到期后的恢复及回调。可选 Redis、Redis Cluster、SQL Server 等消费者未配置对应服务。MySQL 8.4.13 与 PostgreSQL 18.7 另各通过 1 项嵌套批次失败结算，使用同一已构建测试程序的 `typed_nested_batch_failure_settles_parent_after_children_stop --exact`。工作区格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/batch-settlement-*.log`。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 复验消除了批次仓储、队列管理器和 Worker 的 6 项诊断。当前在框架库的短信、调度、时间和工作流各停于 1 项诊断，见 `batch-settlement-clippy.log`。

## 类型化批次动态链登记与 Worker 恢复

- 从 `8cc068fbf7c909be6a908f586bca2cdcd7385b93` 接续，核对固定上游 `payload.rs` 中先结算批次成员再派发后续链的顺序。成员结算、动态新增成员和待派发的后续载荷在同一数据库事务提交。预约恢复复用已记录的载荷，跳过已成功的处理方法。派发或取消结算后清除待派发记录。
- 实际 Artisan Worker 在首次成员事务提交后的 `BatchStarted` 监听器退出，测试将该预约的租约标为过期，再由多个独立 Worker 重新领取。验证新增成员先于执行登记、头任务只执行一次、四个成员成功、两个终态回调各一次且剩余队列与待派发记录归零。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 20 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项故障恢复专项通过，三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-chain-order/`。跨运输层重复交付、派发成功但确认中断、嵌套批次直接派发错误仍需独立验收。
## 类型化批次已结算成员的重复交付

- 从 `b6a9ba8d17040154cd13ba4b6ca26ca17fca8033` 接续，核对固定上游先结算成员再确认预约的顺序。普通类型化成员成功或跳过后先结算，再确认预约。已经结算成功或跳过的成员被重新领取时直接确认预约；需要续链的成员仍先恢复待派发载荷。失败成员的显式重试保留原有路径。
- 实际 Artisan Worker 在第一项成员事务提交时退出。数据库运输层保留原预约，另外模拟重复交付同一载荷，随后恢复消费。两项成员、then/finally 回调均执行一次，批次待处理数、队列及失败队列归零。
- Rust 1.95.0／WSL2 下 SQLite 类型化消费者 21 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-redelivery/`。尚需覆盖跨运输层的重复交付、并发未结算成员与终态回调中断。
## Redis 运输层的类型化批次故障恢复

- 从 `dbe1fc3648b0171494d7627976f3c016370ae462` 接续。新增真实 Redis 运输层消费者，首次独立 Artisan Worker 在批次成员事务提交后退出，等待 Redis 预约租约自然到期；下一 Worker 恢复已登记的动态任务链，再投递相同头任务载荷。
- 验证 Redis 预约状态、关系数据库内批次的成员登记、头任务和两个终态回调各执行一次，四个成员全部成功，Redis 队列、数据库队列、失败队列及待派发记录归零。
- Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 22 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项 Redis 恢复通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-redis-recovery/`。本批为消费者验收，公开三语文档沿用前批。其他运输层、跨连接确认中断与终态回调恢复仍待验收。
## 跨数据库与 Redis 运输层的子批次派发确认恢复

- 从 `ab879ea77bbd2a829692ec79337ee0fd21ed8249` 接续。实际 Artisan Worker 消费数据库队列中的父链头任务，将子批次派发至 Redis，子批次事务提交后的 `BatchDispatched` 监听器退出，源预约未确认。
- 让源预约过期后由后续 Worker 恢复，按已持久化的子批次 ID 复用原定义，确认数据库预约。随后分别消费 Redis 子任务与数据库父链尾任务，验证父子各终态回调及所有处理方法执行一次，批次、待派发记录及两种队列状态正确。
- Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 23 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项跨运输层恢复通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-cross-transport/`。本批为消费者验收，三语文档沿用现有契约。子批次终态传播前的进程中断仍需验收。
## 子批次终态续步的持久化和恢复

- 从 `f868ee92b71a9becfbe4e9ce64855b3b330575cc` 接续。终态成员的结算事务一并保存后续批次传播，父成员结算和剩余任务链派发完成后清除记录；成员重新领取时先恢复待传播记录。嵌套成员重复结算时检查进一步向外层传播的记录。
- 实际 Artisan Worker 在子批次 then/finally 回调执行后退出，源预约仍未确认；让预约过期并恢复消费，验证父批次成员结算、父链尾任务和父子回调各执行一次，两个批次完成，队列与待传播记录归零。
- Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 24 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项终态传播恢复通过。三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-terminal-recovery/`。失败及取消终态传播、回调执行中断、已派发未确认的续步重复交付仍需独立验收。
## 子批次失败与取消终态的续步恢复

- 从 `038903af5855278cc029b5a70b85ca3881bb52e0` 接续。分别通过成功、永久失败和手动取消的真实子批次，让独立 Artisan Worker 在子批次 finally 回调后退出，然后重新领取过期预约。
- 核对失败时原始错误仍传给父批次 catch，允许失败状态、手动取消状态、失败存储、父子终态及待处理计数正确，剩余任务不再执行，已执行回调各一次。
- Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 26 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 3 项终态专项通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-terminal-outcomes/`。本批为消费者验收，三语文档沿用已有终态契约。回调执行中断及续步已派发未确认仍需独立验收。
## 类型化批次回调执行中断恢复

- 从 `d15905dd3aec6141c9f352997d9c5cddc26f92ed` 接续。成员结算事务保存回调顺序、批次快照及原失败消息，逐回调返回后持久化确认，重新领取时先恢复剩余回调再继续批次传播。
- 成功、失败及取消三种子批次分别通过独立 Artisan Worker，在第二个 finally 回调产生副作用后、返回前退出。恢复后检查点已提交的前序回调均一次，未确认的回调补执行一次，其他回调及业务处理方法各一次，父子终态及待处理记录正确。此前批次把副作用发生后退出作为终态续步中断边界，此批明确回调至少一次语义及外部副作用幂等要求。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 26 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 3 项专项通过，三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-batch-callback-recovery/`。续步已派发未确认、并发重新领取及其他队列运输层仍需验收。
## QueueFake 任务及链派发断言

- 从 `9f20db0f3a0d28b7fac1174739e13a55756889f9` 接续，核对固定上游 `crates/queue/src/queue/fake.rs`，实现应用级替身、选择性记录、类型化任务及链断言、派发路由和延迟快照。派发在事务提交后记录，替身绕过防抖缓存及真实队列。
- 实际 HTTP 测试验证外层和内层替身、只选和排除、链与无链断言、正常同步任务处理及释放后恢复。数据库消费者验证提交与回滚、模型删除后仍从派发快照还原及无真实任务入队。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 28 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项模型和事务专项通过，三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-queue-fake/`。PushedBatch、CallbackList、批次查询和取消替身、跨应用隔离与 Artisan 消费者仍待验收。
## QueueFake 批次及回调记录

- 从 `8c985eaeb4f52165916315f85c807515907c85e9` 接续，对照固定上游 `PushedBatch`、`CallbackList`、`JobList::batch`、`Pushed::chain_catch` 与批次查询及取消入口。类型化批次在替身有效时直接记录定义，包括以批次开头的链，任务类型选择不影响批次记录，回调保留派发时模型快照。
- 真实应用消费者通过批次派发、嵌套链、批次取消、回调模型删除后还原、内外替身查找与释放，验证批次成员、选项、回调、无真实队列及无真实批次记录。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 29 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过，三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-queue-fake-batches/`。跨应用隔离、Artisan 消费者与剩余测试入口仍需验收。
## QueueFake 独立应用与 Artisan 消费者

- 从 `30b718f690bd8f75eea9209d1560fa6ba8bd77e5` 接续。两个独立应用注册实际 Artisan 命令，每个应用分别派发同步任务，安装、并存和释放替身时核对各自处理方法与记录数量。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 30 项通过，其中 QueueFake 专项四项通过。日志见 `target/tmp/rel-v01-wsl/lr04-queue-fake-artisan/`。本批为消费者验收，三语文档沿用现有契约。固定上游 `src/testing/queue.rs` 的 RunsJobs、TestJob、TestJobResult 和 TestCallback 继续对齐。
## RunsJobs 单次执行和批次回调

- 从 `b532b5dd4650958a5d6fcd4b67618a5c60780672` 接续，核对固定上游 `src/testing/queue.rs`。实现 `RunsJobs`、`TestJob`、`TestJobResult` 与 `TestCallback`，复用原生队列输入恢复及处理器调用；显式删除与正常完成分别提供断言。单次执行可指定尝试次数及批次，读取追加成员、链编辑和取消意图。回调支持配置测试批次名称、计数和终态。
- 实际测试应用通过成功、释放、链编辑、显式删除、批次追加与取消、失败和三类终态回调验收，确认业务记录符合预期，队列、批次、失败存储均未写入。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 31 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过，三语文档构建与六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-runs-jobs/`。模型恢复、失败类型链、中间件和上下文隔离继续专项验收。
## RunsJobs 模型恢复和处理器边界

- 从 `bab5a314eee72cceeea2d6d3729511f66e0c1d93` 接续。实际测试应用通过最新模型读取、缺失模型删除与显式失败、回调模型恢复、失败钩子不执行、两层中间件和跳过处理器、具名错误类型以及 panic 捕获验证公开断言。
- Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 33 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项模型专项通过。日志见 `target/tmp/rel-v01-wsl/lr04-runs-jobs-boundaries/`。本批为消费者验收，三语文档沿用已有契约。上下文隔离和剩余公开队列契约继续核对。
## RunsJobs 独立执行上下文

- 从 `a60a8533f67edea4bd20218ebd20e59e33cd5b35` 接续，复用 Worker 的 `isolated_scope` 建立独立应用作用域。测试从已活动的调用者上下文连续执行两次任务与一次批次回调，验证每次使用新的日志 Context 并在结束后恢复调用方状态。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 34 项通过，RunsJobs 四项通过。日志见 `target/tmp/rel-v01-wsl/lr04-runs-jobs-context/`。该批实现与验收补足现有单次执行契约，三语文档沿用前批用法。
## 类型化队列事件监听器

- 从 `6b91cb82db8e62b0c371df964cf5f2320d53f37c` 接续，核对固定上游 `crates/events/src/event/queued.rs`。实现 `event::Event<T>`、`QueuedListener`、`Queued<L>` 及类型化派发，注册接入已有事件 Dispatcher 和队列处理器。事务提交后判断 `should_queue`，载荷复用 Queueable 模型持久化和恢复，支持 QueueFake 与 RunsJobs。
- 通过实际应用 Provider、提交和回滚、替身、独立 Artisan Worker 和单次执行入口验证条件入队、模型最新值和无重复派发。
- Rust 1.95.0／WSL2、Redis 8.10.3 下完整 SQLite 类型化消费者 35 项通过，MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过，三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-event-listener/`。当前使用现有 Dispatcher 的 `listen_queued` 注册入口，固定上游事件注册宏、同步类型化监听器及 EventFake 仍须实现和验收。
## 类型化同步事件监听器及事务时机

- 从 `a111113f00fb8c9a621032f42e78094391749005` 接续，对照固定上游 `Listener<E, Args>`、`Dispatcher::listen` 与 `listen_at_dispatch`，通过类型化入口注册至同一个应用事件服务，沿用现有依赖注入、队列及事务提交机制。
- 实际 HTTP 请求及三库事务验证注入服务、事务外注册顺序、立即监听、提交后监听和回滚丢弃。Rust 1.95.0／WSL2、Redis 8.10.3 下 SQLite 完整类型化消费者 36 项通过，MySQL 8.4.13 与 PostgreSQL 18.7 各 1 项通过。三语构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-typed-sync-events/`。接续事件宏、自动发现及测试替身。

## 类型化同步监听器属性宏和 crate 发现

- 从 `dd2abb37594f1ec04c935838d2edee911aef3baf` 接续，核对固定上游事件派生、同步监听器属性及 Dispatcher 发现入口。支持 `#[derive(event::Event)]` 的实例派发、事件和监听器的 `at_dispatch` 属性及指定 crate 的编译期注册发现。
- 实际应用消费者验证重复调用发现入口、不同事务派发时机、回滚及依赖注入。Rust 1.95.0／WSL2 下 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过。Redis 8.10.3 下完整 SQLite 类型化消费者 37 项通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-discovery/`。
- 默认 `app` crate 的启动自动发现、队列监听器宏、编译诊断、后台派发、广播派生、测试替身和应用 Builder 的事件配置仍需继续验收与对齐。

## 模型生命周期与队列恢复

对照固定版 search/src/search/sync.rs 的 SyncRows、dispatch_chunk 和队列防抖派发。搜索任务使用管理器解析的连接及队列，统一提交后处理，匹配的队列替身先于防抖缓存拦截。手动派发失败时按完整配置窗口恢复旧记录，缓存写入返回 false 时中止派发。待实测同步及自定义连接、事务回滚、替身与真实待执行任务共存、超过 300 秒的等待窗口、失败恢复和独立 Worker。未编译、未验收。

参照 7837d40d8 search/src/search/sync.rs 的 listen_to 与 changed，自动索引通过同步监听器消费 Created、Updated、Deleted，直接使用变更快照，提交后才同步。未声明软删除列时保留 Restored 回调。普通 save 与计数器写入从原值补建更新前快照。未编译；待实测主键变化、静默边界、事件替身、回滚、软删除恢复次数、独立队列及错误上报。

对照固定版 events/src/event/mod.rs 的 hold 与 fake 记录时机。声明式 Created、Updated、Deleted 共用 observes_model 和 dispatch_model，匹配的类型化替身不依赖真实监听器。显式事务下普通类型化监听器、队列监听器及替身复用事务提交回调，立即监听器仍在派发时执行。[三库验收](#rel-v01-model-fake-commits)已覆盖无监听器、嵌套回滚和独立事务。显式和隐式事务同时存在及模型替身 only/except 组合仍可补验。

对照 7837d40d8 database/src/model/lifecycle.rs、queue/src/queue/models.rs、events/src/event/mod.rs。新增 model::Created、Deleted、without_events；Created 和 Updated 复用现有主键及连接恢复机制，更新快照只还原声明列名。旧 Updated 原始载荷通过 Listener::wrap_payload 默认方法适配类型化监听器，保留旧监听器输入。[三库模型回归](#rel-v01-model-fake-commits)已通过，非法更新列名的独立载荷用例另验。

## 队列监听器与事件事务时机

对照 7837d40d8 events/src/event/mod.rs 的 hold、__listen_queued 与 queued.rs 的 push。同步和队列监听器共用事件级 at_dispatch 判断，后者不再无条件推迟 should_queue。隐藏注册方法改为可变借用并返回 &mut Self，宏注册传入的已是可变引用。[三库实测](#rel-v01-queued-dispatch-commit)验证普通与立即事件、事务、后台派发及独立 Worker。

## 队列监听器属性宏和独立 Worker 注册

- 从 `924b2daa192b50365d33e44098183407fa6aef64` 接续，核对固定上游 `macros/queue/src/listener.rs`，支持队列函数和固有 impl 声明，复用 Job 属性选项、处理器依赖解析以及 `Queued<L>` 模型恢复。Worker 处理器通过编译期注册独立发现，事件监听器由应用 Dispatcher 发现。
- 实际应用消费者验证条件入队、QueueFake 记录、连接和队列选项，两个独立 Artisan Worker 处理两种声明形式。Rust 1.95.0／WSL2 下 MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项专项通过，Redis 8.10.3 下完整 SQLite 类型化消费者 38 项通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-queued-macros/`。
- 接续扩展钩子的失败、延迟、注入、中间件和去抖等消费者验收，以及默认 `app` 发现、编译诊断、后台派发、广播派生和事件测试替身。

## 队列监听器扩展钩子的 Worker 消费者

- 从 `e00c1cbb1dd393caf076dbfce4f83fc2b1728206` 接续，以现有队列属性宏实际消费者验收延迟派发、连接及队列选择、相同去抖键仅执行最新事件、不同键独立执行、`Inject` 和 `Section` 注入、中间件前后记录及跳过处理，以及失败记录和带原始错误、尝试次数及配置注入的 `failed` 钩子。
- Rust 1.95.0／WSL2 下 SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各 1 项独立 Worker 专项通过。Redis 8.10.3 下完整 SQLite 类型化消费者 39 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-queued-hooks/`。本批为消费者验收，三语文档沿用已验契约。

## 应用事件 Builder 与默认发现顺序

- 从 `221a0cd1ef91ffb647823d11ac861bd63393a868` 接续，对照固定上游 `src/foundation/mod.rs` 的 `with_events` 与 `src/tests/event.rs`。将默认 `app` 发现移至 Provider 启动后、Builder 事件回调和路由装配前。`with_events` 接收类型化 Dispatcher 与最终配置，可连续声明。既有公开清单入口迁为 `with_event_manifest`，同步迁移仓内消费者、三语事件和 Artisan 文档。
- Rust 1.95.0／WSL2 实际名为 `app` 的独立 HTTP 消费者验证两个应用、Provider 注册与启动、自动发现、重复发现及两个 Builder 回调的顺序。既有事件清单 8 项、Artisan 事件 3 项、Artisan 启动 2 项、队列 Worker 7 项测试通过（按各测试配置运行，部分外部驱动在未提供连接时跳过），Redis 8.10.3 下完整 SQLite 类型化消费者 39 项通过，三语构建和六项浏览器检查通过。迁移回归中补齐旧 HTTP 夹具要求的 `app.locale`，修复其 500 响应。
- 日志见 `target/tmp/rel-v01-wsl/lr04-event-builder/`。根应用 `startup` 中的模板发布和重新生成的 Artisan 文档编译消费者仍待复测，本轮隔离 Linux 文件系统余量约 850 MiB，待构建空间恢复后执行。继续事件编译诊断与后台派发、测试替身。

## 事件属性和派生宏编译诊断

- 从 `b32557645921c03be42af47fee81e9f752a71bf2` 接续，核对固定上游 `macros/queue/src/listener.rs` 中无效签名和队列选项检查。补齐未知选项诊断和泛型即时事件限制，验证重复选项、队列和立即派发冲突、无效参数、钩子及去抖选项组合。
- Rust 1.95.0／WSL2 下两个宏单元测试覆盖 32 组非法声明，公开 API 的五项实际编译失败消费者通过，Redis 8.10.3 下完整 SQLite 类型化消费者 39 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-diagnostics/`。三语用法未发生变化。接续后台派发、广播派生及测试替身。

## 类型化事件后台派发及关闭边界

- 从 `f56457e2026e413184fcea496afce7b99242a843` 接续，对照固定上游 `crates/events/src/event/mod.rs`、`src/tests/event.rs` 与应用关闭注册表。实现 `dispatch_background` 和派生实例方法，复用任务作用域捕获与事务提交回调，后台任务脱离事务，复用应用级任务跟踪及取消，初步接入实际 HTTP 服务关闭和顶层 Artisan 终止。
- Rust 1.95.0／WSL2 下 SQLite 两项专项通过，MySQL 8.4.13 与 PostgreSQL 18.7 各一项事务专项通过。验证即时监听也等待提交、回滚释放、关闭时拒绝新的普通派发、在途事务提交后继续派发和超时释放载荷。Redis 8.10.3 下完整 SQLite 类型化消费者 41 项通过。三语构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-background/`。
- 后台任务关闭时限按 `server.shutdown_timeout` 秒（默认 20）处理，当前 HTTP 路径在请求和终止任务结束后开始后台任务等待。整条真实 HTTP／Artisan 关闭路径、错误与 panic 报告、上下文及共享关闭时限仍需验证与收口。继续广播派生与 EventFake。

## 后台事件的真实 HTTP 与 Artisan 关闭消费者

- 从 `174120969c43b35ce16c0195762ff5fae4721935` 接续，分别启动真实 Linux HTTP 服务与顶层 Artisan 子进程。HTTP 收到 SIGTERM 和 Artisan 命令返回后均等待在途监听器，释放监听器后两进程正常退出。监听器通过派发时的日志上下文区分两个入口。
- Rust 1.95.0／WSL2 专项真实进程验收通过，Redis 8.10.3 下完整 SQLite 类型化消费者 42 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-background-process/`。本批为消费者验收，三语文档沿用既有契约。共享关闭时限、错误与 panic 报告及其他作用域数据仍需验收。

## 后台事件异常报告

- 从 `22c92df23cdcfcdc96a378c46624bb620cba037c` 接续，复用框架的 panic 捕获边界与应用异常报告逻辑，后台任务在报告完成后才结束，保留原始监听器错误、panic 消息及源码位置。
- Rust 1.95.0／WSL2 的专项异常替身消费者通过，既有异常替身套件 21 项通过（外部驱动按现有配置），Redis 8.10.3 下完整 SQLite 类型化消费者 43 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-background-errors/`。共享关闭时限仍待收口。

## HTTP 请求与后台事件共享关闭期限

- 从 `0173a60817f8c62257e964edbb49e73051445520` 接续，按固定上游 HTTP 关闭等待与 cut-off 行为，从关闭信号起计算统一时限，覆盖请求、终止回调和后台事件等待。期限耗尽时取消活跃请求和后台任务，并按上游规则保留最后一秒资源释放窗口。
- Rust 1.95.0／WSL2 的真实 HTTP 子进程使用一秒期限，验证在途请求返回 503、请求和后台载荷均释放并正常退出。原正常 HTTP 与 Artisan 等待消费者、完整 SQLite／Redis 类型化消费者 43 项及三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-shutdown-deadline/`。维护预渲染 HTTP 入口及其他长连接边界需继续验收。

## 维护预渲染 HTTP 服务关闭期限

- 从 `0485d5fb809d05acae701f712bd957e7ae41d0f4` 接续，正常 HTTP 服务与维护预渲染入口复用关闭期限、后台任务取消及请求释放机制。独立进程先实际读取启动期间的预渲染页面，解除维护后让请求与后台监听器保持在途，发送 SIGTERM 并验证一秒期限、503 响应、两类资源释放和正常退出。
- Rust 1.95.0／WSL2 的维护预渲染回归两项、完整 SQLite／Redis 类型化消费者 43 项通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-shutdown-prerender/`。现有三语文档关闭期限契约继续适用，其他长连接边界保留后续验收。

## 类型化广播事件派生

- 从 `fd100c0e6426c1a09295d34a5b009148a456b65a` 接续，对照固定上游事件派生与 `broadcast::Broadcast`、`Channel`、编译期广播注册入口。支持立即及队列广播、公开字段序列化与 skip/rename、具名频道模板、手动频道实现和提交后广播，沿用既有广播驱动及持久化队列处理器。
- Rust 1.95.0／WSL2 的真实广播记录器及 Artisan Worker 验证三个频道、公开载荷、回滚及提交后投递，广播套件四项通过，SQLite／Redis 类型化消费者 43 项通过，三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-broadcast/`。测试夹具隐藏字段产生 dead_code 警告，待下批消费者覆盖。
- 固定上游 `PendingBroadcast` 选项、广播配置默认队列、Inertia 属性、EventFake 和 BroadcastFake、模型频道占位与无效声明/载荷、实际 HTTP 消费者仍待继续核对和验收。

## 类型化广播投递选项与 HTTP Socket ID

- 从 `a303ebcf6ccd89034ddb624dfe0c3023b9ab7669` 接续，对齐 `broadcast::event`、`PendingBroadcast`、`to_others`、`except_socket`、`via`、`on_connection` 和 `on_queue`。广播配置提供队列默认值。当前请求元数据保留 `X-Socket-ID`，允许处理器独占请求时解析排除选项。
- Rust 1.95.0／WSL2 的实际 HTTP、广播记录器与数据库队列消费者验证合法和非法 Socket ID、显式及默认队列、丢弃待派发值无副作用。广播套件五项、SQLite／Redis 类型化消费者 43 项及三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-broadcast-options/`。
- 隔离文件系统首次构建耗尽，经项目守卫执行 `cargo clean -p openrust-framework` 回收 6.6 GiB 编译产物后重新验收通过。继续 Inertia、广播及事件替身、剩余诊断和模型占位验收。

## 类型化广播的 Inertia 实时属性

- 从 `22889618a38a35f2691c87a0cc9df47f1754500a` 接续，对齐 `Broadcast::broadcast_props`，复用已存在的 Inertia 实时属性协议合并机制，拒绝非对象属性和属性生成失败。
- Rust 1.95.0／WSL2 下启用 `inertia` feature 的广播实际消费者七项通过，其中即时及真实 Artisan 队列投递携带一致属性载荷。关闭 feature 的广播套件五项、SQLite／Redis 类型化消费者 43 项、三语构建和六项浏览器检查均通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-broadcast-inertia/`。继续事件和广播测试替身及剩余诊断。

## 类型化事件测试替身

- 从 `9a0071c35b93a9da8e05f72bc66eec8704d25c5d` 接续，核对固定上游 `crates/events/src/event/fake.rs` 和 `tests/event_fakes.rs`，实现应用级 `event::fake()`、`EventFake`、类型选择、快照及七类派发断言。验证事务提交、回滚以及 `at_dispatch`、后台准入和嵌套替身恢复，拦截类型化广播及监听器。
- Rust 1.95.0／WSL2 的 SQLite 专项一项、MySQL 8.4.13 和 PostgreSQL 18.7 各一项通过。SQLite／Redis 8.10.3 完整类型化消费者 44 项通过，两个由独立进程消费者启动的 fixture 保持 ignored。广播消费者六项、三语文档构建及两种部署路径的六项浏览器检查通过，改动 Rust 文件格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-fake/`。
- 初次专项执行发现 debug 异步派发栈溢出，缩小派发 Future 大小后重跑通过。继续核对 HTTP／Artisan 应用隔离、并发与失败断言诊断、BroadcastFake、模型频道占位和编译诊断。

## 类型化事件替身的 HTTP 与 Artisan 消费者

- 从 `29abbb7235d2f310a3d9e678cb536b089db739a5` 接续，验证同应用 HTTP 同步／后台事件与 Artisan 派发共享记录、两个独立应用隔离、非顺序释放及谓词重入。失败断言补充实际记录类型与匹配数量，专项实际捕获失败诊断。
- Rust 1.95.0／WSL2 专项一项及完整 SQLite／Redis 类型化消费者 45 项通过，两个独立进程 fixture 保持 ignored。三语文档构建、两种部署路径六项浏览器检查及改动 Rust 文件格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-event-fake-isolation/`。继续 BroadcastFake、并发及剩余失败路径。

## 类型化广播测试替身

- 从 `05a1f7ebbb754de6e3801ffc54c2c24ca085c666` 接续，核对固定上游 `crates/events/src/broadcast/fake.rs` 与 `tests/broadcast.rs`。实现类型化广播的 `broadcast::fake()`、`BroadcastFake`、`Broadcasted`、按类型及名称查询、断言与嵌套恢复。验证实际监听器继续运行、事务提交与回滚、广播和队列连接异常、事件替身优先拦截、广播负载及频道和 Socket ID 元数据。
- Rust 1.95.0／WSL2 下关闭 Inertia feature 的广播消费者七项、完整 SQLite／Redis 类型化消费者 45 项、三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-broadcast-fake/`。匿名广播入口、独立应用、并发及启用 Inertia feature 的替身验证继续开放。

## 具名频道消息

- 从 `be5bbfca9a8b0b6dfda77ebc305ec484bca0f601` 接续，核对固定上游 `crates/events/src/broadcast/anonymous.rs` 和 `tests/broadcast.rs`。实现 `broadcast::public`、`private`、`presence`、`PendingChannel`、`PendingSend` 与延迟序列化。复用类型化广播投递、连接和 Socket 选项及广播替身，具名消息无本地事件身份。验证非法频道、名称、Socket、连接和非对象载荷、未轮询 Future、提交与回滚、真实 HTTP 及队列 Worker。
- Rust 1.95.0／WSL2 下广播消费者八项、SQLite／Redis 类型化消费者 45 项、三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-broadcast-anonymous/`。继续 Inertia feature、跨应用与并发、模型频道占位和相关失败路径验收。

## 广播替身的并发、隔离及 Inertia 组合

- 从 `647f87cf0a587185ad91e53b36ca0789a7d2d3e0` 接续。类型化及具名频道广播在派发时解析并校验广播连接，随投递任务固定连接名称。两个 HTTP 服务实例的并发消费者验证同一应用共享记录、不同应用独立投递及非顺序释放恢复，Inertia 组合验证假记录与真实投递的实时属性一致。
- Rust 1.95.0／WSL2 下关闭 Inertia feature 九项广播消费者和启用 feature 十一项广播消费者均通过，三语文档构建及六项浏览器检查、Rust 格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-broadcast-isolation/`。继续模型频道占位及剩余失败路径。

## 模型频道占位与广播声明诊断

- 从 `89ed2f08a125f2addf52c143da09c10a5e4a1522` 接续，核对固定上游 `crates/http/src/broadcast/mod.rs`、`macros/queue/src/event.rs` 及广播文档。类型化模型频道占位使用本仓 `UrlRoutable` 路由键，保留现有 RouteModel 与 Display 解析。实际数据库加载具有自定义 slug 路由键的模型，验证私有模型字段参与频道插值且不进入公开载荷。
- Rust 1.95.0／WSL2 下广播消费者十项、宏测试十二项、完整 SQLite／Redis 类型化消费者 45 项、三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-broadcast-model/`。继续广播失败路径及其他 LR-04 公开契约。

## 类型化广播条件及失败路径

- 从 `7ca1575c463093284c5860e7b84354aaf98195a1` 接续，核对固定上游 `tests/broadcast.rs` 的条件广播及驱动与监听器失败顺序。修正无活动事务时的广播失败诊断，直接保留广播原始错误。实际消费者验证条件关闭、无频道、无效载荷、驱动错误阻止本地监听器、监听器失败后已成功投递的广播仍然有效。
- Rust 1.95.0／WSL2 下广播消费者十一项、SQLite／Redis 类型化消费者 45 项、三语文档构建及六项浏览器检查、Rust 格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-broadcast-failure/`。

## Task 进程内并发与超时

- 从 `d4423dbcde933303f30a68cde31a7ca10761ad69` 接续，核对固定上游 `src/task.rs`、`crates/core/src/task.rs` 与 `crates/core/src/clock.rs`。增加 `task::join!`、`try_join!`、`select!`、`map`、`sleep`、`timeout` 和 `TimedOut`。复用 Tokio 与 Jiff 时间类型，保留调用任务作用域及输入顺序。
- Rust 1.95.0／WSL2 两项专项消费者通过，验证并发上限、错误取消、非 Send 局部任务、实际 HTTP 正常响应与 504、超时错误的类型化时限。三语文档构建及六项浏览器检查、Rust 格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-task-api/`。后台任务与 Ticks 继续开放。

## Task 后台任务

- 从 `f9bf53e80e540ab9e982d05f20df8d5963f93b81` 接续，按固定上游 `crates/core/src/task.rs` 的后台任务契约实现 `task::background`，复用后台事件的应用作用域、异常报告及关停等待。关停期间拒绝新增普通后台任务并返回 503。
- Rust 1.95.0／WSL2 下 Task 消费者三项通过，覆盖实际 HTTP、异常及 panic 报告、等待完成和关停拒绝。后台事件回归四项通过，包含实际 HTTP／Artisan 进程和关停取消。三语文档构建、六项浏览器检查及 Rust 格式检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-task-background/`。

## Ticks 注册与具名执行

- 从 `86f29ca8bd39d676ce8c503320f35ccabe0a52cb` 接续，核对固定上游 `crates/core/src/task/ticks.rs`、`foundation/hosting.rs` 与 `tests/tasks.rs`，实现 Ticks、Tick、Host、应用 Builder 和 Registrar 注册及 `Application::tick`。使用应用容器注入服务，具名执行返回错误及 panic。配置校验随本仓异步启动执行。
- Rust 1.95.0／WSL2 下五项 Task 消费者通过，覆盖 Provider／Builder 注册、具名执行、失败与 panic、零间隔以及缺失服务的启动拒绝。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-ticks-register/`。HTTP、Worker 与长运行命令中的周期执行及关停回调继续开放。

## HTTP 周期任务生命周期

- 从 `5d37e913ee33710292a540bcc85fe882a342fd75` 接续，实现 HTTP Host、周期循环、立即运行、条件筛选、抖动、关停停止接收与最终回调。预渲染路径在应用启动完成后开始周期任务，共享既有 HTTP 关停期限和后台任务状态。
- Rust 1.95.0／WSL2 六项 Task 消费者通过，包含独立 HTTP 进程的 Host、重复执行、不重叠及 SIGTERM 后等待在途任务和最终回调。后台事件四项实际消费者及三语构建、六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-ticks-http/`。继续 Worker 与长运行命令接入。

## Worker 与长运行命令的 Ticks

- 从 `75b91138a43c649d76192276f361a3046f4df6fc` 接续，实现终端 Worker 的 Host、连接及具名队列和 `with_ticks` 命令定义及闭包注册入口。真实独立进程验证 Worker 与长运行命令周期执行和关停回调，普通终端命令不启动周期任务。
- Rust 1.95.0／WSL2 七项 Task 消费者、四项后台事件回归及三语文档构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-ticks-terminal/`。

## 原生 Process 构建器

- 从 `2a6bcff9391574ccdd3a519b169daff2084618cb` 接续，核对固定上游 `src/process.rs` 和 `crates/schedule/src/process/mod.rs`。实现原生 `process::Process`、`process::run`、字面参数、显式 Shell、应用根路径和相对路径、环境及输出选项。已有门面通过 `support::facades::Process` 或 `process::ProcessFacade` 调用，内部使用者已迁移。
- Rust 1.95.0／WSL2 的进程消费者二十项通过，包含真实原生构建器的应用路径与字面参数、既有进程和测试替身回归。三语构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-native/`。继续原生测试替身、运行中进程与失败类型契约。

## 原生 ProcessFake

- 从 `d1be5dda9a6dddddf77badd54540785ae07b439b` 接续，按固定上游 `crates/schedule/src/process/fake.rs` 与 `mod.rs` 实现应用级替身、字符串及闭包结果、序列、Invocation 记录与顺序断言。支持嵌套恢复、拒绝未匹配命令、显式空输入与 Shell 引号。超时在等待时返回并保留输出，启动失败在 start 返回，原生替身输出按行回调。
- Rust 1.95.0／WSL2 的进程消费者二十一项通过，含应用隔离、默认及严格替身、序列耗尽、启动失败、超时逐行输出，以及既有 Artisan 和真实进程回归。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-fake/`。RunningProcess、结构化失败类型及公开 Debug 契约仍开放。

## 原生 RunningProcess 与 Chunks

- 从 `cd4ecd62e809406d1b07bc3e6484a3a142aa9d88` 接续，核对固定上游 `crates/schedule/src/process/running.rs`，在既有进程驱动上接入单次异步输出流、逐块等待、命令显示、PID 保留及 Unix 信号入口。旧 Factory／PendingProcess 消费者继续使用 InvokedProcess。
- Rust 1.95.0／WSL2 下进程消费者二十三项通过。Artisan 信号回归首次 HTTP 返回 500，定位其独立测试应用缺少 web 中间件所需的应用密钥及会话配置，补齐测试配置后 CLI 与实际 HTTP 双场景通过。三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-running/`。结构化进程结果与错误类型仍开放。

## 原生 ProcessResult 与错误类型

- 从 `ece8ff0b88f66d7e66ed637968d4347bd5d86042` 接续，核对固定上游 `crates/schedule/src/process/result.rs`，实现原生结果的命令行、可选退出码、文本及字节输出与结构化失败和超时类型。Factory、门面及相关类型显式使用 `FactoryProcessResult`，保留既有行为。
- Rust 1.95.0／WSL2 进程消费者二十四项及错误转换二十九项通过，含真实进程非零退出、总超时、空闲超时及模拟启动失败。修正两处测试竞态，分别按输出流类型断言信号消费者及等候分离进程写完标记。三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-result/`。原生进程剩余 Debug、平台及边界行为继续开放。

## 原生进程 Debug 契约

- 从 `8f0c5de1d8837fbc287caba670ed1b19cb538703` 接续，按固定上游补齐 Process、Invocation、FakeHandler 和 ProcessFake 的 Debug 实现。进程配置与调用记录包含命令、路径、时限和环境名称，省略环境值及输入。
- Rust 1.95.0／WSL2 进程消费者二十五项通过，三语构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-debug/`。剩余平台与边界行为继续开放。

## 原生进程安静模式与空闲时限

- 从 `56260ff6b9c5a2b60e927e12a22803f16e558d06` 接续，按固定上游进程驱动实现安静模式依然交付输出块及跟踪空闲时限，补齐模拟空闲超时和启动失败的命令及路径上下文。
- Rust 1.95.0／WSL2 进程消费者二十六项通过，三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-boundaries/`。UTF-8 流边界与其余平台验收继续开放。

## 原生进程 UTF-8 输出边界

- 从 `b0dbf722e35669e03f00089d8c5a6e80a1348b5c` 接续，按固定上游进程驱动分别缓冲标准输出和标准错误的跨读字符，流结束时交付剩余字节，保持最终原始字节与既有 Factory 回调行为。
- Rust 1.95.0／WSL2 进程消费者二十七项通过，包含真实子进程的跨次读取字符及不完整尾字节，三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-utf8/`。其余平台与进程契约继续开放。

## 原生进程错误调用位置

- 从 `e17962ec295b1faf1350bbe3d5366f997c8cb42f` 接续，按固定上游在原生 run、start、wait 和 stop 入口记录调用方位置，保留原始错误类型。
- Rust 1.95.0／WSL2 进程消费者二十八项通过，包含模拟启动失败和超时的消费端位置断言。三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-callers/`。剩余平台行为与进程日志契约继续开放。

## 原生进程日志

- 从 `836f3e3c6524ba196342b785e124587e4cf4f8bc` 接续，按固定上游在应用任务上下文中执行原生驱动，并在正常结束时记录程序名、退出状态及耗时，省略参数。
- Rust 1.95.0／WSL2 进程消费者二十九项通过，包括真实子进程的跟踪事件及参数隐去。三语构建和六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-logging/`。剩余平台与进程契约继续开放。

## 原生进程 HTTP 与后代进程消费者

- 从 `9de7a1c2b9cea415a7f1e8965adcb1721d805b22` 接续，按固定上游进程消费者用例验证两个独立应用的 HTTP 请求并发使用各自的进程替身，以及真实子进程正常结束后及时关闭输出流。
- Rust 1.95.0／WSL2 进程消费者三十一项通过。日志见 `target/tmp/rel-v01-wsl/lr04-process-consumers/`。异步启动钩子契约和剩余平台行为继续开放。

## 原生进程替身的 PID 与断言位置 {#native-process-fake-contracts}

2026-12-27 从 `2460a1584` 接续。固定 Laravel Rust 的 `RunningProcess::id()` 只返回真实系统 PID，替身返回 `None`。`ProcessFake` 的命令存在及缺失断言以上游调用点报告失败。OpenRust 基线通过旧式 Factory 安装带编号的替身后，原生句柄返回模拟编号 `314`；实际应用异步启动回调触发断言时，诊断指向框架的 `fake.rs`。原生句柄现在读取操作系统登记的 ID，两条断言将调用位置交给既有断言检查。旧式工厂仍提供配置的模拟编号。 [固定进程 PID](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/process/running.rs#L94-L106) · [固定存在断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/process/fake.rs#L137-L149) · [固定缺失断言](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/crates/schedule/src/process/fake.rs#L220-L229)

Windows x64、Rust 1.99.0 经守卫执行 `cargo +1.99.0 test --locked --offline --no-fail-fast -p openrust-framework --test processes --test http_client`，进程 14 项、HTTP 客户端 51 项通过，独立追踪夹具由父用例调用。真实 Windows 子进程关闭输出后保留原 PID、完整输出和退出码。启用旧式替身时，原生句柄保留输出，旧式句柄仍读到模拟编号；两种失败断言均由应用启动回调报告测试源码位置。框架库及两个测试目标严格 Clippy、修改文件格式、三语正文和差异检查通过。日志为 `target/tmp/artisan-db-sqlsrv/native-process-fake-contracts-baseline.log` 和 `target/tmp/artisan-db-sqlsrv/native-process-fake-contracts-and-loopback.log`。

## 应用异步启动钩子

- 从 `3d2bd40f800776d1fa91c6f010526501d21186bd` 接续，核对固定上游 `src/foundation/mod.rs` 的异步 `booted`。钩子接收应用共享容器，在 Provider 启动后按登记顺序执行并等待完成，支持空值及应用错误。原同步入口迁移至 `booted_sync`。
- Rust 1.95.0／WSL2 框架消费者 81 项和应用服务解析 4 项通过，隔离 Redis 专项一项保持忽略。覆盖实际启动钩子执行进程、服务解析、失败中断与重复启动门禁。既有本地化测试夹具补齐显式 locale 后通过。三语文档构建及六项浏览器检查通过。日志见 `target/tmp/rel-v01-wsl/lr01-async-booted/`。

- 在同批提交 `72d18a63fc7a0f721d9a45c6ef7ececb1be7b31d` 上单独启动 Redis 8.10.3，使用隔离环回连接执行先前忽略的具名连接重建、自定义连接器、旧连接句柄和事件回归，一项通过。日志见 `target/tmp/rel-v01-wsl/lr04-redis-connection-regression/consumer.log`。

## 原生 Context 数据与作用域

- 从 `3a922cb4a6b3c524a35132ebe32cddec7b9b1e5b` 接续，核对固定上游 `crates/core/src/context/{mod,values}.rs`。实现 `openrust::context` 的类型化公开及隐藏值读写、存在判断、删除和公开快照，以及 `Context::current`、`scope` 和 `is_request`。复用现有日志 Repository 与任务作用域租约，保留既有日志 Facade 的 JSON null 契约。
- WSL2／Linux x86_64、Rust 1.95.0 下 `cargo test --locked --offline -p openrust-framework --no-default-features --test log_context` 5 项通过，覆盖真实 HTTP 内的类型不匹配、JSON null、序列化失败、隐藏数据、独立 Tokio 任务传递与重复请求隔离。修复既有测试的测试应用初始化及自动 request_id 字段断言。
- `--test task_api --test native_logger` 10 项通过，2 项子进程夹具按既有消费者启动。三语文档构建、两种部署路径的六项浏览器检查均通过。日志见 `target/tmp/rel-v01-wsl/lr04-native-context/`。
- `once`、`once_for`、`Context::part`、跨应用嵌套作用域与 Worker／Artisan 专项消费者及 macOS 本机复验仍待核对。

## 原生 Context 记忆化函数

- 从 `fcd37459237eaee2323b1547183afb3dc4660a4c` 接续，核对固定上游 `crates/core/src/context/once.rs`，新增根级和 context 模块的 `once`、`once_for`，由现有应用执行作用域持有记忆化状态，并发等待采用弱引用共享计算，错误值可缓存，全部取消及 panic 后允许重试。
- Rust 1.95.0／WSL2，`cargo test --locked --offline -p openrust-framework --no-default-features --test log_context --test task_api` 共 14 项通过，两个子进程夹具由实际消费者启动。验证 HTTP 重复请求、捕获作用域并行共享、键和错误隔离、取消及 panic 重试。三语文档构建及两个部署路径共六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr04-context-once/`。
- 属性宏 `#[openrust::once]`、非捕获闭包的编译失败、`Context::part` 及剩余跨作用域和平台验收继续接续。

## 原生 once 属性宏

- 从 `a60478cb0bdad36fd3e0abfa6a9b6dba5b8566ee` 接续，核对固定上游 `macros/core/src/once.rs`，新增根级属性宏，实现按所有参数组合记忆化结果、参数解构、关联函数及借用参数诊断。
- WSL2／Linux x86_64、Rust 1.95.0，`cargo test --locked --offline -p openrust-routing-macros --lib` 13 项，框架 `--no-default-features --test log_context` 8 项，`--doc context::memo::once` 编译负例 1 项均通过。首次负例仅创建未执行 Future 未触发泛型实例化，改为实际 await 后验证捕获变量被拒绝。三语文档构建和六项浏览器检查通过，日志 `target/tmp/rel-v01-wsl/lr04-context-once-attribute/`。
- 基于 `c2edeabb8` 简化 `once` 属性宏的静态生命周期判定，`cargo test --locked --offline -p openrust-routing-macros` 复验 13 项通过。全仓严格 Clippy 已通过路由宏并推进到框架库，记录 11 项诊断，分布于批次仓储、请求上下文、短信、队列、调度、时间和工作流。日志见 `target/tmp/rel-v01-wsl/lr02-route-stack/{once-macro-tests,continuation-clippy}.log`。
- 复查 `Context::part` 实际为固定上游内部 `App::part`，其应用部件由内部路由、视图等消费者使用，按实际公开入口继续核对。独立 Artisan／Worker、跨应用嵌套和平台复验待完成。

## 原生 Application 执行作用域

- 从 `f947aa97ae1c47ad5d937670689e17568a03c39a` 接续。固定上游 `crates/core/src/foundation/mod.rs` 的 Application::scope 每次创建独立 Context。本地原来的同应用嵌套调用复用作用域，按基线迁为每次独立容器和 Facade 作用域。需要共享执行状态的调用方使用 `Context::current().scope`，框架内部用于复用已有生命周期的 scope 机制仍用于相应内部入口。
- 关联请求上下文身份与实际应用执行作用域，捕获和重放时恢复对应请求及日志来源。HTTP 消费者在同一应用嵌套 Application::scope 并往返切换两个捕获作用域，验证上下文数据、记忆化结果与 is_request 的一致性。
- WSL2／Linux x86_64、Rust 1.95.0，`--test log_context --test native_logger --test task_api` 19 项通过（2 子进程夹具由真实消费者启动）。数据库默认连接跨作用域及 RunsJobs 调用方上下文恢复各 1 项通过。三语构建、两种部署路径六项浏览器检查通过。日志 `target/tmp/rel-v01-wsl/lr04-context-isolated-scope/`。
- Application::scope 的上游自动 boot 和异步回调签名仍归 LR-01 启动契约核对。Context 的独立 Artisan／Worker 新接口、跨应用专项和 macOS 复验继续接续。

## 原生 Context 独立终端消费者

- 从 `8ea641cc42b42c6a0515f4a46f01e81d971cd463` 接续。跨应用嵌套捕获作用域验证公开值和记忆化结果恢复。在独立 Artisan 进程验证公开及隐藏值、异步任务传递、嵌套 Application::scope 和命令退出。
- 独立 SQLite 数据库 Worker 同进程领取两份任务，验证派发时数据的公开及隐藏值恢复、每次任务独立记忆化、捕获任务上下文及实际数据库记录，确认任务队列与失败表均为空。
- WSL2／Linux x86_64、Rust 1.95.0，`--test log_context` 11 项通过（1 个独立 Artisan 夹具由实际消费者启动），`--test typed_queue_job native_context_values_and_memos_are_isolated_in_an_independent_worker` 与既有独立 Worker 模型恢复专项各 1 项通过。日志 `target/tmp/rel-v01-wsl/lr04-context-terminal/`。沿用已验收的三语 Context 文档，macOS 及最终交付组合仍待复验。

## Application 作用域的惰性启动

- 以 `bdcec29ce89650aa833403d19c453e2a2bd3cea9` 为基点。固定 v0.3.0 的 `Application::scope` 在首次调用时启动应用并执行 `AsyncFnOnce`，启动失败时 panic，显式 `boot().await` 返回错误。OpenRust 复用 `Application::resolve` 已有的惰性启动路径，并允许直接传入 Future。仓内调用均使用泛型推断，显式类型参数的下游调用可改用推断。旧版 `origin/v0.x`（`6d1a81924451e15f595f68c8dfb520ad6d6c44cf`）的 foundation 只有 scoped 容器注册入口。 [固定上游作用域](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L165-L183) · [固定上游消费者](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/tests/context.rs#L111-L154)
- WSL2 Linux x86_64 和 Rust 1.95.0 经构建守卫运行 `cargo test --locked --offline --no-fail-fast -p openrust -p openrust-framework --test application_resolve --test log_context --test task_api --test schedule_clock`，38 项通过，进程夹具由消费者启动。未启动的应用使用借用异步闭包解析处理器链接，另一并发作用域直接传入 Future 并解析 Registrar 服务，两者共用一次启动且上下文隔离。配置失败保留原诊断，回调未执行，显式启动返回对应错误。独立 Artisan、HTTP 与队列 Worker 的现有消费者均通过。
- 独立 SQLite Worker 的 `--test typed_queue_job native_context_values_and_memos_are_isolated_in_an_independent_worker -- --exact`、Docker Redis 的 `--test scheduling artisan_instances_coordinate_overlap_election_and_interrupt_on_redis -- --exact` 各通过 1 项。三语站点构建和两种部署路径的六项浏览器检查通过。日志位置为 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/context-scope-*.log` 及 `target/tmp/rel-v01-wsl/lr02-route-stack/context-scope-v030-docs.log`。应用部件按各自公开入口继续核对，macOS 和最终平台仍待复验。
- 实现及验收提交 `e4f6ddec8b23d7191e396aca3919519fc9e0ee37` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

## 应用 Provider 清单

- 实现及验收提交 `5b26091d0d39f7be07787aad37270974f7d30e98` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

- 从 `a01b5be5c775da432c4f7a06e52e432c8f7ecc34` 接续。固定 v0.3.0 的 `Application::providers().names()` 可在启动前读取包与应用 Provider 的有序类型名。OpenRust 复用实例装配和按实际类型去重的流程。清单沿用包优先与首次注册优先的规则，延迟 Provider 使用底层类型名。旧版的 `providers(config)` 用于构建输入。Builder 的闭包式添加入口仍待单独核对。 [固定上游清单](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/provider.rs#L149-L217)
- WSL2 Linux x86_64、Rust 1.95.0 经构建守卫运行 `cargo test --locked --offline --no-fail-fast -p openrust --test container_registrar --test deferred_lifecycle --test extension_lifecycle`，24 项通过。包清单和应用注册使用重复类型，验证依序去重、自定义诊断名和底层延迟类型名。HTTP 返回同一清单，延迟 Provider 在请求结束后仍保持未加载。Artisan 装载该 Provider 后返回相同清单。为既有 HTTP 装饰器夹具补充应用语言，真实 TCP 复验通过。三语站点与两种部署前缀的 6 项浏览器检查通过。日志为 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/application-providers-tests-final.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/application-providers-v030-docs.log`。

## Builder 闭包注册 Provider

- 骨架静态检查的 Inertia 条件编译冲突已修复并复验。 [Inertia 骨架静态检查](../00-02/lr-01-macos-skeleton.md#inertia-骨架静态检查)

- 实现及验收提交 `ac298b34a996a9d7633940320b1f7b1ca38f4d0d` 已推送至 `origin/master`，经 `git ls-remote origin refs/heads/master` 核实。

- 基于 `a6edebd85cbba287fad76a079040e407440e3306`。固定 Laravel Rust 用 `with_providers` 接收闭包，OpenRust 沿用与 `with_routing_config` 相同的命名方式，使用 `with_providers_config` 追加注册。当前 `with_providers` 接收盒装实例。Rust 1.95 的编译探针显示，将两个签名放在同一个泛型入口会使无类型注解的闭包和 `vec![Box::new(...)]` 无法按原样推断。闭包内用 `ProviderRegistrar::add` 或 `extend`，统一进入既有注册、去重及延迟加载流程。根骨架使用闭包从 `bootstrap/providers.rs` 读入实例，`make:provider` 与 Fortify 安装器所用的向量文件结构继续可用。 [固定上游 Builder](https://github.com/laravel/rust-framework/blob/e67594d1f2f941b69cd873c1f20aee96cce907c7/src/foundation/mod.rs#L503-L509)
- WSL2 Linux x86_64、Rust 1.95.0，经构建守卫运行 `cargo test --locked --offline --no-fail-fast -p openrust --test container_registrar --test deferred_lifecycle --test extension_lifecycle --test starter_testing --test application_skeleton`，28 项通过。覆盖两种入口混用时的包优先顺序与底层类型去重、HTTP 与 Artisan 清单、延迟加载、SQLite 骨架测试和默认 Provider 装配。骨架静态用例 `default_application_does_not_ship_optional_package_configuration` 因 `app/http/middleware/mod.rs` 的 Inertia 条件编译断言失败。基点已经包含该文件和断言。真实 `main artisan make:provider` 生成并登记 Provider，`route:list --json` 包含健康路由。三语站点构建和两种部署前缀的六项浏览器检查通过。日志为 `target/tmp/rel-v01-wsl/lr04-schedule-declarations/provider-builder-{tests,consumer}.log` 和 `target/tmp/rel-v01-wsl/lr02-route-stack/provider-builder-v030-docs.log`。

## 队列批次写入、清理与迁移（2026-12-17）

- Windows x64 补验已有库升级。用 `803ba3d61` 的独立程序在隔离 MySQL 8.4.13 和 MariaDB 11.8.10 建库，再用 `e91fb9f81` 的 Rust 1.99.0 测试构建重跑迁移。两个数据库均保留三条既有账本记录和旧 `TEXT` 列。执行三语队列指南中一致的扩列和索引 SQL 后，两个字段变为 `LONGTEXT`，保留原空值约束、既有失败 ID 和空选项，并可写入 70,000 字节的选项，`failed_at` 成为索引首列。迁移重跑和数据库 Worker 均退出 0。探针使用两个独立程序文件，MariaDB 夹具使用本机 `11.8.10-noble` 标签。证据在 `target/tmp/rel-win-p0-04-e91fb9f81/{verify_batch_upgrade.py,mysql-upgrade-retry.log,mariadb-upgrade-retry.log}`。

- 基于 `5648fedb7` 的隔离源码，保留默认四表及失败 ID 兼容字段。核对固定版 Rust 骨架迁移、队列文档和批次测试。普通与类型化结算只写变化字段。清理保留行锁、完整解码和事务，在每组至多 200 个批次内按 ID 集合删除成员和主记录。
- 经根构建守卫运行 `tests/migrations.rs`、`tests/job_batches.rs`、`tests/schema_comments.rs` 选定入口。SQLite 5 项、MySQL 8.4.13 与 PostgreSQL 18.7 各 4 项通过。覆盖改名后的独立迁移、成员表冲突、真实账本、批次派发、2,000 个失败 ID、70,000 字节选项、199／200／201 条清理边界。SQLite 触发器验证计数更新不触碰 JSON、主表删除失败回滚成员。MySQL 复用库时注释测试多出账本表，改用独立容器后通过。
- MySQL 隔离探针验证 1,500 个 UUID 可写入 TEXT，1,700 和 2,000 个报 1406。LONGTEXT 全部成功，旧表升级保留 JSON 和 NULL。三库 10,000 行简化样本的 EXPLAIN 对少量过期失败记录均选择 failed_at 索引，未为领取和批次另加索引。没有测量生产吞吐量。
- `cargo test --locked -p openrust-framework --features redis --test typed_queue_job -- batch --test-threads=1` 配置独立 Redis 8 及强制 Redis 环境后 20 项通过。未开启该 feature 时三项 Redis 路径报驱动不可用。工作区格式、受影响目标严格 Clippy、18 语 162 条注释键检查、三语站点构建、Chrome 双前缀 12 组浏览器与 6 组导航检查通过，每前缀 6,723 个锚点。日志在 `target/tmp/qopt/`。未验 MariaDB、全工作区测试及母语审校。
