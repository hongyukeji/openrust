# 接收补派积压预览

`DatabaseWebhookStore::inspect_dispatch_backlog` 从当前范围的主写库读取已就绪补派。复用恢复命令的到期、活跃租约、延期、终态和预算条件。查询最多取得 `limit + 1` 条，只投影就绪时间。报告最多计 `limit` 条，同时返回是否还有更多记录及最早可补派的 Unix 秒时间。没有符合条件的记录时最早时间为空。

`webhook-client:recover --scope=<scope> --pretend --backlog` 输出同一个 JSON 结果。预览不连接队列，不领取任务或扣减预算。原来的预演文本、实际恢复结果和退出码继续保留。

## 验收

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 以真实 HTTP 生成两个不同的可恢复记录，再用真实 Artisan 验证空范围、精确批次、截断、最早时间、活跃领取排除、显式预演要求和无写回。独立 Worker 复验队列故障后恢复、并发扫描竞争、服务退出及独立租约。同时回归接收路由、缓存和持久重放。包契约、应用与包严格 Clippy、格式和三语文档通过。

同一制品另复跑 SQLite 单节点，以及 PostgreSQL／MySQL 各搭配 database、Redis 8.10.3 队列与调度缓存的同主机双节点。五组实测真实 HTTP、独立 Worker、缓存、进程退出与接管、共享附件、限额和同步／异步派发。

在 Windows x64 上使用 `d50065ec2` 叠加队列断连及出站预演修复的 Release，配置不可用的默认队列，复验普通 `webhook-client:recover --pretend`。SQLite 的批次上限为 1，报告 1 个候选。隔离 PostgreSQL 18.7 和 MySQL 8.4.13 的两个批次上限及空范围分别报告 1、2、0 个候选，与积压预览一致。SQLite 比对整库转储，另外两库逐轮比对接收记录、派发意图、投递及待处理和失败队列，数据一致。日志见 `target/tmp/native-win-d50065ec2/webhook-backlog/` 下的 `client-pretend.log`、`client-pretend-pg.log` 和 `client-pretend-mysql.log`。

Windows x64、Rust 1.95.0 在 `013360a62` 的双 Webhook 特性原生开发制品上运行 `tests/webhooks_backlog_acceptance.py --receive`。从空 SQLite 迁移后，独立 Artisan 在队列不可用时验证待补派记录、重派预算、活跃租约、已完成记录、范围隔离，以及截断和空范围。普通预演、JSON 积压预览和缺少 `--pretend` 的拒绝均逐次比对完整 SQLite 导出。仅验出站的原有命令也通过。日志见 `target/tmp/webhook-recovery-win/contracts-013360a62/backlog-receive-artisan.log`。

将独立 Artisan 积压预演回归扩展到 SQLite、PostgreSQL 18.7 和 MySQL 8.4.13。Windows x64 MSVC、Rust 1.95.0 使用 `013360a62` 的双 Webhook 特性原生开发制品，三库均从空库迁移并通过同一组接收和出站用例。预演逐次比对 SQLite 整库导出或 PostgreSQL／MySQL 的接收、派发意图、投递、尝试、待办与失败队列明细。日志见 `target/tmp/webhook-recovery-win/contracts-013360a62/backlog-three-db-*.log`。

Windows x64 上使用同一双 Webhook 开发制品复验具名连接。将默认数据库连接设为不存在的名称后，接收和出站命令通过 `--database` 显式选择 SQLite、PostgreSQL 18.7 或 MySQL 8.4.13。普通预演和 JSON 积压预览均返回预期候选，逐次比对持久记录一致。日志见 `target/tmp/webhook-recovery-win/contracts-013360a62/backlog-named-*.log`。
