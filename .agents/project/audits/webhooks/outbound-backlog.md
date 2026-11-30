# 出站恢复积压预览

仓库回归 `tests/webhooks_backlog_acceptance.py` 接收启用了 `webhook-server` 的独立应用二进制路径，从空 SQLite 执行迁移并验证只读预览。Windows x64 上，原候选制品复现 `delivery.policy` 错误，修复后的 Release 返回预期候选及最早时间。预览前后的数据库内容一致。

`DeliveryService::inspect_recovery_backlog` 与恢复扫描共用候选条件、范围过滤及排序。预览从主写库只读取 `available_at`，最多 `limit + 1` 条。候选包含可唤醒的投递，以及达到截止或预算、可由扫描收尾的投递。`oldest_available_at` 是候选中最早的已保存可用时间。它可以用于观察积压，无需读取 URL、正文、凭据、投递 ID 或异常详情。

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
