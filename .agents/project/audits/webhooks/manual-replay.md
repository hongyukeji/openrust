# Webhook 接收耗尽诊断与受控重放

## 保留的接收凭据修订 {#retained-credential-revisions}

2026-12-26。固定 Spatie 仓储仅按名称保存当前配置。OpenRust 继续用当前配置处理实时 HTTP，另从部署配置按范围、名称、修订读取有期限的历史凭据引用。移除具名配置或更改归属后，旧修订失效。可选的 `require_replay_revision` 在应用授权通过后检查，覆盖申请、扫描和 Worker；仍由应用执行当前授权与紧急撤销。[固定 Spatie 仓储](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookConfigRepository.php)

Windows x64、Rust 1.99.0 经守卫运行 `cargo test --locked --offline -p openrust-webhook-client --test provider`，4 项通过。接收包消费者重建应用后读取旧修订，覆盖有效期边界、作用域及已删除配置隔离、缺失密钥、重复修订和凭据脱敏。三语文档内容检查通过。独立接收和三库发布组合继续按原门禁跟踪。

## 业务终态失败重放 {#terminal-processing-replay}

2026-12-26。恢复 Worker 在业务明确永久失败或原生队列确认最后一次业务错误后，在接收记录同库保留原派发路由。终态确认核对队列记录、尝试次数与当前处理代次，迟到的失败回调无法终止新尝试。申请、补派与 Worker 使用独立的 `ReplayPolicy::authorize_terminal`。获准操作创建一个有期限的重放代次，原失败尝试及正文保留，活动重放期间拒绝回滚迁移。此路径沿用 [Webhook 方案](../../plans/webhooks.md)的 WD-06 及恢复队列。

Windows x64、Rust 1.99.0 经守卫运行 `cargo test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol routes::terminal_replay -- --test-threads=1 --nocapture`，SQLite、MySQL 8.4.13、PostgreSQL 18.7 三项通过。每库用真实 HTTP 写入签名接收，独立 Artisan 和 Worker 覆盖永久失败、原生重试耗尽、旧策略拒绝、另行授权、凭据修订、禁止活动期间回滚、重复申请、原正文与处理代次。Windows 夹具以 UTF-8 输出后重跑两套数据库。另设 `WEBHOOK_ROUTES_SUITE=recovery` 执行 `routes::sqlite -- --exact`，独立 Redis 补派与凭据轮换、撤销、到期、跨范围及缺失凭据场景通过。跨主机及正式发布矩阵继续开放。

## 2026-12-19 自动补派确认迟到与人工重放

