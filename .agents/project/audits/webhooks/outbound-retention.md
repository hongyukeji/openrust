# Webhook 出站快照与尝试留存

`DeliveryStore::prune` 和 `webhook-server:prune` 复用终态、范围和有界批次清理。快照保留期从投递截止时间起算，避免升级前的记录依赖不存在的完成时间。尝试记录单独按实际完成时间清理。只有已进入终态且无租约的投递可被选中，删除或更新时再次判断资格。预演不写库，命令每批 1 至 500 条。过期快照留下投递 ID、幂等摘要、状态和清理时间，清理后的同输入提交仍返回原 ID，异输入仍冲突。诊断显示 `payload_pruned_at`。[Laravel 固定 Prunable 源码](https://github.com/laravel/framework/blob/1449bf241017087fbd38c118ecaabef3f6797fdc/src/Illuminate/Database/Eloquent/Prunable.php) · [Spatie 固定接收包清理范围](https://github.com/spatie/laravel-webhook-client/blob/ff886d1bae33d35ad98b6c91403f280df158129d/src/Models/WebhookCall.php)

新重放事务写入候选后锁定原投递并复核原始状态和清理标记，与快照清理串行。清理先提交时，候选重放整次回滚，不产生孤儿投递或消耗重放预算。已登记重放持有独立快照；若其引用共享发布正文，当前批次仍保留该正文。尝试历史删除不重置投递计数。含快照墓碑时迁移拒绝回滚，防止把缺失正文重新视为可重放。启用清理前先运行迁移并升级所有登记重放的进程。备份仍按独立备份策略处理。

SQLite、PostgreSQL 18.7 和 MySQL 8.4.13 均通过迁移、配置与路由缓存、真实 HTTP 登记、Artisan 预演／清理／重放与独立 Worker。测试用隔离 SQL 回拨记录时间，覆盖待处理保护、跨范围查询零候选、重复清理、批次上限、原快照和尝试的独立周期、同键去重及异正文冲突。并发反例在重放策略读取原快照后暂停进程，实际清理再恢复，核对事务回滚。另一条路径先登记重放，清理原快照后再由 Worker 实投并校验原正文及 HMAC。共享发布后清理单条投递快照，仍可读取原发布正文和相同回执。三库均验收旧投递保留时按路径回滚及重跑迁移，产生墓碑后拒绝回滚。SQLite 的既有出站诊断、重放与扇出套件通过。Rust 1.94.0 隔离工作区格式检查、发送包九项合约、三语六组示例及受影响目标严格 Clippy 均通过。

[共享发布正文回收](publication-retention.md)见后续批次。[出站业务保留](retention-hold.md)已在后续批次接入。幂等墓碑期限和跨主机验收仍跟踪。普通 HTTP CONNECT 代理保持开放。

原生 Windows x64 从九扩展候选 `d50065ec2` 的已校验 ZIP 解包，运行 Artisan 迁移并在独立 SQLite 实例写入留存夹具。以 `--limit=1` 预演时报告 1 个候选且数据库内容未变化。连续三次实际运行分别清理 1、1、0 条，按截止时间从早到晚清理，保留已清理记录的状态和摘要。保留标记、待处理、未到期及其他范围的四条快照均保留，SQLite 完整性检查通过。证据见 `target/tmp/native-win-d50065ec2/outbound-retention/`。

同一 Windows x64 ZIP 在隔离 PostgreSQL 18.7 和 MySQL 8.4.13 上通过 Artisan 迁移及幂等复跑。两库的限定预演分别报告 1 个候选，预演前后投递记录逐行一致。实际清理三轮均为 1、1、0 条，按截止时间从早到晚处理并保留终态与摘要。两库均验证保留标记、有效租约、待处理、未到期及其他范围的五条快照。项目验收脚本回收了两个容器。证据见 `target/tmp/native-win-d50065ec2/outbound-retention/verify-pgsql.log` 和 `verify-mysql.log`。

在原生 Windows x64 上用同一候选 `d50065ec2` 接续验收 `webhook-server:prune --attempts --days=1 --limit=1`。PostgreSQL 18.7 和 MySQL 8.4.13 均按尝试完成时间先后清理，顺序与父投递的截止时间相反。预演报告 1 个候选，尝试历史逐行一致。实际执行三轮均为 1、1、0 条。保留一天内完成的尝试，以及归属保留标记、有效租约、待处理或其他范围投递的尝试。投递快照、状态和摘要等父记录字段逐行一致。日志见 `target/tmp/native-win-d50065ec2/outbound-retention/verify-attempts-cutoff-*.log`。
