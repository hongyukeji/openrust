# 出站恢复积压预览

## 暂停端点与有界恢复批次 {#paused-endpoint-recovery-order}

2026-12-27 从 `b48d0dbc7` 接续 WH-05 的故障隔离。修复前，SQLite 的实际 Artisan 在 `--limit=1` 时连续选中较早的暂停投递。模拟下一轮冷却结束后仍报告 `skipped=1` 和 `queued=0`，已可处理的另一条投递无法入队。扫描现在按当前可领取时间排序，已尝试唤醒的投递从冷却结束时开始等待。到期投递按截止时间排序，已耗尽预算的投递也可立即参与收尾。继续用现有领取与端点许可核对，无需迁移。[Webhook 计划](../../plans/webhooks.md)

Windows x64、Rust 1.99.0 经构建守卫设置 `TEST_WEBHOOK_SEND=paused_recovery`，执行 `cargo +1.99.0 test --locked --offline --manifest-path tests/acceptance/Cargo.toml --test webhook_protocol send:: -- --skip send::admin:: --test-threads=1 --nocapture`。SQLite、MySQL 8.4.13 和 PostgreSQL 18.7 各通过一项。回环 HTTP 建立实际投递，Artisan 限额为 1 时仍能入队另一条投递。独立 Worker 和收件端确认该投递只发送一次。暂停项保持待发且未消耗尝试，到期项可收尾，剩余暂停项恢复后可发送。积压预览仍返回候选的最早原始可用时间及截断状态。日志为 `target/tmp/artisan-db-sqlsrv/webhook-paused-recovery-{baseline,fixed}.log`。

同一命令分别选择 `schedule`、`schedule_redis` 和 `endpoints`，再次通过三库共 9 项，覆盖数据库与 Redis 队列的共享调度、补派及端点状态变更。Webhook 服务端、启用双 Webhook／Redis／S3 的应用夹具及独立 `webhook_protocol` 目标严格 Clippy 通过。改动文件格式、三语正文和差异空白检查通过。真实跨主机和最终制品沿用原验收门禁。

## 只读预览

现有 Rust 回归分别构建仅发送与收发两种应用，用实际 Artisan 验证两种预演、具名连接和缺少投递策略的失败路径。早期 Windows x64 制品曾复现 `delivery.policy` 错误。修复后的 Release 返回预期候选及最早时间，预览前后的数据库内容一致。[Rust 回归](../../../../tests/acceptance/tests/webhook_backlog.rs) · [测试迁移记录](../testing-rust.md)

`DeliveryService::inspect_recovery_backlog` 与恢复扫描共用候选条件及范围过滤。预览从主写库按 `available_at` 排序，只读取该列，最多 `limit + 1` 条。候选包含可唤醒的投递，以及达到截止或预算、可由扫描收尾的投递。`oldest_available_at` 是候选中最早的已保存可用时间。它可以用于观察积压，无需读取 URL、正文、凭据、投递 ID 或异常详情。

`webhook-server:recover --scope=<scope> --pretend --backlog` 返回同一份 JSON。必须显式预演。无需连接队列，不建立唤醒租约、不写尝试或改变投递状态。旧预演和实际恢复的结果字段继续保留。

普通 `--pretend` 也直接读取恢复候选，应用无需注册投递策略或连接队列。Windows x64 Release 的 SQLite 回归覆盖两种预览入口，确认普通预演保留原有报告字段，两条命令执行前后的数据库内容一致。修复前普通预演复现 `delivery.policy` 错误。验证日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/pretend-fixed.log`。

同一 SQLite 回归也验证了命令门禁。单独使用 `--backlog` 时，Artisan 提示必须同时指定 `--pretend`。配置有效的数据库队列后，缺少投递策略的应用执行实际恢复仍返回 `delivery.policy`。两次拒绝前后数据库内容一致。日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/recover-policy.log`。

包含 `74cb7fcb6` 修复的同一 Windows x64 Release 在隔离 PostgreSQL 18.7 与 MySQL 8.4.13 上复验。普通预演在两个批次上限及空范围下分别报告 1、2、0 个候选，与出站积压预览一致。两库逐轮比对接收记录、派发意图、投递、待处理与失败队列，结果一致。该批使用不可用的默认队列和未注册出站投递策略的独立应用。日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/pretend-pg.log` 和 `pretend-mysql.log`。

## 验收

SQLite、PostgreSQL 18.7 及 MySQL 8.4.13 搭配原生数据库队列，后二者另搭配 Redis 8.10.3。五组使用真实 HTTP 创建候选，Artisan 复验截断、最早时间、空范围、活跃唤醒窗口、到期收尾及队列不可用时只读预览。两个 Scheduler 在共享主写库协调唤醒，独立 Worker 实际投递并由 HTTP 收件端验签。队列丢失、退避、进程退出、有限补派和迁移回滚同次回归。

常规三库发送套件复验签名及原始字节、事务回滚、领取、重试预算、撤销、超时、崩溃恢复、Builder、事件及自定义 Job。Rust 1.94.0 的包测试、包及应用严格 Clippy、格式、三语构建和浏览器检查均通过。

包含 `c8b44a968` 修复的 Windows x64 Release 在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上分别验证了接收和发送积压预览。两库均核对显式预演要求、活跃租约排除、范围隔离、批次截断、最早可用时间和空范围。测试使用不可用的默认队列配置，逐轮查询确认 Webhook 记录、派发意图、投递和队列表内容一致。日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/verify-pg.log` 和 `verify-mysql.log`。

Windows x64 九扩展候选 `d50065ec2` 在应用未注册出站投递策略时，出站积压预览报 `delivery.policy`。修复后，Artisan 只用数据库查询生成预览。以该快照叠加队列断连修复和本批改动构建 Release，接收和发送两条入口均通过隔离 SQLite 验收。验证了显式预演要求、活动租约排除、范围隔离、有界数量与最早时间、队列不可用时的返回结果，并比对预览前后的数据库内容。日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/verify-fixed.log`。

Windows x64 MSVC 使用 Rust 1.95.0 在固定应用源码 `013360a62` 上构建启用双 Webhook 特性的原生开发制品。扩展后的 `tests/webhooks_backlog_acceptance.py` 从空 SQLite 执行迁移并调用独立 Artisan，验证待派发、到期收尾、过期领取租约、活跃租约、预留唤醒及范围隔离。普通预演与积压预览分别通过批次截断、恰好达到上限和空范围检查，逐次比对完整 SQLite 导出。实际恢复依然要求注册投递策略。日志见 `target/tmp/webhook-recovery-win/contracts-013360a62/backlog-artisan.log`。