从 `762151ba3` 接续，Windows x64。固定 [Spatie 接收处理器](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/WebhookProcessor.php) 负责存储、派发和派发异常。本仓的补派租约与重放代次按[接收可靠性](../../plans/webhooks.md#62-接收可靠性)和 WH-V13、WH-V23 复核。检查 `schedule_replay` 的事务条件、`claim_dispatch` 的代次限制、`finish_dispatch` 的令牌匹配与 `handle_leased` 的实际领取。沿用现有实现。

通过 `WEBHOOK_ROUTES_SUITE=recovery` 单独运行 `tests/webhooks_routes_acceptance.py <webhooks_app>` 的完整派发恢复场景，不设置筛选时仍纳入原有路由套件。新场景使用真实签名 HTTP 请求，先由 Artisan 发出并清除两条消息模拟丢失，再用现有同步 `JobQueued` 监听器暂停最后一次补派。此时队列已写入，派发意图尚未确认。租约内拒绝人工重放且不写审计行。在隔离库将 `available_at` 调至过去模拟租约到期，核对耗尽列表后授权重放。放行旧派发器后预演仍有一条待派发意图。两个恢复进程分别派发零条和一条，队列同时存在两代消息。第一个 Worker 消费旧消息，`inspect` 结果不变且无业务输出。第二个 Worker 读回相同接收 ID 和原始正文，处理代次只增加一次，状态为 `completed`。复扫后无残留意图、队列消息或该回执的失败记录。

本批均通过 `tests/build_guard.py` 在隔离环境运行。初次快照的 `cargo tree --locked --offline -p openrust -e normal` 核对了默认、仅接收、仅发送、收发联合及联合加 Redis 五种依赖图。Rust 1.99.0 收发联合应用通过 SQLite、MySQL 数据库队列恢复回归。期间触及 32 GB 停线，守卫持锁清理 55,438,311,424 字节，中断的 PostgreSQL 场次不计通过。重新构建后，SQLite、MySQL 8.4.13、PostgreSQL 18.7 分别搭配专用 Redis 8.12.0 通过完整恢复场景。

三语接收文档已补充等待派发确认、检查代次和状态的操作。该批文档通过 VitePress 构建、三语内容核对、Edge 桌面与移动共 12 组检查，根路径和 `/docs/` 各核对 6,828 个章节锚点。初次快照按工作区元数据分批执行 stable rustfmt，覆盖 41 个成员、866 个目标。原始日志位于 `target/tmp/rel-win-flow-86f9/` 下的 `wh-*`、`docs-wh-rebuilt.log`、`scope-wh-rebuilt.log` 和 `browser-wh-ack.log`。未覆盖独立安装全流程、跨主机附件共享、托管服务及最终候选制品。

同步 `origin/main` 到 `cf5c8990d` 后重新生成隔离快照并叠加本批改动，`Cargo.lock` SHA-256 为 `28e8fccf513bcb034de3758213d3a6e54b30fc47653ddfccae6d0ff3a66bfbb5`。Rust 1.99.0 执行 `cargo test --locked --offline -p openrust --features webhook-client,webhook-server,redis --test webhooks_app --no-run` 成功。使用该程序在三库分别运行具名数据库队列和独立 Redis 8.12.0 队列，共六组恢复场景全部通过，另有[三库批量清理复验](retention.md#mass-prunable)。SQLite 使用独立临时文件，MySQL、PostgreSQL 分别经 `tests/mysql_acceptance.py`、`tests/postgres_acceptance.py` 启动隔离容器。日志为 `wh-main.log`、`wh-main-rec-*.log`、`wh-main-redis-*.log`。

相同 feature 组合下，初次快照的 stable Clippy 覆盖 `--workspace --all-targets`，同步后复查 `-p openrust --test webhooks_app`，均使用 `--locked --offline -- -D warnings` 通过。同步后的 `AGENTS.md` 修改了上游调研说明，`969f93380` 更新对应来源登记，品牌检查通过 65 行。见 `wh-rebuilt-clippy.log`、`wh-main-clippy.log` 和 `wh-main-brand.log`。

## 早期验收范围

本批落实 WH-06、WH-V13 和 WH-V23 的接收耗尽路径。固定 Laravel `1449bf241017087fbd38c118ecaabef3f6797fdc` 的 `queue:retry` 为原生失败任务提供独立重试，重置尝试并刷新期限。OpenRust 沿用原生队列任务承载分离后的重放代次，额外使用接收持久状态核对范围、租约和当前许可。参考 Svix 将人工操作和自动退避分开。[Laravel RetryCommand 固定源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Queue/Console/RetryCommand.php) · [Svix 重试说明](https://docs.svix.com/retries)

`webhook-client:exhausted` 返回指定可信范围的有限元数据。接收记录须已确认入列、超过等待窗口、自动补派预算耗尽，且未结案、无活跃租约和未来延期。`webhook-client:replay` 由应用提供的 `ReplayPolicy` 核对操作身份、范围以及配置或凭据修订当前许可。无策略即拒绝。验证原始正文仍可读取后，在同一事务记录操作人、原因、期限与新代次，并重新打开持久派发意图。沿用原接收 ID、验签历史和旧处理尝试。旧队列代次无法领取新一轮业务处理；扫描和 Worker 在各自执行前重新核对应用策略及期限。原生任务使用重放期限并保留单个任务的重试上限。未另开自动补派预算。审计随原接收记录留存。

## 验收

隔离源码以 `4f19d7c29` 和本任务已验批次至 `0621a67a3` 叠加本批变更，守卫固定 Rust 1.94.0。SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 连接隔离 Redis 8.10.3。每库使用真实 HTTP 建立原始接收记录，由独立 Artisan 进程查询、申请与恢复，再以独立 Worker 核对旧代次、撤销后拒绝与获准执行。每库验证范围隔离、缺少策略拒绝、伪造操作人拒绝、两个并发申请只登记一个代次、授权有效期、代次上限、审计及留存清除后拒绝。过期反例在隔离数据库推进审计期限。SQLite 另通过具名数据库队列路径。

三库各通过 136 次公开路由 HTTP、83 次独立 Worker 及接收租约、去重、延期、附件保留和派发恢复回归。Webhook Client 包测试、全仓格式、双特性 workspace/all-targets 严格 Clippy、三语公开示例及浏览器检查、包发现、签名及许可回归均通过。日志保留于 `target/tmp/webhooks-manual-replay`。

本批覆盖已确认入列且自动补派耗尽的记录。[业务终态失败重放](#terminal-processing-replay)已有后续开发证据。诊断管理面、真实多主机、托管队列及业务幂等消费者继续按 WH-06 验收。
